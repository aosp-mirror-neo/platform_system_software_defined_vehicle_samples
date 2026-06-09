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

use protobuf::EnumOrUnknown;
use protobuf::MessageField;
use user_preferences_api::setting::EnumConstraints;
use user_preferences_api::setting::SettingWithConstraints;
use user_preferences_api::setting::setting::Value;
use user_preferences_api::setting::setting_with_constraints::Constraints;
use user_preferences_api::setting::{Setting, SettingDefinition, SettingKind};

pub(crate) const DRIVER_SEAT_SETTINGS: &str = "DRIVER_SEAT";

pub(crate) const SEAT_POSITION: &str = "SEAT_POSITION";

pub(crate) fn seat_position() -> SettingDefinition {
    SettingDefinition {
        kind: EnumOrUnknown::new(SettingKind::PER_USER),
        setting_with_constraints: MessageField::some(SettingWithConstraints {
            setting: MessageField::some(Setting {
                key: SEAT_POSITION.to_string(),
                value: Some(Value::Enum(3)),
                ..Default::default()
            }),
            constraints: Some(Constraints::EnumConstraints(EnumConstraints {
                possible_values: vec![1, 2, 3, 4, 5],
                ..Default::default()
            })),
            ..Default::default()
        }),
        ..Default::default()
    }
}
