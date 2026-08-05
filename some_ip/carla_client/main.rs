// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! SDV Client of Carla simulator. Data is bridged across SOME/IP broker
use anyhow::anyhow;
use futures::SinkExt;
use futures::channel::mpsc;
use futures::stream;
use futures_util::Stream;
use futures_util::StreamExt;
use log::error;
use log::info;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::CurrentGear;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::EngineRpm;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::VehicleSpeed;
use protobuf::Message;
use protobuf::MessageFull;
use rand::prelude::*;
use sdv::comms::ContextRef;
use sdv::comms::id::ServiceFqin;
use sdv::comms::rpc::Client;
use sdv::comms::rpc::ClientOptions;
use sdv::comms::sd::ServiceDiscoveryManager;
use sdv::comms::sd::ServiceUnitChangeEvent::Registered;
use sdv::mw::Availability;
use sdv::mw::SdvComms;
use sdv::mw::SubscribeOptions;
use sdv::mw::clientlib::PublisherDescriptorFull;
use sdv::mw::clientlib::SubscriberDescriptorFull;
use sdv::mw::clientlib::create_observer;
use sdv::mw::clientlib::create_publisher;
use sdv::mw::clientlib::create_registration_event_stream;
use sdv::status::SdvResult;
use sdv::status::SdvStatus;
use sdv::status::SdvStatusCode;
use someip_messages_catalog::carla_gnss_pub::CarlaVehicleGnssData;
use someip_messages_catalog::carla_rpc::CarlaCommand as CarlaCommandRpc;
use someip_messages_catalog::carla_rpc::CarlaResponse;
use someip_messages_catalog::light_command::LightCommand;
use someip_messages_catalog::lock_command::LockAction;
use someip_messages_catalog::lock_command::LockCommand;
use std::future;
use std::io;
use std::time::Duration;
use tap::Pipe;
use vhal_proxy_night_mode_proto::night_mode::NightMode;
use vhal_proxy_range_remaining_proto::range_remaining::RangeRemaining;

const CARLA_GNSS_DATA_TOPIC: &str = "carla-vehicle-gnss-data";
const REMAINING_RANGE_TOPIC: &str = "range-remaining";
const DS_ENGINE_RPM_TOPIC: &str = "engine-rpm";
const DS_VEHICLE_SPEED_TOPIC: &str = "vehicle-speed";
const DS_MAX_SPEED_TOPIC: &str = "max-speed";
const DS_SPEED_LIMIT_TOPIC: &str = "speedlimit";
const DS_SHOULD_DISPLAY_SPEED_LIMIT_TOPIC: &str = "speed-limit-displayed";
const LIGHT_COMMAND_TOPIC: &str = "light-command";
const ALL_DOORS_TOPIC: &str = "open-doors";
const TRUNK_TOPIC: &str = "open-trunk";
const VHAL_NIGHT_MODE_TOPIC: &str = "vhal-night-mode";
const LOG_TAG: &str = "someip_carla_client";

const GOOGLEPLEX_LAT: f64 = 37.422006;
const GOOGLEPLEX_LON: f64 = -122.085286;

const COMMAND_TOGGLE_FOG: &str = "toggle_fog";
const COMMAND_TOGGLE_ALL_DOORS_OPENED_CLOSED: &str = "toggle_all_doors_opened_closed";
const COMMAND_LOCK: &str = "lock_command_lock";
const COMMAND_UNLOCK: &str = "lock_command_unlock";
const COMMAND_LIGHT_PARK_LIGHTS_ON: &str = "light_command_park_lights_on";
const COMMAND_LIGHT_PARK_LIGHTS_OFF: &str = "light_command_park_lights_off";
const COMMAND_LIGHT_FOG_ON: &str = "light_command_fog_on";
const COMMAND_LIGHT_FOG_OFF: &str = "light_command_fog_off";
const COMMAND_LIGHT_LOWBEAM_ON: &str = "light_command_lowbeam_on";
const COMMAND_LIGHT_LOWBEAM_OFF: &str = "light_command_lowbeam_off";
const COMMAND_LIGHT_HIGHBEAM_ON: &str = "light_command_highbeam_on";
const COMMAND_LIGHT_HIGHBEAM_OFF: &str = "light_command_highbeam_off";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    binder::ProcessState::start_thread_pool();
    sdv_comms::wait_for_agents()?;
    sdv_log::init_logger(LOG_TAG)?;

    let args: Vec<String> = std::env::args().collect();
    let fake_data_mode = args.iter().any(|arg| arg == "--fake-data-mode");

    let fqin = ServiceFqin::builder()
        .sdv_vm_name("ignored")
        .sdv_package_name("com.android.sdv.sample.someip")
        .service_bundle_name("CarlaSomeipClient")
        .service_instance_name("instance1")
        .build()
        .unwrap();
    let ctx = ContextRef::create(fqin);
    let (tx1, rx) = mpsc::channel::<CarlaCommand>(10);
    let tx2 = tx1.clone(); // mpsc sender clone, cheap
    let tx3 = tx1.clone(); // mpsc sender clone, cheap

    let mut jobs = tokio::task::JoinSet::new();

    jobs.spawn(async move {
        process_carla_command_queue_to_rpc(ctx, rx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
    });

    jobs.spawn(async move {
        send_lock_command_pub_to_carla_command_queue(ctx, tx2)
            .await
            .map_err(|e| anyhow::anyhow!("{:?}", e))
    });

    jobs.spawn(async move {
        send_light_command_pub_to_carla_command_queue(ctx, tx3)
            .await
            .map_err(|e| anyhow::anyhow!("{:?}", e))
    });

    if !fake_data_mode {
        jobs.spawn(async move {
            report_carla_vehicle_speed(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
        jobs.spawn(async move {
            report_carla_max_speed(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
        jobs.spawn(async move {
            report_carla_engine_rpm(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
        jobs.spawn(async move {
            report_carla_gnss_data(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
        jobs.spawn(async move {
            report_carla_gear_data(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
    } else {
        println!("Starting in fake data mode: client will publish fake data.");
        jobs.spawn(async move {
            send_cli_to_carla_command_queue(tx1).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
        jobs.spawn(async move {
            send_fake_gnss_data(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
        jobs.spawn(
            async move { send_fake_rpm_data(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e)) },
        );
        jobs.spawn(async move {
            send_fake_speed_data(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
        jobs.spawn(async move {
            send_fake_max_speed_data(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
        jobs.spawn(async move {
            send_fake_speed_limit_data(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
        jobs.spawn(async move {
            send_fake_light_command_data(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
        jobs.spawn(async move {
            send_fake_door_telltale_data(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
        jobs.spawn(async move {
            send_fake_remaining_range_data(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
        jobs.spawn(async move {
            send_fake_night_mode_data(ctx).await.map_err(|e| anyhow::anyhow!("{:?}", e))
        });
    }

    if let Some(val) = jobs.join_next().await {
        error!("A job unexpectedly completed with: {:?}", val);
    }
    Ok(())
}

async fn report_carla_gnss_data(ctx: ContextRef) -> anyhow::Result<()> {
    let gnss_data = get_topic_stream::<CarlaVehicleGnssData>(ctx, CARLA_GNSS_DATA_TOPIC).await?;
    println!(
        "Starting to collect Carla Gnss Data publication. use 'adb logcat | grep carla_gnss_data_on_sdv' to observe."
    );
    gnss_data
        .for_each(async |s| {
            info!("carla_gnss_data_on_sdv: {s:?}");
        })
        .await;
    Ok(())
}

async fn report_carla_gear_data(ctx: ContextRef) -> anyhow::Result<()> {
    let gnss_data = get_topic_stream::<CurrentGear>(ctx, "current-gear").await?;
    println!(
        "Starting to collect Carla Gnss Data publication. use 'adb logcat | grep carla_gear_data_on_sdv' to observe."
    );
    gnss_data
        .for_each(async |s| {
            info!("carla_gear_data_on_sdv: {s:?}");
        })
        .await;
    Ok(())
}

/// In addition to listening to Carla Sim Gnss data publication,
/// Carla client publishes some fake Gnss data itself. This allows
/// development of downstream data consumers, without bringing up
/// the full carla simulator setup
async fn send_fake_gnss_data(context: ContextRef) -> anyhow::Result<()> {
    let mw_comms = SdvComms { context };

    let publisher = create_publisher(
        &mw_comms,
        &PublisherDescriptorFull::<CarlaVehicleGnssData>::new(CARLA_GNSS_DATA_TOPIC),
    )
    .await?;

    let mut latitude = GOOGLEPLEX_LAT;
    let mut longitude = GOOGLEPLEX_LON;

    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;

        let data = CarlaVehicleGnssData { latitude, longitude, ..Default::default() };
        publisher.publish(&data).map_err(|e| anyhow!("Failed to write message: {}", e))?;

        info!("Published GNSS data: {:?}", data);

        latitude += 0.0001;
        longitude += 0.0001;
    }
}

async fn send_fake_rpm_data(context: ContextRef) -> anyhow::Result<()> {
    let mw_comms = SdvComms { context };

    let publisher = create_publisher(
        &mw_comms,
        &PublisherDescriptorFull::<EngineRpm>::new(DS_ENGINE_RPM_TOPIC),
    )
    .await?;

    let mut rpm_value: u32 = 1000;

    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;

        let data = EngineRpm { rpm: rpm_value, ..Default::default() };
        publisher.publish(&data).map_err(|e| anyhow!("Failed to write message: {}", e))?;

        info!("Published RPM data: {:?}", data);

        rpm_value += 10;
        if rpm_value > 8000 {
            rpm_value = 1000;
        }
    }
}

async fn send_fake_remaining_range_data(context: ContextRef) -> anyhow::Result<()> {
    let mw_comms = SdvComms { context };

    let publisher = create_publisher(
        &mw_comms,
        &PublisherDescriptorFull::<RangeRemaining>::new(REMAINING_RANGE_TOPIC),
    )
    .await?;

    let full_range: f32 = 400.0;
    let mut range: f32 = full_range;

    let mut interval = tokio::time::interval(Duration::from_millis(100));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;

        let data = RangeRemaining { range, ..Default::default() };
        publisher.publish(&data).map_err(|e| anyhow!("Failed to write message: {}", e))?;

        info!("Published remaining range data: {:?}", data);

        range -= 5.0;
        if range <= 0.0 {
            range = full_range;
        }
    }
}

async fn send_fake_speed_data(context: ContextRef) -> anyhow::Result<()> {
    let mw_comms = SdvComms { context };

    let publisher = create_publisher(
        &mw_comms,
        &PublisherDescriptorFull::<VehicleSpeed>::new(DS_VEHICLE_SPEED_TOPIC),
    )
    .await?;

    let mut speed_value: u32 = 0;

    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;

        let data = VehicleSpeed {
            speed: speed_value,
            precise_speed: speed_value as f32,
            ..Default::default()
        };
        publisher.publish(&data).map_err(|e| anyhow!("Failed to write message: {}", e))?;

        info!("Published VehicleSpeed data: {:?}", data);

        speed_value += 1;
        if speed_value > 120 {
            speed_value = 0;
        }
    }
}

async fn send_fake_max_speed_data(context: ContextRef) -> anyhow::Result<()> {
    let mw_comms = SdvComms { context };

    let publisher = create_publisher(
        &mw_comms,
        &PublisherDescriptorFull::<VehicleSpeed>::new(DS_MAX_SPEED_TOPIC),
    )
    .await?;

    let speed = 150; // max speed of car is always 150 m/hr

    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;

        let data = VehicleSpeed { speed, precise_speed: speed as f32, ..Default::default() };
        publisher.publish(&data).map_err(|e| anyhow!("Failed to write message: {}", e))?;

        info!("Published MaxSpeed data: {:?}", data);
    }
}

async fn send_fake_speed_limit_data(context: ContextRef) -> anyhow::Result<()> {
    let mw_comms = SdvComms { context };

    let display_limit_pub = create_publisher(
        &mw_comms,
        &PublisherDescriptorFull::<TellTaleStatus>::new(DS_SHOULD_DISPLAY_SPEED_LIMIT_TOPIC),
    )
    .await?;

    let limit_value_pub = create_publisher(
        &mw_comms,
        &PublisherDescriptorFull::<VehicleSpeed>::new(DS_SPEED_LIMIT_TOPIC),
    )
    .await?;

    let speeds = [35, 45, 55, 65];
    let mut speed_value: u32 = speeds[rand::rng().random_range(0..speeds.len())];
    let mut ticks_until_switch: u32 = rand::rng().random_range(20..=40);

    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;

        let data = VehicleSpeed {
            speed: speed_value,
            precise_speed: speed_value as f32,
            ..Default::default()
        };
        limit_value_pub.publish(&data).map_err(|e| anyhow!("Failed to write message: {}", e))?;

        let should_display_data = TellTaleStatus { alert: true, ..Default::default() };
        display_limit_pub
            .publish(&should_display_data)
            .map_err(|e| anyhow!("Failed to write message: {}", e))?;

        info!("Published speed limit data: {:?}", data);

        ticks_until_switch = ticks_until_switch.saturating_sub(1);
        if ticks_until_switch == 0 {
            speed_value = speeds[rand::rng().random_range(0..speeds.len())];
            ticks_until_switch = rand::rng().random_range(20..=40);
        }
    }
}

async fn send_fake_light_command_data(context: ContextRef) -> anyhow::Result<()> {
    let mw_comms = SdvComms { context };

    let publisher = create_publisher(
        &mw_comms,
        &PublisherDescriptorFull::<LightCommand>::new(LIGHT_COMMAND_TOPIC),
    )
    .await?;

    let mut interval = tokio::time::interval(Duration::from_secs(10));
    let mut toggle = false;

    loop {
        interval.tick().await;

        let data = LightCommand {
            park_lights_on: toggle,
            fog_lights_on: !toggle,
            lowbeam_on: toggle,
            highbeam_on: !toggle,
            ..Default::default()
        };
        publisher.publish(&data).map_err(|e| anyhow!("Failed to write message: {}", e))?;

        info!("Published LightCommand data: {:?}", data);

        toggle = !toggle;
    }
}

async fn send_fake_door_telltale_data(context: ContextRef) -> anyhow::Result<()> {
    let mw_comms = SdvComms { context };

    let publisher_all_doors = create_publisher(
        &mw_comms,
        &PublisherDescriptorFull::<TellTaleStatus>::new(ALL_DOORS_TOPIC),
    )
    .await?;

    let publisher_trunk =
        create_publisher(&mw_comms, &PublisherDescriptorFull::<TellTaleStatus>::new(TRUNK_TOPIC))
            .await?;

    let mut interval = tokio::time::interval(Duration::from_secs(5));
    let mut toggle = false;

    loop {
        interval.tick().await;

        let data = TellTaleStatus { alert: toggle, ..Default::default() };
        publisher_all_doors
            .publish(&data)
            .map_err(|e| anyhow!("Failed to write message: {}", e))?;
        info!("Published All Door Telltale: {data:?}",);

        interval.tick().await;

        publisher_trunk.publish(&data).map_err(|e| anyhow!("Failed to write message: {}", e))?;
        info!("Published Trunk Telltale: {data:?}");

        toggle = !toggle;
    }
}

#[allow(dead_code)]
async fn send_fake_night_mode_data(context: ContextRef) -> anyhow::Result<()> {
    let mw_comms = SdvComms { context };

    let publisher = create_publisher(
        &mw_comms,
        &PublisherDescriptorFull::<NightMode>::new(VHAL_NIGHT_MODE_TOPIC),
    )
    .await?;

    let mut interval = tokio::time::interval(Duration::from_secs(5));
    let mut is_night = false;

    loop {
        interval.tick().await;

        let data = NightMode { on: Some(is_night), ..Default::default() };
        publisher.publish(&data).map_err(|e| anyhow!("Failed to write message: {}", e))?;

        info!("Published NightMode data: {:?}", data);

        is_night = !is_night;
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]

struct CarlaCommand(&'static str, u32); /* (name,command_id) */
const CARLA_COMMANDS: [CarlaCommand; 12] = [
    CarlaCommand(COMMAND_TOGGLE_FOG, 0),
    CarlaCommand(COMMAND_TOGGLE_ALL_DOORS_OPENED_CLOSED, 1),
    CarlaCommand(COMMAND_LOCK, 2),
    CarlaCommand(COMMAND_UNLOCK, 3),
    // Light commands:
    CarlaCommand(COMMAND_LIGHT_PARK_LIGHTS_ON, 4),
    CarlaCommand(COMMAND_LIGHT_PARK_LIGHTS_OFF, 5),
    CarlaCommand(COMMAND_LIGHT_FOG_ON, 6),
    CarlaCommand(COMMAND_LIGHT_FOG_OFF, 7),
    CarlaCommand(COMMAND_LIGHT_LOWBEAM_ON, 8),
    CarlaCommand(COMMAND_LIGHT_LOWBEAM_OFF, 9),
    CarlaCommand(COMMAND_LIGHT_HIGHBEAM_ON, 10),
    CarlaCommand(COMMAND_LIGHT_HIGHBEAM_OFF, 11),
];
impl CarlaCommand {
    fn from_command_id(command_id: u32) -> anyhow::Result<CarlaCommand> {
        CARLA_COMMANDS
            .iter()
            .find(|c| c.1 == command_id)
            .ok_or_else(|| anyhow!("Not a valid command. Try again."))
            .copied()
    }
    fn from_command_name(command_name: &str) -> anyhow::Result<CarlaCommand> {
        CARLA_COMMANDS
            .iter()
            .find(|c| c.0 == command_name)
            .ok_or_else(|| anyhow!("Not a valid command. Try again."))
            .copied()
    }
}

async fn send_cli_to_carla_command_queue(mut tx: mpsc::Sender<CarlaCommand>) -> anyhow::Result<()> {
    loop {
        let command = tokio::task::spawn_blocking(|| {
            let stdin = io::stdin();
            println!("CARLA sim CLI. Input command ID and press [Enter].");
            println!("Available commands: {:#?}", CARLA_COMMANDS);
            let mut buffer = String::new();
            stdin.read_line(&mut buffer)?;
            let command_id = str::parse::<u32>(buffer.trim())?;
            CarlaCommand::from_command_id(command_id)
        })
        .await
        .unwrap();
        let command = if let Ok(c) = command {
            c
        } else {
            continue;
        };
        tx.send(command).await?;
    }
}
async fn send_lock_command_pub_to_carla_command_queue(
    ctx: ContextRef,
    mut rx: mpsc::Sender<CarlaCommand>,
) -> anyhow::Result<()> {
    let lock_action_stream = get_topic_stream::<LockCommand>(ctx, "cloud-lock-command").await?;
    println!(
        "Starting to collect LockAction publication. use 'adb logcat | grep carla_lock_action' to observe."
    );
    lock_action_stream
        .for_each(move |a| {
            info!("carla_lock_action: {a:?}");
            match a.unwrap_or(LockCommand::default()).action.enum_value_or_default() {
                LockAction::LOCK => Some(CarlaCommand::from_command_name(COMMAND_LOCK).unwrap()),
                LockAction::UNLOCK => {
                    Some(CarlaCommand::from_command_name(COMMAND_UNLOCK).unwrap())
                }
                _ => None,
            }
            .inspect(|c| {
                rx.try_send(*c).expect("A carla command buffer of 10 should be plenty");
            });
            future::ready(())
        })
        .await;
    Ok(())
}

async fn send_light_command_pub_to_carla_command_queue(
    ctx: ContextRef,
    mut rx: mpsc::Sender<CarlaCommand>,
) -> anyhow::Result<()> {
    let mut light_action_stream =
        get_topic_stream::<LightCommand>(ctx, LIGHT_COMMAND_TOPIC).await?;
    println!(
        "Starting to collect LightCommand publication. use 'adb logcat | grep carla_light_action' to observe."
    );
    while let Some(a) = light_action_stream.next().await {
        let a = a?;
        info!("carla_light_action: {a:?}");
        let park_light_command = if a.park_lights_on {
            CarlaCommand::from_command_name(COMMAND_LIGHT_PARK_LIGHTS_ON)?
        } else {
            CarlaCommand::from_command_name(COMMAND_LIGHT_PARK_LIGHTS_OFF)?
        };

        let fog_light_command = if a.fog_lights_on {
            CarlaCommand::from_command_name(COMMAND_LIGHT_FOG_ON)?
        } else {
            CarlaCommand::from_command_name(COMMAND_LIGHT_FOG_OFF)?
        };

        let lowbeam_command = if a.lowbeam_on {
            CarlaCommand::from_command_name(COMMAND_LIGHT_LOWBEAM_ON)?
        } else {
            CarlaCommand::from_command_name(COMMAND_LIGHT_LOWBEAM_OFF)?
        };

        let highbeam_command = if a.highbeam_on {
            CarlaCommand::from_command_name(COMMAND_LIGHT_HIGHBEAM_ON)?
        } else {
            CarlaCommand::from_command_name(COMMAND_LIGHT_HIGHBEAM_OFF)?
        };

        rx.try_send(park_light_command).unwrap_or_else(|_e|{
            info!("light command channel full, carla rpc not ready. Probably in fake mode, dropping command")
        });
        rx.try_send(fog_light_command).unwrap_or_else(|_e|{
            info!("light command channel full, carla rpc not ready. Probably in fake mode, dropping command");
        });
        rx.try_send(lowbeam_command).unwrap_or_else(|_e|{
            info!("light command channel full, carla rpc not ready. Probably in fake mode, dropping command");
        });
        rx.try_send(highbeam_command).unwrap_or_else(|_e|{
            info!("light command channel full, carla rpc not ready. Probably in fake mode, dropping command");
        });
    }
    Ok(())
}

async fn process_carla_command_queue_to_rpc(
    ctx: ContextRef,
    mut rx: mpsc::Receiver<CarlaCommand>,
) -> anyhow::Result<()> {
    let carla_client = get_carla_client(ctx).await?;
    info!("Found and connected to carla(someip) server");
    while let Ok(command) = rx.recv().await {
        let command_id = command.1;
        let payload = CarlaCommandRpc { command_id, ..CarlaCommandRpc::default() };
        let payload = payload.write_to_bytes()?;
        let response = carla_client.unary_call("RequestGeneric", &payload).await?;
        CarlaResponse::parse_from_bytes(&response)?;
    }
    Err(anyhow!("Carla command channel closed unexpectedly"))
}

async fn get_carla_client(ctx: ContextRef) -> anyhow::Result<Client> {
    let sd = ServiceDiscoveryManager::new(ctx);
    let mut carla_rpc_registration_stream = sd
        .subscribe_service_unit_change_by_type(
            &sdv_comms::sd::UnitType::builder()
                /* Check SOME/IP mapping for unit type definition */
                .set_sdv_package_name("com.android.sdv.someip")
                .set_unit_type_name("CarlaService")
                .build()?,
        )
        .await?;

    let sud = loop {
        let event = carla_rpc_registration_stream.next().await;
        let event = event.unwrap();
        if let Registered(sud) = event {
            info!("Found CarlaService service unit definition!");
            break sud;
        }
    };

    let server_identifier = sud.get_unit_identifier();

    Client::create(ctx, server_identifier, &ClientOptions::default()).await?.pipe(Ok)
}

async fn report_carla_vehicle_speed(ctx: ContextRef) -> SdvResult<()> {
    let speed = get_topic_stream::<VehicleSpeed>(ctx, DS_VEHICLE_SPEED_TOPIC).await?;
    println!(
        "Starting to collect Carla Speed publication. use 'adb logcat | grep someip_carla_client' to observe."
    );
    speed
        .for_each(async |s| {
            info!("Carla speed: {s:?}");
        })
        .await;
    Ok(())
}

async fn report_carla_max_speed(ctx: ContextRef) -> SdvResult<()> {
    let speed = get_topic_stream::<VehicleSpeed>(ctx, DS_MAX_SPEED_TOPIC).await?;
    println!(
        "Starting to collect Carla Max Speed publication. use 'adb logcat | grep someip_carla_client' to observe."
    );
    speed
        .for_each(async |s| {
            info!("Carla max speed: {s:?}");
        })
        .await;
    Ok(())
}

async fn report_carla_engine_rpm(ctx: ContextRef) -> SdvResult<()> {
    let speed = get_topic_stream::<EngineRpm>(ctx, DS_ENGINE_RPM_TOPIC).await?;
    println!(
        "Starting to collect Carla Engine Rpm publication. use 'adb logcat | grep someip_carla_client' to observe."
    );
    speed
        .for_each(async |s| {
            info!("Carla engine rpm: {s:?}");
        })
        .await;
    Ok(())
}

fn flatten_mw<T: Send>(
    s: impl Stream<Item = SdvResult<Vec<T>>> + Send + Unpin,
) -> impl Stream<Item = SdvResult<T>> + Send + Unpin {
    s.flat_map(|v| match v {
        Ok(v) => v.into_iter().map(Ok).pipe(stream::iter).left_stream(),
        Err(err) => Err(err).pipe(future::ready).pipe(stream::once).right_stream(),
    })
}

/// Waits for topic to become available(occurs only when first publisher registers on topic),
/// then subscribes to data sent on topic. Returns a stream of data sent on topic
async fn get_topic_stream<M: MessageFull>(
    context: ContextRef,
    topic: &str,
) -> SdvResult<impl Stream<Item = SdvResult<M>> + Send> {
    let mw_comms = SdvComms { context };
    let sub_descriptor = SubscriberDescriptorFull::new(topic);

    create_registration_event_stream(&mw_comms, &sub_descriptor)
        .await?
        .filter(|e| future::ready(matches!(e, &Availability::Available)))
        .pipe(Box::pin)
        .next()
        .await
        .ok_or(Err(SdvStatus::with_message(
            SdvStatusCode::Unknown,
            "Availability stream unexpectedly closed".to_string(),
        )))?;

    create_observer(&mw_comms, &sub_descriptor, &SubscribeOptions::default())
        .await?
        .pipe(flatten_mw)
        .pipe(Ok)
}
