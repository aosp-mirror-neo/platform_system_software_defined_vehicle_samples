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
use std::collections::HashMap;

use rustutils::android::system_properties;
use sdv::mw::SdvComms;
use sdv::mw::clientlib::PublisherDescriptorFull;
use sdv::mw::clientlib::create_publisher;

// Import HAR catalog messages
use oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::{
    CurrentGear, EngineRpm, RangeRemaining, TellTaleStatus, VehicleSpeed,
};

mod demo_schema;
mod demo_sequence;
use demo_sequence::{Task, load_dynamic_sequence};

const LOG_TAG: &str = "harry_demo_publisher";

struct Publishers {
    speed: sdv::mw::Publisher<VehicleSpeed>,
    max_speed: sdv::mw::Publisher<VehicleSpeed>,
    speedlimit: sdv::mw::Publisher<VehicleSpeed>,
    rpm: sdv::mw::Publisher<EngineRpm>,
    gear: sdv::mw::Publisher<CurrentGear>,
    telltales: HashMap<String, sdv::mw::Publisher<TellTaleStatus>>,
    tires: HashMap<String, sdv::mw::Publisher<TirePressure>>,
    range_remaining: sdv::mw::Publisher<RangeRemaining>,
}

use std::sync::{Arc, Mutex};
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

    // Create publishers
    let publishers = create_all_publishers(&mw_comms).await?;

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

async fn create_all_publishers(mw_comms: &SdvComms) -> anyhow::Result<Publishers> {
    let speed =
        create_publisher(mw_comms, &PublisherDescriptorFull::<VehicleSpeed>::new("vehicle-speed"))
            .await?;
    let max_speed =
        create_publisher(mw_comms, &PublisherDescriptorFull::<VehicleSpeed>::new("max-speed"))
            .await?;
    let speedlimit =
        create_publisher(mw_comms, &PublisherDescriptorFull::<VehicleSpeed>::new("speedlimit"))
            .await?;
    let rpm = create_publisher(mw_comms, &PublisherDescriptorFull::<EngineRpm>::new("engine-rpm"))
        .await?;
    let gear =
        create_publisher(mw_comms, &PublisherDescriptorFull::<CurrentGear>::new("current-gear"))
            .await?;

    let telltale_topics = vec![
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
    let mut telltales = HashMap::new();
    for topic in telltale_topics {
        let publ =
            create_publisher(mw_comms, &PublisherDescriptorFull::<TellTaleStatus>::new(topic))
                .await?;
        telltales.insert(topic.to_string(), publ);
    }

    let tire_topics = vec!["front-left", "front-right", "rear-left", "rear-right", "fifth-wheel"];
    let mut tires = HashMap::new();
    for topic in tire_topics {
        let publ = create_publisher(mw_comms, &PublisherDescriptorFull::<TirePressure>::new(topic))
            .await?;
        tires.insert(topic.to_string(), publ);
    }

    let range_remaining = create_publisher(
        mw_comms,
        &PublisherDescriptorFull::<RangeRemaining>::new("range-remaining"),
    )
    .await?;

    Ok(Publishers { speed, max_speed, speedlimit, rpm, gear, telltales, tires, range_remaining })
}

async fn play_steps(publishers: &Publishers, steps: &[Task]) {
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
                let publ = &publishers.range_remaining;
                let data = RangeRemaining { remaining_range: *status_to, ..Default::default() };
                publ.publish(&data).unwrap();
                tokio::time::sleep(*duration).await;
            }

            Task::ChangeSpeed { topic, from, to, duration } => {
                let publ = match topic.as_str() {
                    "vehicle-speed" => &publishers.speed,
                    "max-speed" => &publishers.max_speed,
                    "speedlimit" => &publishers.speedlimit,
                    _ => {
                        warn!("Unknown speed topic: {}", topic);
                        continue;
                    }
                };
                info!("Changing {} from {} to {} over {:?}", topic, from, to, duration);
                let step_ms = 50_u64;
                let total_ms = duration.as_millis() as u64;
                if total_ms == 0 {
                    let data = VehicleSpeed {
                        speed: *to as u32,
                        precise_speed: *to as f32,
                        ..Default::default()
                    };
                    publ.publish(&data).unwrap();
                } else {
                    let steps = (total_ms / step_ms).max(1);
                    for i in 1..=steps {
                        let progress = i as f32 / steps as f32;
                        let ease = ((progress * std::f32::consts::PI / 2.0).sin()).clamp(0.0, 1.0);
                        let cur_speed = *from as f32 + (*to as f32 - *from as f32) * ease;
                        let data = VehicleSpeed {
                            speed: cur_speed.round() as u32,
                            precise_speed: cur_speed,
                            ..Default::default()
                        };
                        publ.publish(&data).unwrap();
                        tokio::time::sleep(Duration::from_millis(step_ms)).await;
                    }
                }
            }
            Task::SetTelltale { topic, alert } => {
                info!("Setting telltale {} to {}", topic, alert);
                if let Some(publ) = publishers.telltales.get(topic) {
                    let data = TellTaleStatus { alert: *alert, ..Default::default() };
                    publ.publish(&data).unwrap();
                } else {
                    warn!("Unknown telltale topic: {}", topic);
                }
            }
            Task::SetAllTelltales { alert } => {
                info!("Setting all telltales to {:?}", alert);
                for publ in publishers.telltales.values() {
                    let data = TellTaleStatus { alert: *alert, ..Default::default() };
                    publ.publish(&data).unwrap();
                }
            }
            Task::SetTirePressure { topic, pressure } => {
                info!("Setting tire pressure {} to {}", topic, pressure);
                if let Some(publ) = publishers.tires.get(topic) {
                    let data = TirePressure { pressure: *pressure as u32, ..Default::default() };
                    publ.publish(&data).unwrap();
                } else {
                    warn!("Unknown tire topic: {}", topic);
                }
            }
            Task::SetGear { gear } => {
                info!("Setting gear to {:?}", gear);
                let data =
                    CurrentGear { gear: protobuf::EnumOrUnknown::new(*gear), ..Default::default() };
                publishers.gear.publish(&data).unwrap();
            }
            Task::SetEngineRpm { rpm } => {
                info!("Setting engine RPM to {}", rpm);
                let data = EngineRpm { rpm: *rpm, ..Default::default() };
                publishers.rpm.publish(&data).unwrap();
            }
            Task::ChangeRpm { from, to, duration } => {
                info!("Changing RPM from {} to {} over {:?}", from, to, duration);
                let step_ms = 50_u64;
                let total_ms = duration.as_millis() as u64;
                if total_ms == 0 {
                    let data = EngineRpm { rpm: *to, ..Default::default() };
                    publishers.rpm.publish(&data).unwrap();
                } else {
                    let steps = (total_ms / step_ms).max(1);
                    for i in 1..=steps {
                        let progress = i as f32 / steps as f32;
                        let ease = ((progress * std::f32::consts::PI / 2.0).sin()).clamp(0.0, 1.0);
                        let cur_rpm = *from as f32 + (*to as f32 - *from as f32) * ease;
                        let data = EngineRpm { rpm: cur_rpm.round() as u32, ..Default::default() };
                        publishers.rpm.publish(&data).unwrap();
                        tokio::time::sleep(Duration::from_millis(step_ms)).await;
                    }
                }
            }
            Task::ChangeSpeedAndRpm {
                speed_topic,
                speed_from,
                speed_to,
                rpm_from,
                rpm_to,
                duration,
                parking_sensors_range: _, // Explicitly ignore warning, TODO: Implement in future ADAS expansions
            } => {
                info!(
                    "Changing speed from {} to {} and RPM from {} to {} over {:?}",
                    speed_from, speed_to, rpm_from, rpm_to, duration
                );
                let speed_publ = match speed_topic.as_str() {
                    "vehicle-speed" => &publishers.speed,
                    _ => {
                        warn!("Unknown speed topic: {}", speed_topic);
                        continue;
                    }
                };
                let step_ms = 50_u64;
                let total_ms = duration.as_millis() as u64;
                if total_ms == 0 {
                    let speed_data = VehicleSpeed {
                        speed: *speed_to as u32,
                        precise_speed: *speed_to as f32,
                        ..Default::default()
                    };
                    speed_publ.publish(&speed_data).unwrap();
                    let rpm_data = EngineRpm { rpm: *rpm_to, ..Default::default() };
                    publishers.rpm.publish(&rpm_data).unwrap();
                } else {
                    let steps = (total_ms / step_ms).max(1);
                    for i in 1..=steps {
                        let progress = i as f32 / steps as f32;
                        let ease = ((progress * std::f32::consts::PI / 2.0).sin()).clamp(0.0, 1.0);
                        let cur_speed =
                            *speed_from as f32 + (*speed_to as f32 - *speed_from as f32) * ease;
                        let cur_rpm = *rpm_from as f32 + (*rpm_to as f32 - *rpm_from as f32) * ease;
                        let speed_data = VehicleSpeed {
                            speed: cur_speed.round() as u32,
                            precise_speed: cur_speed,
                            ..Default::default()
                        };
                        speed_publ.publish(&speed_data).unwrap();
                        let rpm_data =
                            EngineRpm { rpm: cur_rpm.round() as u32, ..Default::default() };
                        publishers.rpm.publish(&rpm_data).unwrap();
                        tokio::time::sleep(Duration::from_millis(step_ms)).await;
                    }
                }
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
