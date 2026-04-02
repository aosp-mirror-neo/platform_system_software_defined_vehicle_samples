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
use futures::stream;
use futures_util::Stream;
use futures_util::StreamExt;
use log::error;
use log::info;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::{EngineRpm, VehicleSpeed};
use protobuf::Message;
use protobuf::MessageFull;
use sdv::comms::id::ServiceFqin;
use sdv::comms::rpc::Client;
use sdv::comms::rpc::ClientOptions;
use sdv::comms::sd::ServiceDiscoveryManager;
use sdv::comms::sd::ServiceUnitChangeEvent::Registered;
use sdv::comms::ContextRef;
use sdv::mw::clientlib::create_observer;
use sdv::mw::clientlib::create_publisher;
use sdv::mw::clientlib::create_registration_event_stream;
use sdv::mw::clientlib::PublisherDescriptorFull;
use sdv::mw::clientlib::SubscriberDescriptorFull;
use sdv::mw::Availability;
use sdv::mw::SdvComms;
use sdv::mw::SubscribeOptions;
use sdv::status::SdvResult;
use sdv::status::SdvStatus;
use sdv::status::SdvStatusCode;
use someip_messages_catalog::carla_gnss_pub::CarlaVehicleGnssData;
use someip_messages_catalog::carla_rpc::CarlaCommand;
use someip_messages_catalog::carla_rpc::CarlaResponse;
use someip_messages_catalog::carla_speed_pub::CarlaVehicleSpeed;
use std::future;
use std::io;
use std::time::Duration;
use tap::Pipe;

const CARLA_GNSS_DATA_TOPIC: &str = "carla-vehicle-gnss-data";
const DS_ENGINE_RPM_TOPIC: &str = "engine-rpm";
const DS_VEHICLE_SPEED_TOPIC: &str = "vehicle-speed";
const LOG_TAG: &str = "someip_carla_client";
const GOOGLEPLEX_LAT: f64 = 37.422006;
const GOOGLEPLEX_LON: f64 = -122.085286;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    binder::ProcessState::start_thread_pool();
    sdv_comms::wait_for_agents()?;
    sdv_tracing::init_tracing();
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

    let job1 = tokio::task::spawn(async move { process_cli_to_carla_service(ctx).await });
    info!("Started job1");
    let job2 = tokio::task::spawn(async move { report_carla_vehicle_speed(ctx).await });
    info!("Started job2");
    let job3 = tokio::task::spawn(async move { report_carla_gnss_data(ctx).await });
    info!("Started job3");
    let job4 = if fake_data_mode {
        println!("Starting in fake data mode: client will also publish fake data.");
        tokio::task::spawn(async move { send_fake_gnss_data(ctx).await })
    } else {
        tokio::task::spawn(future::pending())
    };
    info!("Started job4");
    let job5 = if fake_data_mode {
        tokio::task::spawn(async move { send_fake_rpm_data(ctx).await })
    } else {
        tokio::task::spawn(future::pending())
    };
    info!("Started job5");
    let job6 = if fake_data_mode {
        tokio::task::spawn(async move { send_fake_speed_data(ctx).await })
    } else {
        tokio::task::spawn(future::pending())
    };
    info!("Started job6");

    tokio::select! {
        val = job1 => error!("job1 unexpectedly completed with: {:?}", val),
        val = job2 => error!("job2 unexpectedly completed with: {:?}", val),
        val = job3 => error!("job3 unexpectedly completed with: {:?}", val),
        val = job4 => error!("job4 unexpectedly completed with: {:?}", val),
        val = job5 => error!("job5 unexpectedly completed with: {:?}", val),
        val = job6 => error!("job6 unexpectedly completed with: {:?}", val),
    }
    Ok(())
}

async fn report_carla_gnss_data(ctx: ContextRef) -> anyhow::Result<()> {
    let gnss_data = get_topic_stream::<CarlaVehicleGnssData>(ctx, CARLA_GNSS_DATA_TOPIC).await?;
    println!("Starting to collect Carla Gnss Data publication. use 'adb logcat | grep carla_gnss_data_on_sdv' to observe.");
    gnss_data
        .for_each(async |s| {
            info!("carla_gnss_data_on_sdv: {s:?}");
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

async fn send_fake_speed_data(context: ContextRef) -> anyhow::Result<()> {
    let mw_comms = SdvComms { context };

    let publisher = create_publisher(
        &mw_comms,
        &PublisherDescriptorFull::<VehicleSpeed>::new(DS_VEHICLE_SPEED_TOPIC),
    )
    .await?;

    let mut speed_value: u32 = 0;

    let mut interval = tokio::time::interval(Duration::from_secs(1));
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

#[allow(dead_code)]
#[derive(Debug)]
struct CarlaCLICommand(&'static str, u32); /* (name,command_id) */
const CARLA_COMMANDS: [CarlaCLICommand; 2] =
    [CarlaCLICommand("toggle_fog", 0), CarlaCLICommand("toggle_all_doors_opened_closed", 1)];

async fn process_cli_to_carla_service(ctx: ContextRef) -> anyhow::Result<()> {
    let carla_client = get_carla_client(ctx).await?;

    loop {
        let command_id = tokio::task::spawn_blocking(|| {
            let stdin = io::stdin();
            println!("CARLA sim CLI. Input command ID and press [Enter].");
            println!("Available commands: {:#?}", CARLA_COMMANDS);
            let mut buffer = String::new();
            stdin.read_line(&mut buffer)?;
            let command_id = str::parse::<u32>(buffer.trim())?;
            if !CARLA_COMMANDS.into_iter().any(|c| c.1 == command_id) {
                Err(anyhow!("Not a valid command. Try again."))
            } else {
                Ok(command_id)
            }
        })
        .await
        .unwrap();
        let command_id = if let Ok(c) = command_id {
            c
        } else {
            println!("Bad input: {:?}. Try again.", command_id);
            continue;
        };
        let res = send_carla_command(&carla_client, command_id).await;
        println!("Result of command_id = {}: {:?}", command_id, res);
    }
}

async fn send_carla_command(client: &Client, command_id: u32) -> anyhow::Result<CarlaResponse> {
    let payload = CarlaCommand { command_id, ..CarlaCommand::default() };
    let payload = payload.write_to_bytes()?;
    let response = client.unary_call("RequestGeneric", &payload).await?;
    CarlaResponse::parse_from_bytes(&response)?.pipe(Ok)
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
    let speed = get_topic_stream::<CarlaVehicleSpeed>(ctx, "carla-vehicle-speed").await?;
    println!("Starting to collect Carla Speed publication. use 'adb logcat | grep someip_carla_client' to observe.");
    speed
        .for_each(async |s| {
            info!("Carla speed: {s:?}");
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
