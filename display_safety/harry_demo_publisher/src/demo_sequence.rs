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

use crate::demo_schema::*;
use core::time::Duration;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::Gear;
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[allow(dead_code)]
pub enum Task {
    ChangeSpeed {
        topic: String,
        from: i32,
        to: i32,
        duration: Duration,
    },
    ChangeRangeRemaining {
        topic: String,
        status_from: f32,
        status_to: f32,
        duration: Duration,
    },
    SetTelltale {
        topic: String,
        alert: bool,
    },
    SetAllTelltales {
        alert: bool,
    },
    SetTirePressure {
        topic: String,
        pressure: i32,
    },
    SetGear {
        gear: Gear,
    },
    SetEngineRpm {
        rpm: u32,
    },
    ChangeRpm {
        from: u32,
        to: u32,
        duration: Duration,
    },
    ChangeSpeedAndRpm {
        speed_topic: String,
        speed_from: i32,
        speed_to: i32,
        rpm_from: u32,
        rpm_to: u32,
        duration: Duration,
        parking_sensors_range: Option<(f32, f32)>,
    },
    ClearParkingSensors,
    Delay(Duration),
}

impl Task {
    pub fn change_range_remaining(
        topic: &str,
        status_from: f32,
        status_to: f32,
        duration: Duration,
    ) -> Self {
        Task::ChangeRangeRemaining { topic: topic.to_string(), status_from, status_to, duration }
    }

    pub fn change_speed(topic: &str, from: i32, to: i32, duration: Duration) -> Self {
        Task::ChangeSpeed { topic: topic.to_string(), from, to, duration }
    }

    pub fn set_telltale_alert(topic: &str, alert: bool) -> Self {
        Task::SetTelltale { topic: topic.to_string(), alert }
    }

    pub fn set_all_telltales_alert(alert: bool) -> Self {
        Task::SetAllTelltales { alert }
    }

    pub fn set_tire_pressure(topic: &str, pressure: i32) -> Self {
        Task::SetTirePressure { topic: topic.to_string(), pressure }
    }

    pub fn set_gear(gear: Gear) -> Self {
        Task::SetGear { gear }
    }

    pub fn set_engine_rpm(rpm: u32) -> Self {
        Task::SetEngineRpm { rpm }
    }

    pub fn change_rpm(from: u32, to: u32, duration: Duration) -> Self {
        Task::ChangeRpm { from, to, duration }
    }

    pub fn change_speed_and_rpm(
        speed_topic: &str,
        speed_from: i32,
        speed_to: i32,
        rpm_from: u32,
        rpm_to: u32,
        duration: Duration,
    ) -> Self {
        Task::ChangeSpeedAndRpm {
            speed_topic: speed_topic.to_string(),
            speed_from,
            speed_to,
            rpm_from,
            rpm_to,
            duration,
            parking_sensors_range: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn change_speed_and_rpm_with_parking(
        speed_topic: &str,
        speed_from: i32,
        speed_to: i32,
        rpm_from: u32,
        rpm_to: u32,
        duration: Duration,
        d_start: f32,
        d_end: f32,
    ) -> Self {
        Task::ChangeSpeedAndRpm {
            speed_topic: speed_topic.to_string(),
            speed_from,
            speed_to,
            rpm_from,
            rpm_to,
            duration,
            parking_sensors_range: Some((d_start, d_end)),
        }
    }

    pub fn clear_parking_sensors() -> Self {
        Task::ClearParkingSensors
    }

    pub fn delay(duration: Duration) -> Self {
        Task::Delay(duration)
    }
}

pub struct StepsBuilder {
    pub steps: Vec<Task>,
}

impl StepsBuilder {
    pub fn new() -> Self {
        StepsBuilder { steps: Vec::new() }
    }

    pub fn and_then(mut self, task: Task) -> Self {
        self.steps.push(task);
        self
    }

    pub fn build(self) -> Vec<Task> {
        self.steps
    }
}

/// Creates the highway demo sequence synchronized with the 80-second ADAS simulation.
pub fn create_demo_sequence() -> Vec<Task> {
    StepsBuilder::new()
        // 0s: Driver enters vehicle. Car in Parked mode.
        .and_then(Task::set_gear(Gear::P))
        .and_then(Task::set_engine_rpm(0))
        .and_then(Task::change_speed("vehicle-speed", 0, 0, Duration::from_millis(10)))
        .and_then(Task::set_telltale_alert("speed-limit-displayed", true))
        .and_then(Task::change_speed("speedlimit", 45, 45, Duration::from_millis(10)))
        // Set tire pressure
        .and_then(Task::set_tire_pressure("rear-left", 38))
        .and_then(Task::set_tire_pressure("rear-right", 38))
        .and_then(Task::set_tire_pressure("front-left", 38))
        .and_then(Task::set_tire_pressure("front-right", 38))
        .and_then(Task::delay(Duration::from_secs(3)))
        // 3-6s: All telltales light up briefly (bulb check), then turn off.
        .and_then(Task::set_all_telltales_alert(true))
        .and_then(Task::delay(Duration::from_secs(1)))
        .and_then(Task::set_all_telltales_alert(false))
        .and_then(Task::delay(Duration::from_secs(2)))
        // 6-10s: Seatbelt warning is on, start engine
        .and_then(Task::set_telltale_alert("seatbelt-driver", true))
        .and_then(Task::set_telltale_alert("low-tire-pressure", true))
        .and_then(Task::set_telltale_alert("open-doors", true))
        .and_then(Task::set_telltale_alert("open-trunk", true))
        .and_then(Task::delay(Duration::from_secs(1)))
        .and_then(Task::change_rpm(0, 1200, Duration::from_millis(700)))
        .and_then(Task::change_rpm(1200, 800, Duration::from_millis(400)))
        .and_then(Task::delay(Duration::from_secs(1)))
        .and_then(Task::set_telltale_alert("low-tire-pressure", false))
        .and_then(Task::set_telltale_alert("open-doors", false))
        .and_then(Task::delay(Duration::from_secs(1)))
        .and_then(Task::set_telltale_alert("open-trunk", false))
        // 10-15s: Gear shifts to Reverse
        .and_then(Task::set_gear(Gear::R))
        .and_then(Task::change_speed_and_rpm_with_parking(
            "vehicle-speed",
            0,
            5,
            800,
            1500,
            Duration::from_secs_f32(2.5),
            0.0,
            0.5,
        ))
        .and_then(Task::change_speed_and_rpm_with_parking(
            "vehicle-speed",
            5,
            0,
            1500,
            800,
            Duration::from_secs_f32(2.5),
            0.5,
            1.0,
        ))
        // 15-25s: Gear shifts to Drive, accelerate to 65mph
        .and_then(Task::set_gear(Gear::D))
        .and_then(Task::clear_parking_sensors())
        .and_then(Task::set_telltale_alert("seatbelt-driver", false))
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            0,
            65,
            800,
            3500,
            Duration::from_secs_f32(10.0),
        ))
        // 25-53s: Highway cruise oscillating between 60-65mph.
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            65,
            60,
            3500,
            3200,
            Duration::from_secs_f32(7.0),
        ))
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            60,
            65,
            3200,
            3500,
            Duration::from_secs_f32(7.0),
        ))
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            65,
            60,
            3500,
            3200,
            Duration::from_secs_f32(7.0),
        ))
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            60,
            65,
            3200,
            3500,
            Duration::from_secs_f32(7.0),
        ))
        // 53-59s: Lane change left
        .and_then(Task::set_telltale_alert("turn-signal-left", true))
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            65,
            60,
            3500,
            3200,
            Duration::from_secs_f32(6.0),
        ))
        .and_then(Task::set_telltale_alert("turn-signal-left", false))
        // 59-65s: Cruise in the new lane
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            60,
            65,
            3200,
            3500,
            Duration::from_secs_f32(6.0),
        ))
        // 65-75s: Brake to 0mph
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            65,
            0,
            3500,
            800,
            Duration::from_secs_f32(10.0),
        ))
        // 75-80s: Shift to P
        .and_then(Task::set_gear(Gear::P))
        .and_then(Task::delay(Duration::from_secs(5)))
        .build()
}

/// Creates the original 57-second demo sequence that mimics a city drive.
pub fn create_city_demo_sequence() -> Vec<Task> {
    StepsBuilder::new()
        // Driver enters vehicle. Car in Parked mode.
        // Set initial range remaining
        .and_then(Task::change_range_remaining(
            "range-remaining",
            315.0,
            315.0,
            Duration::from_millis(10),
        ))
        .and_then(Task::set_gear(Gear::P))
        .and_then(Task::set_engine_rpm(0))
        .and_then(Task::change_speed("vehicle-speed", 0, 0, Duration::from_millis(10)))
        .and_then(Task::set_telltale_alert("speed-limit-displayed", true))
        .and_then(Task::change_speed("speedlimit", 45, 45, Duration::from_millis(10)))
        // Set tire pressure
        .and_then(Task::set_tire_pressure("rear-left", 38))
        .and_then(Task::set_tire_pressure("rear-right", 38))
        .and_then(Task::set_tire_pressure("front-left", 38))
        .and_then(Task::set_tire_pressure("front-right", 38))
        // Add a delay so we can see the initial state too
        .and_then(Task::delay(Duration::from_secs(1)))
        // All telltales light up briefly, turn off.
        .and_then(Task::set_all_telltales_alert(true))
        .and_then(Task::delay(Duration::from_secs(1)))
        .and_then(Task::set_all_telltales_alert(false))
        .and_then(Task::delay(Duration::from_secs(2)))
        // Seatbelt warning is on.
        .and_then(Task::set_telltale_alert("seatbelt-driver", true))
        .and_then(Task::set_telltale_alert("low-tire-pressure", true))
        .and_then(Task::set_telltale_alert("open-doors", true))
        .and_then(Task::set_telltale_alert("open-trunk", true))
        .and_then(Task::delay(Duration::from_secs(4)))
        .and_then(Task::set_telltale_alert("low-tire-pressure", false))
        .and_then(Task::set_telltale_alert("open-doors", false))
        .and_then(Task::delay(Duration::from_secs(2)))
        .and_then(Task::set_telltale_alert("open-trunk", false))
        // Start the engine, wait a little.
        .and_then(Task::change_rpm(0, 1200, Duration::from_millis(700)))
        .and_then(Task::change_rpm(1200, 800, Duration::from_millis(400)))
        .and_then(Task::delay(Duration::from_secs(2)))
        // Gear shifts to Reverse
        .and_then(Task::set_gear(Gear::R))
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            0,    // speed_from
            5,    // speed_to
            800,  // rpm_from
            1500, // rpm_to
            Duration::from_secs_f32(1.5),
        ))
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            5,    // speed_from
            0,    // speed_to
            1500, // rpm_from
            800,  // rpm_to
            Duration::from_secs_f32(1.0),
        ))
        .and_then(Task::delay(Duration::from_secs(1)))
        // Gear shifts to Drive
        .and_then(Task::set_gear(Gear::D))
        .and_then(Task::set_telltale_alert("seatbelt-driver", false)) // Driver fastens seatbelt
        // Accelerate from 0 to 40 mph
        // 1st Gear: 0-15 mph, RPM 800 -> 3000
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            0,
            15,
            800,
            3000,
            Duration::from_secs_f32(1.5),
        ))
        // Shift to 2nd Gear: RPM drops, speed 15-30 mph, RPM 2000 -> 3200
        .and_then(Task::set_engine_rpm(2000)) // Simulate gear shift RPM drop
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            15,
            30,
            2000,
            3200,
            Duration::from_secs_f32(2.0),
        ))
        // Shift to 3rd Gear: RPM drops, speed 30-40 mph, RPM 2200 -> 2800
        .and_then(Task::set_engine_rpm(2200)) // Simulate gear shift RPM drop
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            30,
            40,
            2200,
            2800,
            Duration::from_secs_f32(1.5),
        ))
        // Left Indicator turns on, slow down for a turn (40 to 20 mph)
        .and_then(Task::set_telltale_alert("turn-signal-left", true))
        // Look in the mirror then start the turn.
        .and_then(Task::delay(Duration::from_secs(1)))
        // Decelerate: 40-30 mph, RPM 2800 -> 2000 (engine braking/light braking)
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            40,
            30,
            2800,
            2000,
            Duration::from_secs_f32(1.5),
        ))
        // Downshift to 2nd (simulated): RPM might bump or stay, speed 30-20mph, RPM 2500 -> 1800
        .and_then(Task::set_engine_rpm(2500)) // RPM bump for downshift/coasting
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            30,
            20,
            2500,
            1800,
            Duration::from_secs_f32(1.5),
        ))
        .and_then(Task::delay(Duration::from_secs_f32(0.5))) // Completing turn
        .and_then(Task::set_telltale_alert("turn-signal-left", false))
        // Accelerate again from 20 to 40 mph
        // In 2nd gear: 20-30 mph, RPM 1800 -> 3200
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            20,
            30,
            1800,
            3200,
            Duration::from_secs_f32(1.5),
        ))
        // Shift to 3rd Gear: RPM drops, speed 30-40 mph, RPM 2200 -> 2800
        .and_then(Task::set_engine_rpm(2200))
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            30,
            40,
            2200,
            2800,
            Duration::from_secs_f32(1.5),
        ))
        // Right Indicator turns on, slow down for another turn (40 to 20 mph)
        .and_then(Task::set_telltale_alert("turn-signal-right", true))
        // Look in the mirror then start the turn.
        .and_then(Task::delay(Duration::from_secs(1)))
        // Decelerate: 40-30 mph, RPM 2800 -> 2000
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            40,
            30,
            2800,
            2000,
            Duration::from_secs_f32(1.0),
        ))
        // Downshift to 2nd (simulated): RPM might bump or stay, speed 30-20mph, RPM 2500 -> 1800
        .and_then(Task::set_engine_rpm(2500))
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            30,
            20,
            2500,
            1800,
            Duration::from_secs_f32(1.0),
        ))
        .and_then(Task::delay(Duration::from_secs_f32(0.5))) // Completing turn
        .and_then(Task::set_telltale_alert("turn-signal-right", false))
        // Speed up to about 40mph gradually
        // In 2nd gear: 20-30 mph, RPM 1800 -> 3200
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            20,
            30,
            1800,
            3200,
            Duration::from_secs_f32(1.5),
        ))
        // Shift to 3rd Gear: RPM drops, speed 30-40 mph, RPM 2200 -> 2800
        .and_then(Task::set_engine_rpm(2200))
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            30,
            40,
            2200,
            2800,
            Duration::from_secs_f32(1.5),
        ))
        // Keep the speed for a little, update speed limit and range
        .and_then(Task::change_speed("speedlimit", 65, 65, Duration::from_millis(10)))
        .and_then(Task::change_range_remaining(
            "range-remaining",
            315.0,
            312.0,
            Duration::from_secs(7),
        ))
        .and_then(Task::change_speed("speedlimit", 80, 80, Duration::from_millis(10)))
        .and_then(Task::change_range_remaining(
            "range-remaining",
            312.0,
            308.0,
            Duration::from_secs(7),
        ))
        .and_then(Task::change_speed("speedlimit", 65, 65, Duration::from_millis(10)))
        .and_then(Task::change_range_remaining(
            "range-remaining",
            308.0,
            305.0,
            Duration::from_secs(7),
        ))
        // Speed goes down to 0mph in about 3 seconds (coming to a stop)
        // Decelerate in 3rd: 40-25 mph, RPM 2800 -> 1800
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            40,
            25,
            2800,
            1800,
            Duration::from_secs_f32(1.0),
        ))
        // Downshift to 2nd (simulated): 25-10 mph, RPM 2200 -> 1200
        .and_then(Task::set_engine_rpm(2200))
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            25,
            10,
            2200,
            1200,
            Duration::from_secs_f32(1.0),
        ))
        // Downshift to 1st (simulated) / coasting to stop: 10-0 mph, RPM 1500 -> 800 (idle)
        .and_then(Task::set_engine_rpm(1500))
        .and_then(Task::change_speed_and_rpm(
            "vehicle-speed",
            10,
            0,
            1500,
            800,
            Duration::from_secs_f32(1.0),
        ))
        // Gear shifts to Park
        .and_then(Task::set_gear(Gear::P))
        // Start the engine, wait a little.
        .and_then(Task::delay(Duration::from_secs(1)))
        .and_then(Task::change_rpm(800, 0, Duration::from_millis(400)))
        .and_then(Task::delay(Duration::from_secs(2)))
        // Driver removes seatbelt. Seatbelt warning comes on.
        .and_then(Task::set_telltale_alert("seatbelt-driver", true))
        .and_then(Task::set_telltale_alert("open-doors", true))
        .and_then(Task::set_telltale_alert("open-trunk", true))
        .and_then(Task::delay(Duration::from_secs(5))) // Stay in final state for a bit
        // Done
        .build()
}

#[derive(serde::Deserialize, Debug)]
struct JsonSequence {
    steps: Vec<JsonStep>,
}

const DEFAULT_DYNAMIC_PATH: &str = "/data/local/tmp/demo_sequence.json";
const APEX_READONLY_PATH: &str =
    "/apex/com.sdv.google.display_safety/etc/harry/assets/sdv/config/demo_sequence.json";

pub fn load_dynamic_sequence(scenario: &str) -> Vec<Task> {
    let mut config_path = DEFAULT_DYNAMIC_PATH;
    if !Path::new(config_path).exists() {
        config_path = APEX_READONLY_PATH;
    }

    if Path::new(config_path).exists() {
        log::info!("Loading dynamic simulation sequence from: {}", config_path);
        match parse_json_sequence(config_path) {
            Ok(tasks) => return tasks,
            Err(err) => {
                log::error!(
                    "Failed to load dynamic demo sequence from {}: {:?}.",
                    config_path,
                    err
                );
            }
        }
    }

    log::info!("Falling back to hardcoded sequence for scenario: {}", scenario);
    if scenario == "city" { create_city_demo_sequence() } else { create_demo_sequence() }
}

fn parse_json_sequence(path: &str) -> Result<Vec<Task>, Box<dyn std::error::Error>> {
    let mut file = File::open(path)?;
    let mut content = String::new();
    file.read_to_string(&mut content)?;

    let seq: JsonSequence = serde_json::from_str(&content)?;

    let mut builder = StepsBuilder::new();
    for step in seq.steps {
        builder = match step {
            JsonStep::SetGear { gear } => builder.and_then(Task::set_gear(parse_gear(&gear))),
            JsonStep::SetEngineRpm { rpm } => builder.and_then(Task::set_engine_rpm(rpm)),
            JsonStep::SetTelltale { telltale, state } => {
                builder.and_then(Task::set_telltale_alert(&parse_telltale(&telltale), state))
            }
            JsonStep::SetAllTelltales { state } => {
                builder.and_then(Task::set_all_telltales_alert(state))
            }
            JsonStep::SetTirePressure { location, pressure } => {
                builder.and_then(Task::set_tire_pressure(&parse_location(&location), pressure))
            }
            JsonStep::Delay { duration_ms } => {
                builder.and_then(Task::delay(Duration::from_millis(duration_ms)))
            }
            JsonStep::ChangeSpeed { topic, from, to, duration_ms } => {
                builder.and_then(Task::change_speed(
                    &parse_speed_topic(&topic),
                    from,
                    to,
                    Duration::from_millis(duration_ms),
                ))
            }
            JsonStep::ChangeRpm { from, to, duration_ms } => {
                builder.and_then(Task::change_rpm(from, to, Duration::from_millis(duration_ms)))
            }
            JsonStep::ChangeSpeedAndRpm {
                speed_topic,
                speed_from,
                speed_to,
                rpm_from,
                rpm_to,
                duration_ms,
            } => builder.and_then(Task::change_speed_and_rpm(
                &parse_speed_topic(&speed_topic),
                speed_from,
                speed_to,
                rpm_from,
                rpm_to,
                Duration::from_millis(duration_ms),
            )),
            JsonStep::ChangeSpeedAndRpmWithParking {
                speed_topic,
                speed_from,
                speed_to,
                rpm_from,
                rpm_to,
                duration_ms,
                d_start,
                d_end,
            } => builder.and_then(Task::change_speed_and_rpm_with_parking(
                &parse_speed_topic(&speed_topic),
                speed_from,
                speed_to,
                rpm_from,
                rpm_to,
                Duration::from_millis(duration_ms),
                d_start,
                d_end,
            )),
            JsonStep::ChangeRangeRemaining { topic, from, to, duration_ms } => builder.and_then(
                Task::change_range_remaining(&topic, from, to, Duration::from_millis(duration_ms)),
            ),
            JsonStep::ClearParkingSensors => builder.and_then(Task::clear_parking_sensors()),
        };
    }
    Ok(builder.build())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_demo_sequence_has_steps() {
        let seq = create_demo_sequence();
        assert!(!seq.is_empty(), "Demo sequence should not be empty");
    }

    #[test]
    fn test_city_demo_sequence_has_steps() {
        let seq = create_city_demo_sequence();
        assert!(!seq.is_empty(), "City demo sequence should not be empty");
    }
}
