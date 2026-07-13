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

use log::trace;
use rand::prelude::*;
use tire_pressure_publisher_proto::tire_pressure_publisher::TirePressureData;

#[derive(Debug)]
pub(crate) struct TirePressureDataGenerator {
    front_left: f64,
    front_right: f64,
    rear_left: f64,
    rear_right: f64,
}

impl TirePressureDataGenerator {
    pub(crate) fn new() -> Self {
        let mut rng = rand::rng();
        Self {
            front_left: rng.random_range(1.3..4.5),
            front_right: rng.random_range(1.3..4.5),
            rear_left: rng.random_range(1.3..4.5),
            rear_right: rng.random_range(1.3..4.5),
        }
    }

    pub(crate) fn generate(&mut self) -> TirePressureData {
        Self::next_pressure(&mut self.front_left);
        Self::next_pressure(&mut self.front_right);
        Self::next_pressure(&mut self.rear_left);
        Self::next_pressure(&mut self.rear_right);

        trace!("TirePressure generator state: {self:?}");
        let mut message = TirePressureData::new();
        message.front_left = self.front_left;
        message.front_right = self.front_right;
        message.rear_left = self.rear_left;
        message.rear_right = self.rear_right;
        message
    }

    fn next_pressure(pressure: &mut f64) {
        const MIN: f64 = 0.0;
        const MAX: f64 = 5.0;
        let mut rng = rand::rng();
        *pressure = (*pressure + rng.random_range(-0.1..=0.1)).clamp(MIN, MAX);
    }
}
