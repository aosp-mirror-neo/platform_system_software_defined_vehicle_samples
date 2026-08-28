// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Shared library implementing 'CarController' service bundle logic.

use anyhow::anyhow;
use cloud_agent_proto::lock_command::{LockAction, LockCommand};
use demo_car_controller_proto::light_command::LightCommand;
use demo_car_controller_proto::recharge_command::RechargeCommand;
use futures::{Stream, future, stream};
use futures_util::stream::StreamExt;
use log::{debug, error, info, warn};
use oem_harry_vehicle_messages_catalog_v1::vehicledata::RangeRemaining;
use protobuf::Message;
use sdv::comms::rpc::{Client, ClientOptions};
use sdv::comms::sd::ServiceDiscoveryManager;
use sdv::comms::sd::ServiceUnitChangeEvent::Registered;
use sdv::mw::clientlib::{
    self, create_observer, create_publisher, create_registration_event_stream,
};
use sdv::mw::{Availability, SdvComms, SubscribeOptions};
use sdv::status::{SdvResult, SdvStatus, SdvStatusCode};
use someip_messages_catalog::carla_ambient_fog::CarlaAmbientFog;
use someip_messages_catalog::carla_ambient_light::CarlaAmbientLight;
use someip_messages_catalog::carla_rpc::CarlaCommand as CarlaCommandRpc;
use someip_messages_catalog::carla_rpc::CarlaResponse;
use someip_messages_catalog::carla_vehicle_odometer::CarlaVehicleOdometer;
use std::fmt::Debug;
use std::pin::Pin;
use std::sync::Arc;
use tap::Pipe;
use tokio::sync::watch;
use tokio_stream::wrappers::WatchStream;
use tokio_util::sync::CancellationToken;
use vhal_proxy_night_mode_proto::night_mode::NightMode;

sdv::lifecycle::register_service_bundle!(CarControllerServiceBundle);

struct CarControllerServiceBundle {
    cancellation_token: Option<CancellationToken>,
    context: ContextRef,
}

const MAXIMUM_CAR_RANGE_METERS: f32 = 402_336.0;

// Carla command IDs
const COMMAND_LOCK: u32 = 2;
const COMMAND_UNLOCK: u32 = 3;
const COMMAND_LIGHT_PARK_LIGHTS_ON: u32 = 4;
const COMMAND_LIGHT_PARK_LIGHTS_OFF: u32 = 5;
const COMMAND_LIGHT_FOG_ON: u32 = 6;
const COMMAND_LIGHT_FOG_OFF: u32 = 7;
const COMMAND_LIGHT_LOWBEAM_ON: u32 = 8;
const COMMAND_LIGHT_LOWBEAM_OFF: u32 = 9;
const COMMAND_LIGHT_HIGHBEAM_ON: u32 = 10;
const COMMAND_LIGHT_HIGHBEAM_OFF: u32 = 11;

#[derive(Clone, Copy, Debug)]
struct BatteryRangeRemaining(f32);

#[derive(Clone, Copy, Debug)]
enum BatteryCommand {
    FullyRecharge,
    RecordBatteryConsumption(f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct AmbientState {
    is_fog: bool,
    is_night: bool,
}

enum AmbientUpdate {
    Fog(bool),
    Night(bool),
}

impl ServiceBundle for CarControllerServiceBundle {
    fn new(context: ContextRef) -> Self {
        if let Err(err) = sdv::tracing::try_init_tracing() {
            warn!("Failed to init service bundles tracing: {err}");
        }
        Self { cancellation_token: None, context }
    }

    fn on_start(&mut self) {
        debug!("on_start called for CarController service bundle...");
        let context = self.context;
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());
        let Ok(runtime) =
            tokio::runtime::Builder::new_current_thread().enable_time().enable_io().build()
        else {
            panic!("Failed to start the runtime!");
        };
        debug!("spawning thread for CarController service bundle...");
        let _ = std::thread::spawn(move || {
            runtime.block_on(async move {
                let comms = Arc::new(SdvComms { context });
                debug!("Calling sdv_main...");
                let res = tokio::select! {
                    res = sdv_main(comms) => res,
                    () = cancellation_token.cancelled() => Err(sdv::status::SdvStatus::new(sdv::status::SdvStatusCode::Cancelled)),
                };
                error!("CarController service bundle loop stopped: {res:?}.");
            });
            drop(runtime);
        });
    }

    fn on_stop(&mut self) {
        if let Some(token) = self.cancellation_token.take() {
            token.cancel();
        }
    }
}

async fn sdv_main(comms: Arc<SdvComms>) -> sdv::status::SdvResult<()> {
    info!("Starting service bundle 'CarController'");

    let (ambient_rx, ambient_state) = watch::channel(AmbientState::default());
    let (battery_rx, battery_state) =
        watch::channel(BatteryRangeRemaining(MAXIMUM_CAR_RANGE_METERS));

    let carla_client = match get_carla_client(comms.context).await {
        Ok(client) => {
            info!("CarController: Connected to Carla SOME/IP RPC server.");
            Some(Arc::new(client))
        }
        Err(err) => {
            warn!("Could not connect to Carla RPC service: {err:?}. Running in standalone mode.");
            None
        }
    };

    let mut tasks = tokio::task::JoinSet::new();

    // Task 1: Monitor ambient light and fog from SOME/IP broker
    {
        let comms = comms.clone();
        tasks.spawn(async move { monitor_ambient_state(comms, ambient_rx).await });
    }

    // Task 2: Monitor battery state and odometer distance from SOME/IP broker
    {
        let comms = comms.clone();
        tasks.spawn(async move { monitor_battery_state(comms, battery_rx).await });
    }

    // Task 3: Control headlights and forward RPC light commands to Carla
    {
        let comms = comms.clone();
        let ambient_state = ambient_state.clone();
        let carla_client = carla_client.clone();
        tasks.spawn(async move { control_headlights(comms, ambient_state, carla_client).await });
    }

    // Task 4: Control IVI UI night mode via VHAL Proxy
    {
        let comms = comms.clone();
        let ambient_state = ambient_state.clone();
        tasks.spawn(async move { control_ivi_ui_night_mode(comms, ambient_state).await });
    }

    // Task 5: Publish remaining battery range via VHAL Proxy
    {
        let comms = comms.clone();
        tasks.spawn(async move { publish_battery_remaining_range(comms, battery_state).await });
    }

    // Task 6: Listen for cloud lock commands and forward RPC to Carla
    {
        let comms = comms.clone();
        let carla_client = carla_client.clone();
        tasks.spawn(async move { monitor_lock_commands(comms, carla_client).await });
    }

    while let Some(res) = tasks.join_next().await {
        if let Err(err) = res {
            error!("CarController task failed: {err:?}");
        }
    }

    Ok(())
}

async fn monitor_ambient_state(
    comms: Arc<SdvComms>,
    ambient_rx: watch::Sender<AmbientState>,
) -> SdvResult<()> {
    let light_stream = get_topic_stream(
        comms.context,
        sdv_mw_rs_com_android_sdv_sample_demo_car_controller_car_controller::SubscriberDescriptors::<
            CarlaAmbientLight,
        >::CARLA_AMBIENT_LIGHT,
    )
    .await?
    .filter_map(|res| future::ready(res.ok().map(|update| AmbientUpdate::Night(update.is_night))));

    let fog_stream = get_topic_stream(
        comms.context,
        sdv_mw_rs_com_android_sdv_sample_demo_car_controller_car_controller::SubscriberDescriptors::<
            CarlaAmbientFog,
        >::CARLA_AMBIENT_FOG,
    )
    .await?
    .filter_map(|res| future::ready(res.ok().map(|update| AmbientUpdate::Fog(update.is_foggy))));

    let mut combined_stream = stream::select(light_stream, fog_stream);

    while let Some(update) = combined_stream.next().await {
        ambient_rx.send_if_modified(|state| match update {
            AmbientUpdate::Fog(is_fog) => {
                let changed = state.is_fog != is_fog;
                state.is_fog = is_fog;
                changed
            }
            AmbientUpdate::Night(is_night) => {
                let changed = state.is_night != is_night;
                state.is_night = is_night;
                changed
            }
        });
    }
    Ok(())
}

async fn execute_carla_rpc(client: Option<&Arc<Client>>, cmd_name: &'static str, command_id: u32) {
    let Some(client) = client else {
        debug!("Dropped CarlaCommand in standalone mode: {}", cmd_name);
        return;
    };
    let payload = CarlaCommandRpc { command_id, ..CarlaCommandRpc::default() };
    if let Ok(payload_bytes) = payload.write_to_bytes() {
        match client.unary_call("RequestGeneric", &payload_bytes).await {
            Ok(resp_bytes) => {
                let _ = CarlaResponse::parse_from_bytes(&resp_bytes);
                info!("CarController: Successfully executed Carla RPC command: {:?}", cmd_name);
            }
            Err(err) => {
                warn!("CarController: Carla RPC RequestGeneric failed for {}: {err:?}", cmd_name);
            }
        }
    }
}

async fn control_headlights(
    comms: Arc<SdvComms>,
    ambient_state: watch::Receiver<AmbientState>,
    carla_client: Option<Arc<Client>>,
) -> SdvResult<()> {
    let headlight_command_publisher = create_publisher(
        comms.as_ref(),
        sdv_mw_rs_com_android_sdv_sample_demo_car_controller_car_controller::PublisherDescriptors::<
            LightCommand,
        >::LIGHT_COMMAND,
    )
    .await?;

    let mut updates = WatchStream::new(ambient_state);

    while let Some(state) = updates.next().await {
        let park_lights_on = state.is_night || state.is_fog;
        let fog_lights_on = state.is_fog;
        let lowbeam_on = state.is_night;
        let highbeam_on = state.is_night && state.is_fog;

        let command = LightCommand {
            park_lights_on,
            fog_lights_on,
            lowbeam_on,
            highbeam_on,
            ..Default::default()
        };
        info!("Publishing LightCommand: {command:?}");
        headlight_command_publisher.publish(&command)?;

        // Execute individual light commands via Carla RPC directly
        let (name, id) = if park_lights_on {
            ("light_command_park_lights_on", COMMAND_LIGHT_PARK_LIGHTS_ON)
        } else {
            ("light_command_park_lights_off", COMMAND_LIGHT_PARK_LIGHTS_OFF)
        };
        execute_carla_rpc(carla_client.as_ref(), name, id).await;

        let (name, id) = if fog_lights_on {
            ("light_command_fog_on", COMMAND_LIGHT_FOG_ON)
        } else {
            ("light_command_fog_off", COMMAND_LIGHT_FOG_OFF)
        };
        execute_carla_rpc(carla_client.as_ref(), name, id).await;

        let (name, id) = if lowbeam_on {
            ("light_command_lowbeam_on", COMMAND_LIGHT_LOWBEAM_ON)
        } else {
            ("light_command_lowbeam_off", COMMAND_LIGHT_LOWBEAM_OFF)
        };
        execute_carla_rpc(carla_client.as_ref(), name, id).await;

        let (name, id) = if highbeam_on {
            ("light_command_highbeam_on", COMMAND_LIGHT_HIGHBEAM_ON)
        } else {
            ("light_command_highbeam_off", COMMAND_LIGHT_HIGHBEAM_OFF)
        };
        execute_carla_rpc(carla_client.as_ref(), name, id).await;
    }
    Ok(())
}

async fn control_ivi_ui_night_mode(
    comms: Arc<SdvComms>,
    ambient_state: watch::Receiver<AmbientState>,
) -> SdvResult<()> {
    let night_mode_publisher = create_publisher(
        comms.as_ref(),
        sdv_mw_rs_com_android_sdv_sample_demo_car_controller_car_controller::PublisherDescriptors::<
            NightMode,
        >::SDV_SAMPLE_VHAL_PROXY_NIGHT_MODE,
    )
    .await?;

    let mut updates = WatchStream::new(ambient_state);

    while let Some(state) = updates.next().await {
        let command = NightMode { on: Some(state.is_night), ..Default::default() };
        info!("Publishing NightMode: {command:?}");
        night_mode_publisher.publish(&command)?;
    }
    Ok(())
}

async fn publish_battery_remaining_range(
    comms: Arc<SdvComms>,
    battery_state: watch::Receiver<BatteryRangeRemaining>,
) -> SdvResult<()> {
    let range_remaining_publisher = create_publisher(
        comms.as_ref(),
        sdv_mw_rs_com_android_sdv_sample_demo_car_controller_car_controller::PublisherDescriptors::<
            RangeRemaining,
        >::RANGE_REMAINING,
    )
    .await?;
    let mut updates = WatchStream::new(battery_state);

    while let Some(new_state) = updates.next().await {
        let command = RangeRemaining { remaining_range: new_state.0, ..Default::default() };
        if let Err(err) = range_remaining_publisher.publish(&command) {
            error!("CarController: Failed to publish RangeRemaining: {:?}", err);
        }
    }
    Ok(())
}

async fn monitor_battery_state(
    comms: Arc<SdvComms>,
    battery_rx: watch::Sender<BatteryRangeRemaining>,
) -> SdvResult<()> {
    let record_consumption_stream = get_topic_stream(
        comms.context,
        sdv_mw_rs_com_android_sdv_sample_demo_car_controller_car_controller::SubscriberDescriptors::<
            CarlaVehicleOdometer,
        >::ODOMETER_READING,
    )
    .await?
    .scan(None, |prev_state: &mut Option<u64>, current_res| {
        let res = match current_res {
            Ok(current) => {
                let distance = current.distance_meters;
                let consumed = prev_state.map(|prev| distance.saturating_sub(prev)).unwrap_or(0) * 4;
                *prev_state = Some(distance);
                Some(BatteryCommand::RecordBatteryConsumption(consumed as f32))
            }
            Err(err) => {
                warn!("CarController: Error received on odometer stream: {:?}", err);
                None
            }
        };
        future::ready(Some(res))
    })
    .filter_map(future::ready);

    let recharge_command_stream = get_topic_stream(
        comms.context,
        sdv_mw_rs_com_android_sdv_sample_demo_car_controller_car_controller::SubscriberDescriptors::<
            RechargeCommand,
        >::RECHARGE_COMMAND,
    )
    .await?
    .filter_map(|res| {
        match res {
            Ok(_) => {
                info!("CarController: Received recharge command");
                future::ready(Some(BatteryCommand::FullyRecharge))
            }
            Err(err) => {
                warn!("CarController: Error on recharge command stream: {:?}", err);
                future::ready(None)
            }
        }
    });

    let mut combined_stream = stream::select(record_consumption_stream, recharge_command_stream);

    while let Some(command) = combined_stream.next().await {
        battery_rx.send_if_modified(|state| {
            match command {
                BatteryCommand::FullyRecharge => {
                    info!(
                        "CarController: Recharged battery to full range ({} m)",
                        MAXIMUM_CAR_RANGE_METERS
                    );
                    state.0 = MAXIMUM_CAR_RANGE_METERS;
                }
                BatteryCommand::RecordBatteryConsumption(consumed) => {
                    state.0 = (state.0 - consumed).max(0.0);
                }
            }
            true
        });
    }
    Ok(())
}

async fn monitor_lock_commands(
    comms: Arc<SdvComms>,
    carla_client: Option<Arc<Client>>,
) -> SdvResult<()> {
    let mut lock_stream = get_topic_stream(
        comms.context,
        sdv_mw_rs_com_android_sdv_sample_demo_car_controller_car_controller::SubscriberDescriptors::<
            LockCommand,
        >::CLOUD_LOCK_COMMAND,
    )
    .await?;

    info!("CarController: Listening for cloud-lock-command...");
    while let Some(res) = lock_stream.next().await {
        if let Ok(lock_cmd) = res {
            info!("CarController received LockCommand: {lock_cmd:?}");
            let cmd = match lock_cmd.action.enum_value_or_default() {
                LockAction::LOCK => Some(("lock_command_lock", COMMAND_LOCK)),
                LockAction::UNLOCK => Some(("lock_command_unlock", COMMAND_UNLOCK)),
                _ => None,
            };
            if let Some((name, id)) = cmd {
                execute_carla_rpc(carla_client.as_ref(), name, id).await;
            }
        }
    }
    Ok(())
}

async fn get_carla_client(ctx: ContextRef) -> anyhow::Result<Client> {
    let sd = ServiceDiscoveryManager::new(ctx);
    let mut carla_rpc_registration_stream = sd
        .subscribe_service_unit_change_by_type(
            &sdv::comms::sd::UnitType::builder()
                .set_sdv_package_name("com.android.sdv.someip")
                .set_unit_type_name("CarlaService")
                .build()?,
        )
        .await?;

    let sud = loop {
        let event = carla_rpc_registration_stream.next().await;
        let event = event.ok_or_else(|| anyhow!("Registration stream closed"))?;
        if let Registered(sud) = event {
            info!("Found CarlaService service unit definition!");
            break sud;
        }
    };

    let server_identifier = sud.get_unit_identifier();
    Client::create(ctx, server_identifier, &ClientOptions::default()).await?.pipe(Ok)
}

fn flatten_mw<T: Send + 'static>(
    s: impl Stream<Item = SdvResult<Vec<T>>> + Send + Unpin + 'static,
) -> Pin<Box<dyn Stream<Item = SdvResult<T>> + Send>> {
    Box::pin(s.flat_map(|v| match v {
        Ok(v) => v.into_iter().map(Ok).pipe(stream::iter).left_stream(),
        Err(err) => Err(err).pipe(future::ready).pipe(stream::once).right_stream(),
    }))
}

/// Waits for topic to become available (occurs only when first publisher registers on topic),
/// then subscribes to data sent on topic. Returns a stream of data sent on topic.
async fn get_topic_stream<M: protobuf::Message + Send + Debug + 'static>(
    context: ContextRef,
    descriptor: &'static clientlib::SubscriberDescriptor<M>,
) -> SdvResult<Pin<Box<dyn Stream<Item = SdvResult<M>> + Send>>> {
    let mw_comms = SdvComms { context };

    create_registration_event_stream(&mw_comms, descriptor)
        .await?
        .filter(|e| future::ready(matches!(e, &Availability::Available)))
        .pipe(Box::pin)
        .next()
        .await
        .ok_or(SdvStatus::with_message(
            SdvStatusCode::Unknown,
            "Availability stream unexpectedly closed".to_string(),
        ))?;

    create_observer(&mw_comms, descriptor, &SubscribeOptions::default())
        .await?
        .pipe(flatten_mw)
        .pipe(Ok)
}
