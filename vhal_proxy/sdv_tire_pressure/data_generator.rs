/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

use log::trace;
use rand::prelude::*;
use tire_pressure_proto::tire_pressure::TirePressure;

#[derive(Debug)]
pub(crate) struct TirePressureGenerator {
    pressure: f32,
}

impl TirePressureGenerator {
    pub(crate) fn new() -> Self {
        let mut rng = rand::rng();
        Self { pressure: rng.random_range(1.3..4.5) }
    }

    pub(crate) fn generate(&mut self) -> TirePressure {
        Self::next_pressure(&mut self.pressure);

        trace!("TirePressure generator state: {self:?}");
        let mut message = TirePressure::new();
        message.pressure = Some(self.pressure);
        message
    }

    fn next_pressure(pressure: &mut f32) {
        const MIN: f32 = 0.0;
        const MAX: f32 = 5.0;
        let mut rng = rand::rng();
        *pressure = (*pressure + rng.random_range(-0.1..=0.1)).clamp(MIN, MAX);
    }
}
