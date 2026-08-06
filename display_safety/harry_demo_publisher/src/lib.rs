//! HAR Demo Publisher.
//! This tool publishes fake vehicle data to SDV Comms for HAR testing.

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

use core::time::Duration;
use log::{info, warn};
use std::sync::{Arc, Mutex};

use rustutils::android::system_properties;
use sdv::mw::SdvComms;

use oem_harry_vehicle_messages_catalog_v1::vehicledata::Gear as CatalogGear;

use harry_control_api::VehicleDataCallback;
use harry_control_api::vehicle_data::{
    CurrentGear as ControlCurrentGear, EngineRpm as ControlRpm, EngineRpmTopic as ControlRpmTopic,
    Gear as ControlGear, Location as ControlLocation, PublishCurrentGear, PublishEngineRpm,
    PublishRangeRemaining, PublishTelltaleStatus, PublishTirePressure, PublishVehicleDataRequest,
    PublishVehicleSpeed, RangeRemaining as ControlRangeRemaining,
    TellTaleStatus as ControlTellTaleStatus, Telltale as ControlTelltale,
    TirePressure as ControlTirePressure, VehicleSpeed as ControlSpeed,
    VehicleSpeedTopic as ControlSpeedTopic,
};

mod demo_schema;
mod demo_sequence;
use demo_sequence::{Task, load_dynamic_sequence};

const LOG_TAG: &str = "harry_demo_publisher";

use std::thread;
use tokio_util::sync::CancellationToken;

/// HAR Demo Publisher Service Bundle.
pub struct HarryDemoPublisherServiceBundle {
    _context: sdv_comms::ContextRef,
    running_task: Arc<Mutex<Option<Cancelable>>>,
}

/// A cancelable background task.
struct Cancelable {
    cancellation_token: Option<CancellationToken>,
}

impl Cancelable {
    pub fn cancel(&mut self) {
        if let Some(token) = self.cancellation_token.take() {
            token.cancel();
        }
    }
}

sdv_lifecycle_client::register_service_bundle!(HarryDemoPublisherServiceBundle);

impl sdv_lifecycle_client::service_bundle::ServiceBundle for HarryDemoPublisherServiceBundle {
    fn new(context: sdv_comms::ContextRef) -> Self {
        Self { _context: context, running_task: Arc::new(Mutex::new(None)) }
    }

    fn on_start(&mut self) {
        sdv_log::init_logger(LOG_TAG)
            .unwrap_or_else(|err| warn!("Error during logger initialization: {err:?}"));

        let mut running_task = self.running_task.lock().unwrap();
        if running_task.is_some() {
            warn!("on_start: Task already running");
            return;
        }

        let skip_demo_seq =
            system_properties::read_bool("ro.boot.display_safety.skip_demo_seq", false)
                .unwrap_or(false);

        if skip_demo_seq {
            info!("Demo sequence skipped via boot variable.");
            return;
        }

        let token = CancellationToken::new();
        running_task.replace(Cancelable { cancellation_token: Some(token.clone()) });
        drop(running_task);

        let cloned_token = token.clone();
        let context = self._context;

        thread::spawn(move || {
            let runtime =
                tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();

            runtime.block_on(async move {
                if let Err(e) = run_publisher_loop(context, cloned_token).await {
                    warn!("Publisher loop failed: {:?}", e);
                }
            });
        });
    }

    fn on_stop(&mut self) {
        info!("on_stop: Stopping publisher");
        let mut running_task = self.running_task.lock().unwrap();
        if let Some(mut task) = running_task.take() {
            task.cancel();
        }
        info!("Service bundle stopped.");
    }
}

async fn run_publisher_loop(
    context: sdv_comms::ContextRef,
    cancellation_token: CancellationToken,
) -> anyhow::Result<()> {
    let scenario = system_properties::read("vendor.display_safety.demo_scenario")
        .unwrap_or(None)
        .unwrap_or_else(|| "highway".to_string());

    info!("Starting HAR Demo Publisher Service Bundle with scenario: {}", scenario);

    let mw_comms = SdvComms { context };

    let publishers =
        har_sdv_vehicledata_client::SdvVehicleDataClient::from_comms(&mw_comms).await?;

    let sequence = load_dynamic_sequence(&scenario);

    let mut complete = false;
    while !complete {
        info!("Playing demo sequence...");

        tokio::select! {
            _ = cancellation_token.cancelled() => {
                complete = true;
            }
            _ = play_steps(&publishers, &sequence) => {
                info!("Demo sequence completed.");
            }
        };

        if !complete {
            tokio::select! {
                _ = cancellation_token.cancelled() => {
                    complete = true;
                }
                _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            };
        }
    }

    Ok(())
}

fn parse_telltale_topic(topic: &str) -> Option<ControlTelltale> {
    match topic {
        "oil-pressure" => Some(ControlTelltale::OilPressure),
        "engine-temp" => Some(ControlTelltale::EngineTemp),
        "check-engine" => Some(ControlTelltale::CheckEngine),
        "charging-failure" => Some(ControlTelltale::ChargingFailure),
        "seatbelt-driver" => Some(ControlTelltale::SeatbeltDriver),
        "seatbelt-passenger" => Some(ControlTelltale::SeatbeltPassenger),
        "low-tire-pressure" => Some(ControlTelltale::LowTirePressure),
        "airbag" => Some(ControlTelltale::Airbag),
        "abs" => Some(ControlTelltale::Abs),
        "brake" => Some(ControlTelltale::Brake),
        "traction" => Some(ControlTelltale::Traction),
        "fog-lights" => Some(ControlTelltale::FogLights),
        "park-lights" => Some(ControlTelltale::ParkLights),
        "hibeam" => Some(ControlTelltale::Hibeam),
        "lowbeam" => Some(ControlTelltale::Lowbeam),
        "turn-signal-left" => Some(ControlTelltale::TurnSignalLeft),
        "turn-signal-right" => Some(ControlTelltale::TurnSignalRight),
        "adas" => Some(ControlTelltale::Adas),
        "max-speed-displayed" => Some(ControlTelltale::MaxSpeedDisplayed),
        "speed-limit-displayed" => Some(ControlTelltale::SpeedLimitDisplayed),
        "emergency-light" => Some(ControlTelltale::EmergencyLight),
        "open-doors" => Some(ControlTelltale::OpenDoors),
        "open-trunk" => Some(ControlTelltale::OpenTrunk),
        _ => None,
    }
}

fn parse_tire_topic(topic: &str) -> Option<ControlLocation> {
    match topic {
        "front-left" => Some(ControlLocation::FrontLeft),
        "front-right" => Some(ControlLocation::FrontRight),
        "rear-left" => Some(ControlLocation::RearLeft),
        "rear-right" => Some(ControlLocation::RearRight),
        "fifth-wheel" => Some(ControlLocation::FifthWheel),
        _ => None,
    }
}

fn map_gear(gear: &CatalogGear) -> ControlGear {
    match gear {
        CatalogGear::P => ControlGear::P,
        CatalogGear::R => ControlGear::R,
        CatalogGear::N => ControlGear::N,
        CatalogGear::D => ControlGear::D,
    }
}

async fn play_steps(publishers: &har_sdv_vehicledata_client::SdvVehicleDataClient, steps: &[Task]) {
    for step in steps {
        match step {
            Task::ChangeRangeRemaining { topic, status_from: _, status_to, duration } => {
                if topic != "range-remaining" {
                    warn!("Unknown range remaining topic: {}", topic);
                    continue;
                }
                info!(
                    "Changing range remaining to {} (instantaneous) for {:?}",
                    status_to, duration
                );
                let req = PublishVehicleDataRequest::RangeRemaining(PublishRangeRemaining {
                    topic: harry_control_api::vehicle_data::RangeRemainingTopic::RangeRemaining,
                    status: ControlRangeRemaining { remaining_range: *status_to },
                });
                if let Err(e) = publishers.publish_vehicle_data(req) {
                    warn!("Failed to publish range remaining: {}", e);
                }
                tokio::time::sleep(*duration).await;
            }

            Task::ChangeSpeed { topic, from: _, to, duration } => {
                let speed_topic = match topic.as_str() {
                    "vehicle-speed" => ControlSpeedTopic::VehicleSpeed,
                    "max-speed" => ControlSpeedTopic::MaxSpeed,
                    "speedlimit" => ControlSpeedTopic::Speedlimit,
                    _ => {
                        warn!("Unknown speed topic: {}", topic);
                        continue;
                    }
                };
                info!("Changing {} to {} (instantaneous) for {:?}", topic, to, duration);
                let req = PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                    topic: speed_topic,
                    speed: ControlSpeed { speed: *to as u32, precise_speed: *to as f32 },
                });
                if let Err(e) = publishers.publish_vehicle_data(req) {
                    warn!("Failed to publish speed: {}", e);
                }
                tokio::time::sleep(*duration).await;
            }

            Task::SetTelltale { topic, alert } => {
                info!("Setting telltale {} to {}", topic, alert);
                if let Some(tt) = parse_telltale_topic(topic) {
                    let req = PublishVehicleDataRequest::TelltaleStatus(PublishTelltaleStatus {
                        topic: tt,
                        status: ControlTellTaleStatus { alert: *alert },
                    });
                    if let Err(e) = publishers.publish_vehicle_data(req) {
                        warn!("Failed to publish telltale {}: {}", topic, e);
                    }
                } else {
                    warn!("Unknown telltale topic: {}", topic);
                }
            }

            Task::SetAllTelltales { alert } => {
                info!("Setting all telltales to {:?}", alert);
                let all_topics = [
                    "oil-pressure",
                    "engine-temp",
                    "check-engine",
                    "charging-failure",
                    "seatbelt-driver",
                    "seatbelt-passenger",
                    "low-tire-pressure",
                    "airbag",
                    "abs",
                    "brake",
                    "traction",
                    "fog-lights",
                    "park-lights",
                    "hibeam",
                    "lowbeam",
                    "turn-signal-left",
                    "turn-signal-right",
                    "adas",
                    "max-speed-displayed",
                    "speed-limit-displayed",
                    "emergency-light",
                    "open-doors",
                    "open-trunk",
                ];
                for topic in all_topics {
                    if let Some(tt) = parse_telltale_topic(topic) {
                        let req =
                            PublishVehicleDataRequest::TelltaleStatus(PublishTelltaleStatus {
                                topic: tt,
                                status: ControlTellTaleStatus { alert: *alert },
                            });
                        if let Err(e) = publishers.publish_vehicle_data(req) {
                            warn!("Failed to publish telltale {}: {}", topic, e);
                        }
                    }
                }
            }

            Task::SetTirePressure { topic, pressure } => {
                info!("Setting tire pressure {} to {}", topic, pressure);
                if let Some(loc) = parse_tire_topic(topic) {
                    let req = PublishVehicleDataRequest::TirePressure(PublishTirePressure {
                        topic: loc,
                        pressure: ControlTirePressure { pressure: *pressure as u32 },
                    });
                    if let Err(e) = publishers.publish_vehicle_data(req) {
                        warn!("Failed to publish tire pressure {}: {}", topic, e);
                    }
                } else {
                    warn!("Unknown tire topic: {}", topic);
                }
            }

            Task::SetGear { gear } => {
                info!("Setting gear to {:?}", gear);
                let req = PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
                    topic: harry_control_api::vehicle_data::CurrentGearTopic::Gear,
                    gear: ControlCurrentGear { gear: map_gear(gear) },
                });
                if let Err(e) = publishers.publish_vehicle_data(req) {
                    warn!("Failed to publish gear: {}", e);
                }
            }

            Task::SetEngineRpm { rpm } => {
                info!("Setting engine RPM to {}", rpm);
                let req = PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
                    topic: ControlRpmTopic::EngineRpm,
                    rpm: ControlRpm { rpm: *rpm },
                });
                if let Err(e) = publishers.publish_vehicle_data(req) {
                    warn!("Failed to publish engine RPM: {}", e);
                }
            }
            Task::ChangeRpm { from: _, to, duration } => {
                info!("Changing RPM to {} (instantaneous) for {:?}", to, duration);
                let req = PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
                    topic: ControlRpmTopic::EngineRpm,
                    rpm: ControlRpm { rpm: *to },
                });
                if let Err(e) = publishers.publish_vehicle_data(req) {
                    warn!("Failed to publish engine RPM: {}", e);
                }
                tokio::time::sleep(*duration).await;
            }

            Task::ChangeSpeedAndRpm {
                speed_topic,
                speed_from,
                speed_to,
                rpm_from,
                rpm_to,
                duration,
                // Explicitly ignore warning, TODO: Implement in future ADAS expansions
                parking_sensors_range: _,
            } => {
                info!(
                    "Changing speed from {} to {} and RPM from {} to {} over {:?}",
                    speed_from, speed_to, rpm_from, rpm_to, duration
                );
                let speed_topic_enum = match speed_topic.as_str() {
                    "vehicle-speed" => ControlSpeedTopic::VehicleSpeed,
                    _ => {
                        warn!("Unknown speed topic: {}", speed_topic);
                        continue;
                    }
                };
                let speed_req = PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                    topic: speed_topic_enum,
                    speed: ControlSpeed {
                        speed: *speed_to as u32,
                        precise_speed: *speed_to as f32,
                    },
                });
                if let Err(e) = publishers.publish_vehicle_data(speed_req) {
                    warn!("Failed to publish speed: {}", e);
                }

                let rpm_req = PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
                    topic: ControlRpmTopic::EngineRpm,
                    rpm: ControlRpm { rpm: *rpm_to },
                });
                if let Err(e) = publishers.publish_vehicle_data(rpm_req) {
                    warn!("Failed to publish engine RPM: {}", e);
                }

                tokio::time::sleep(*duration).await;
            }

            Task::ClearParkingSensors => {
                info!("Clearing ADAS parking sensors (no-op)");
            }

            Task::Delay(duration) => {
                info!("Waiting {:?}", duration);
                tokio::time::sleep(*duration).await;
            }
        }
    }
}
