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
use vhal_proxy_parking_brake_state_proto::parking_brake_state::ParkingBrakeState;

#[derive(Debug)]
pub(crate) struct ParkingBrakeStateGenerator {
    parking_brake_on: bool,
}

impl ParkingBrakeStateGenerator {
    pub(crate) fn new() -> Self {
        // Start with parking_brake_on as false.
        Self { parking_brake_on: false }
    }

    pub(crate) fn generate(&mut self) -> ParkingBrakeState {
        // Toggle the parking_brake_on value for the next generation.
        self.parking_brake_on = !self.parking_brake_on;

        trace!("ParkingBrakeState generator state: {self:?}");
        let mut message = ParkingBrakeState::new();
        message.parking_brake_on = Some(self.parking_brake_on);
        message
    }
}
