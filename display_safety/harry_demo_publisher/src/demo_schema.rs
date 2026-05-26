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

use oem_harry_vehicle_messages_catalog_v1::vehicledata::Gear;
use serde::Deserialize;

#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "type")]
pub enum JsonStep {
    SetGear {
        gear: String,
    },
    SetEngineRpm {
        rpm: u32,
    },
    SetTelltale {
        telltale: String,
        state: bool,
    },
    SetAllTelltales {
        state: bool,
    },
    SetTirePressure {
        location: String,
        pressure: i32,
    },
    Delay {
        duration_ms: u64,
    },
    ChangeSpeed {
        topic: String,
        from: i32,
        to: i32,
        duration_ms: u64,
    },
    ChangeRpm {
        from: u32,
        to: u32,
        duration_ms: u64,
    },
    ChangeSpeedAndRpm {
        speed_topic: String,
        speed_from: i32,
        speed_to: i32,
        rpm_from: u32,
        rpm_to: u32,
        duration_ms: u64,
    },
    ChangeSpeedAndRpmWithParking {
        speed_topic: String,
        speed_from: i32,
        speed_to: i32,
        rpm_from: u32,
        rpm_to: u32,
        duration_ms: u64,
        d_start: f32,
        d_end: f32,
    },
    ChangeRangeRemaining {
        topic: String,
        from: f32,
        to: f32,
        duration_ms: u64,
    },
    ClearParkingSensors,
}

pub fn parse_gear(s: &str) -> Gear {
    match s.to_uppercase().as_str() {
        "P" => Gear::P,
        "D" => Gear::D,
        "R" => Gear::R,
        "N" => Gear::N,
        _ => Gear::P,
    }
}

pub fn parse_location(s: &str) -> String {
    match s.to_lowercase().as_str() {
        "frontleft" | "front_left" | "front-left" => "front-left".to_string(),
        "frontright" | "front_right" | "front-right" => "front-right".to_string(),
        "rearleft" | "rear_left" | "rear-left" => "rear-left".to_string(),
        "rearright" | "rear_right" | "rear-right" => "rear-right".to_string(),
        "fifthwheel" | "fifth_wheel" | "fifth-wheel" => "fifth-wheel".to_string(),
        _ => s.to_string(),
    }
}

pub fn parse_telltale(s: &str) -> String {
    match s.to_lowercase().as_str() {
        "oilpressure" | "oil_pressure" | "oil-pressure" => "oil-pressure".to_string(),
        "enginetemp" | "engine_temp" | "engine-temp" => "engine-temp".to_string(),
        "checkengine" | "check_engine" | "check-engine" => "check-engine".to_string(),
        "chargingfailure" | "charging_failure" | "charging-failure" => {
            "charging-failure".to_string()
        }
        "seatbeltdriver" | "seatbelt_driver" | "seatbelt-driver" => "seatbelt-driver".to_string(),
        "seatbeltpassenger" | "seatbelt_passenger" | "seatbelt-passenger" => {
            "seatbelt-passenger".to_string()
        }
        "lowtirepressure" | "low_tire_pressure" | "low-tire-pressure" => {
            "low-tire-pressure".to_string()
        }
        "airbag" => "airbag".to_string(),
        "abs" => "abs".to_string(),
        "brake" => "brake".to_string(),
        "traction" => "traction".to_string(),
        "foglights" | "fog_lights" | "fog-lights" => "fog-lights".to_string(),
        "parklights" | "park_lights" | "park-lights" => "park-lights".to_string(),
        "hibeam" | "hi_beam" | "hi-beam" => "hibeam".to_string(),
        "lowbeam" | "low_beam" | "low-beam" => "lowbeam".to_string(),
        "turnsignalleft" | "turn_signal_left" | "turn-signal-left" => {
            "turn-signal-left".to_string()
        }
        "turnsignalright" | "turn_signal_right" | "turn-signal-right" => {
            "turn-signal-right".to_string()
        }
        "adas" => "adas".to_string(),
        "maxspeeddisplayed" | "max_speed_displayed" | "max-speed-displayed" => {
            "max-speed-displayed".to_string()
        }
        "speedlimitdisplayed" | "speed_limit_displayed" | "speed-limit-displayed" => {
            "speed-limit-displayed".to_string()
        }
        "emergencylight" | "emergency_light" | "emergency-light" => "emergency-light".to_string(),
        "opendoors" | "open_doors" | "open-doors" => "open-doors".to_string(),
        "opentrunk" | "open_trunk" | "open-trunk" => "open-trunk".to_string(),
        _ => s.to_string(),
    }
}

pub fn parse_speed_topic(s: &str) -> String {
    match s.to_lowercase().as_str() {
        "vehiclespeed" | "vehicle_speed" | "vehicle-speed" => "vehicle-speed".to_string(),
        "maxspeed" | "max_speed" | "max-speed" => "max-speed".to_string(),
        "speedlimit" | "speed_limit" | "speed-limit" => "speedlimit".to_string(),
        _ => s.to_string(),
    }
}
