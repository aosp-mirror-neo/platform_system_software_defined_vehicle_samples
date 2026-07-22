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
use speed_publisher_proto::speed_publisher::SpeedData;

#[derive(Debug)]
enum State {
    Stopped(Stopped),
    Driving,
}

#[derive(Debug)]
struct Stopped {
    ticks: u64,
}

#[derive(Debug)]
pub(crate) struct SpeedDataGenerator {
    speed: i32,
    road_speed_limit: i32,
    state: State,
}

impl SpeedDataGenerator {
    pub(crate) fn new() -> Self {
        Self { speed: 0, road_speed_limit: 5, state: State::Stopped(Stopped { ticks: 0 }) }
    }

    pub(crate) fn generate(&mut self) -> SpeedData {
        const MIN: i32 = -40;
        const MAX: i32 = 250;

        match self.state {
            State::Stopped(ref mut stopped) => {
                if stopped.ticks == 0 {
                    self.state = State::Driving;
                } else {
                    stopped.ticks -= 1;
                }
            }
            State::Driving => {
                let mut rng = rand::rng();
                // Generate the new speed randomly within `MIN` and `MAX` bounds, with a bigger
                // probability to keep the same speed than for it to change.
                self.speed += rng
                    .random_range::<f32, _>(if self.speed <= MIN {
                        -0.0..=0.7
                    } else if self.speed >= MAX {
                        -0.7..=0.0
                    } else {
                        -0.7..=0.7
                    })
                    .round() as i32;

                if self.speed == 0 {
                    self.state = State::Stopped(Stopped { ticks: rng.random_range(5..30) });
                } else if rng.random_bool(0.005) {
                    self.road_speed_limit = if self.road_speed_limit == 5 { 30 } else { 5 };
                }
            }
        }

        trace!("Speed generator state: {self:?}");
        let mut message = SpeedData::new();
        message.speed = self.speed;
        message.above_speed_limit = self.speed.abs() > self.road_speed_limit;
        message
    }
}
