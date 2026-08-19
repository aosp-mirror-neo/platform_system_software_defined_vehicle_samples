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

use sdv_status_rs::{SdvResult, SdvStatus, SdvStatusCode};
use serde::{Deserialize, Serialize};
use user_preferences_api::setting::SettingDefinition as SettingDefinitionProto;

use crate::persistence::constraint::Constraint;
use crate::persistence::constraint::{
    EnumConstraint, FloatConstraint, Int32Constraint, Int64Constraint,
};
use crate::persistence::setting::Value;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SettingDefinition {
    pub kind: i32,
    pub name: String,
    pub default_value: Value,
    pub constraint: Option<Constraint>,
}

impl TryFrom<SettingDefinitionProto> for SettingDefinition {
    type Error = SdvStatus;

    fn try_from(proto: SettingDefinitionProto) -> SdvResult<Self> {
        let setting_with_constraints = proto
            .setting_with_constraints
            .into_option()
            .ok_or(SdvStatus::new(SdvStatusCode::NotFound))?;
        let setting = setting_with_constraints
            .setting
            .into_option()
            .ok_or(SdvStatus::new(SdvStatusCode::NotFound))?;
        let constraints = setting_with_constraints.constraints;
        Ok(Self {
            name: setting.key,
            kind: proto.kind.value(),
            default_value: setting.value.ok_or(SdvStatus::new(SdvStatusCode::NotFound))?.into(),
            constraint: constraints.map(|x| x.into()),
        })
    }
}

impl SettingDefinition {
    /// Validates whether evolving from `existing_defs` to `new_defs` is safe and backward-compatible.
    pub fn validate_evolution(
        existing_defs: &[SettingDefinition],
        new_defs: &[SettingDefinition],
    ) -> SdvResult<()> {
        Self::validate_no_removed_settings(existing_defs, new_defs)?;
        Self::validate_existing_settings(existing_defs, new_defs)?;
        Ok(())
    }

    /// Rejects schema evolution if any setting present in `existing_defs` is missing from `new_defs`.
    fn validate_no_removed_settings(
        existing_defs: &[SettingDefinition],
        new_defs: &[SettingDefinition],
    ) -> SdvResult<()> {
        for old_def in existing_defs {
            if !new_defs.iter().any(|d| d.name == old_def.name) {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::InvalidArgument,
                    format!(
                        "Incompatible schema evolution for setting group: setting {} was removed",
                        old_def.name
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Validates type and constraint evolution for all settings existing in both schemas.
    fn validate_existing_settings(
        existing_defs: &[SettingDefinition],
        new_defs: &[SettingDefinition],
    ) -> SdvResult<()> {
        for new_def in new_defs {
            if let Some(old_def) = existing_defs.iter().find(|d| d.name == new_def.name) {
                new_def.validate_setting_evolution(old_def)?;
            }
        }
        Ok(())
    }

    /// Validates that evolving `old_def` into `self` does not mutate data types or break constraints.
    fn validate_setting_evolution(&self, old_def: &SettingDefinition) -> SdvResult<()> {
        if self.kind != old_def.kind {
            return Err(SdvStatus::with_message(
                SdvStatusCode::InvalidArgument,
                format!("Incompatible schema evolution for setting {}: kind changed", self.name),
            ));
        }

        if std::mem::discriminant(&self.default_value)
            != std::mem::discriminant(&old_def.default_value)
        {
            return Err(SdvStatus::with_message(
                SdvStatusCode::InvalidArgument,
                format!(
                    "Incompatible schema evolution for setting {}: data type changed",
                    self.name
                ),
            ));
        }

        match (&self.constraint, &old_def.constraint) {
            (Some(new_c), Some(old_c)) => {
                new_c.validate_evolution(old_c, &self.name)?;
            }
            (Some(_), None) => {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::InvalidArgument,
                    format!(
                        "Incompatible schema evolution for setting {}: constraint introduced on previously unconstrained setting",
                        self.name
                    ),
                ));
            }
            // Removing constraints (None, Some(_)) is backward-compatible as it relaxes restrictions without breaking existing data/clients.
            (None, Some(_)) | (None, None) => {}
        }
        Ok(())
    }

    pub fn is_valid_value(&self, value: &Value) -> SdvResult<()> {
        match (&self.constraint, value) {
            (Some(Constraint::Int32(constraint)), Value::Int32(value)) => {
                self.validate_int32(constraint, *value)
            }
            (Some(Constraint::Int64(constraint)), Value::Int64(value)) => {
                self.validate_int64(constraint, *value)
            }
            (Some(Constraint::Float(constraint)), Value::Float(value)) => {
                self.validate_float(constraint, *value)
            }
            (Some(Constraint::Enum(constraint)), Value::Enum(value)) => {
                self.validate_enum(constraint, *value)
            }
            (None, _) => Ok(()),
            _ => Err(SdvStatus::with_message(
                SdvStatusCode::InvalidArgument,
                format!(
                    "Invalid value type for setting {}. Expected value similar to {:?}, got {:?}",
                    self.name, self.default_value, value
                ),
            )),
        }
    }

    fn validate_int32(&self, constraint: &Int32Constraint, value: i32) -> SdvResult<()> {
        if let Some(min_value) = constraint.min_value {
            if value < min_value {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::InvalidArgument,
                    format!(
                        "Value {} for setting {} is less than the minimum allowed value {}",
                        value, self.name, min_value
                    ),
                ));
            }
        }
        if let Some(max_value) = constraint.max_value {
            if value > max_value {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::InvalidArgument,
                    format!(
                        "Value {} for setting {} is greater than the maximum allowed value {}",
                        value, self.name, max_value
                    ),
                ));
            }
        }
        if let Some(step) = constraint.step {
            let step = step.unsigned_abs();
            let diff = value.abs_diff(constraint.min_value.unwrap_or(0));
            if step == 0 || !diff.is_multiple_of(step) {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::InvalidArgument,
                    format!(
                        "Value {} for setting {} is not a valid step from the minimum value {}",
                        value,
                        self.name,
                        constraint.min_value.unwrap_or(0)
                    ),
                ));
            }
        }
        Ok(())
    }

    fn validate_int64(&self, constraints: &Int64Constraint, value: i64) -> SdvResult<()> {
        if let Some(min_value) = constraints.min_value {
            if value < min_value {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::InvalidArgument,
                    format!(
                        "Value {} for setting {} is less than the minimum allowed value {}",
                        value, self.name, min_value
                    ),
                ));
            }
        }
        if let Some(max_value) = constraints.max_value {
            if value > max_value {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::InvalidArgument,
                    format!(
                        "Value {} for setting {} is greater than the maximum allowed value {}",
                        value, self.name, max_value
                    ),
                ));
            }
        }
        if let Some(step) = constraints.step {
            let step = step.unsigned_abs();
            let diff = value.abs_diff(constraints.min_value.unwrap_or(0));
            if step == 0 || !diff.is_multiple_of(step) {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::InvalidArgument,
                    format!(
                        "Value {} for setting {} is not a valid step from the minimum value {}",
                        value,
                        self.name,
                        constraints.min_value.unwrap_or(0)
                    ),
                ));
            }
        }
        Ok(())
    }

    fn validate_float(&self, constraints: &FloatConstraint, value: f32) -> SdvResult<()> {
        if let Some(min_value) = constraints.min_value {
            if value < min_value {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::InvalidArgument,
                    format!(
                        "Value {} for setting {} is less than the minimum allowed value {}",
                        value, self.name, min_value
                    ),
                ));
            }
        }
        if let Some(max_value) = constraints.max_value {
            if value > max_value {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::InvalidArgument,
                    format!(
                        "Value {} for setting {} is greater than the maximum allowed value {}",
                        value, self.name, max_value
                    ),
                ));
            }
        }
        if let Some(step) = constraints.step {
            if (value - constraints.min_value.unwrap_or(0.0)) % step != 0.0 {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::InvalidArgument,
                    format!(
                        "Value {} for setting {} is not a valid step from the minimum value {}",
                        value,
                        self.name,
                        constraints.min_value.unwrap_or(0.0)
                    ),
                ));
            }
        }
        Ok(())
    }

    fn validate_enum(&self, constraints: &EnumConstraint, value: i32) -> SdvResult<()> {
        if !constraints.possible_values.contains(&value) {
            return Err(SdvStatus::with_message(
                SdvStatusCode::InvalidArgument,
                format!("Value {} for setting {} is not a valid enum value", value, self.name),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::constraint::{Constraint, Int32Constraint};
    use user_preferences_api::setting::{
        Int32Constraints as Int32ConstraintsProto, Setting as SettingProto,
        SettingKind as SettingKindProto, SettingWithConstraints as SettingWithConstraintsProto,
        setting::Value as ValueProto, setting_with_constraints::Constraints as ConstraintsProto,
    };

    #[test]
    fn is_valid_value_int32_valid() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "int32_setting".to_string(),
            default_value: Value::Int32(10),
            constraint: Some(Constraint::Int32(Int32Constraint {
                min_value: Some(0),
                max_value: Some(20),
                step: Some(1),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Int32(10)).is_ok());
    }

    #[test]
    fn is_valid_value_int32_below_min() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "int32_setting".to_string(),
            default_value: Value::Int32(10),
            constraint: Some(Constraint::Int32(Int32Constraint {
                min_value: Some(10),
                max_value: Some(20),
                step: Some(1),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Int32(9)).is_err());
    }

    #[test]
    fn is_valid_value_int32_above_max() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "int32_setting".to_string(),
            default_value: Value::Int32(10),
            constraint: Some(Constraint::Int32(Int32Constraint {
                min_value: Some(0),
                max_value: Some(10),
                step: Some(1),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Int32(11)).is_err());
    }

    #[test]
    fn is_valid_value_int32_invalid_step() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "int32_setting".to_string(),
            default_value: Value::Int32(10),
            constraint: Some(Constraint::Int32(Int32Constraint {
                min_value: Some(0),
                max_value: Some(20),
                step: Some(2),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Int32(11)).is_err());
    }

    #[test]
    fn is_valid_value_int64_valid() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "int64_setting".to_string(),
            default_value: Value::Int64(10),
            constraint: Some(Constraint::Int64(Int64Constraint {
                min_value: Some(0),
                max_value: Some(20),
                step: Some(1),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Int64(10)).is_ok());
    }

    #[test]
    fn is_valid_value_int64_below_min() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "int64_setting".to_string(),
            default_value: Value::Int64(10),
            constraint: Some(Constraint::Int64(Int64Constraint {
                min_value: Some(10),
                max_value: Some(20),
                step: Some(1),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Int64(9)).is_err());
    }

    #[test]
    fn is_valid_value_int64_above_max() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "int64_setting".to_string(),
            default_value: Value::Int64(10),
            constraint: Some(Constraint::Int64(Int64Constraint {
                min_value: Some(0),
                max_value: Some(10),
                step: Some(1),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Int64(11)).is_err());
    }

    #[test]
    fn is_valid_value_int64_invalid_step() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "int64_setting".to_string(),
            default_value: Value::Int64(10),
            constraint: Some(Constraint::Int64(Int64Constraint {
                min_value: Some(0),
                max_value: Some(20),
                step: Some(2),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Int64(11)).is_err());
    }

    #[test]
    fn is_valid_value_float_valid() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "float_setting".to_string(),
            default_value: Value::Float(10.0),
            constraint: Some(Constraint::Float(FloatConstraint {
                min_value: Some(0.0),
                max_value: Some(20.0),
                step: Some(1.0),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Float(10.0)).is_ok());
    }

    #[test]
    fn is_valid_value_float_below_min() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "float_setting".to_string(),
            default_value: Value::Float(10.0),
            constraint: Some(Constraint::Float(FloatConstraint {
                min_value: Some(10.0),
                max_value: Some(20.0),
                step: Some(1.0),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Float(9.0)).is_err());
    }

    #[test]
    fn is_valid_value_float_above_max() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "float_setting".to_string(),
            default_value: Value::Float(10.0),
            constraint: Some(Constraint::Float(FloatConstraint {
                min_value: Some(0.0),
                max_value: Some(10.0),
                step: Some(1.0),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Float(11.0)).is_err());
    }

    #[test]
    fn is_valid_value_float_invalid_step() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "float_setting".to_string(),
            default_value: Value::Float(10.0),
            constraint: Some(Constraint::Float(FloatConstraint {
                min_value: Some(0.0),
                max_value: Some(20.0),
                step: Some(2.0),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Float(11.0)).is_err());
    }

    #[test]
    fn is_valid_value_enum_valid() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "enum_setting".to_string(),
            default_value: Value::Enum(1),
            constraint: Some(Constraint::Enum(EnumConstraint { possible_values: vec![1, 2, 3] })),
        };

        assert!(setting_definition.is_valid_value(&Value::Enum(1)).is_ok());
    }

    #[test]
    fn is_valid_value_enum_invalid() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "enum_setting".to_string(),
            default_value: Value::Enum(1),
            constraint: Some(Constraint::Enum(EnumConstraint { possible_values: vec![1, 2, 3] })),
        };

        assert!(setting_definition.is_valid_value(&Value::Enum(4)).is_err());
    }

    #[test]
    fn is_valid_value_invalid_value_type() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "int32_setting".to_string(),
            default_value: Value::Int32(10),
            constraint: Some(Constraint::Int32(Int32Constraint {
                min_value: Some(0),
                max_value: Some(20),
                step: Some(1),
            })),
        };

        assert!(setting_definition.is_valid_value(&Value::Bool(true)).is_err());
    }

    #[test]
    fn is_valid_value_no_constraint() {
        let setting_definition = SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "no_constraint_setting".to_string(),
            default_value: Value::Int32(10),
            constraint: None,
        };

        assert!(setting_definition.is_valid_value(&Value::Int32(10)).is_ok());
        assert!(setting_definition.is_valid_value(&Value::Int32(5)).is_ok());
        assert!(setting_definition.is_valid_value(&Value::Bool(true)).is_ok());
    }

    #[test]
    fn setting_definition_from_setting_definition_proto() {
        let proto = SettingDefinitionProto {
            kind: SettingKindProto::PER_USER.into(),
            setting_with_constraints: Some(SettingWithConstraintsProto {
                setting: Some(SettingProto {
                    key: "int32_setting".to_string(),
                    value: Some(ValueProto::Int32(10)),
                    ..Default::default()
                })
                .into(),
                constraints: Some(ConstraintsProto::Int32Constraints(Int32ConstraintsProto {
                    min_value: Some(0),
                    max_value: Some(20),
                    step: Some(1),
                    ..Default::default()
                })),
                ..Default::default()
            })
            .into(),
            ..Default::default()
        };

        let setting_definition: SettingDefinition = proto.try_into().unwrap();

        assert_eq!(setting_definition.kind, SettingKindProto::PER_USER as i32);
        assert_eq!(setting_definition.name, "int32_setting");
        assert_eq!(setting_definition.default_value, Value::Int32(10));
        assert_eq!(
            setting_definition.constraint,
            Some(Constraint::Int32(Int32Constraint {
                min_value: Some(0),
                max_value: Some(20),
                step: Some(1),
            }))
        );
    }

    #[test]
    fn validate_evolution_safe_addition_succeeds() {
        let old_defs = vec![SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "setting1".to_string(),
            default_value: Value::Int32(10),
            constraint: None,
        }];
        let new_defs = vec![
            SettingDefinition {
                kind: SettingKindProto::PER_USER as i32,
                name: "setting1".to_string(),
                default_value: Value::Int32(10),
                constraint: None,
            },
            SettingDefinition {
                kind: SettingKindProto::PER_USER as i32,
                name: "setting2".to_string(),
                default_value: Value::Int32(20),
                constraint: None,
            },
        ];

        assert!(SettingDefinition::validate_evolution(&old_defs, &new_defs).is_ok());
    }

    #[test]
    fn validate_evolution_removed_setting_fails() {
        let old_defs = vec![
            SettingDefinition {
                kind: SettingKindProto::PER_USER as i32,
                name: "setting1".to_string(),
                default_value: Value::Int32(10),
                constraint: None,
            },
            SettingDefinition {
                kind: SettingKindProto::PER_USER as i32,
                name: "setting2".to_string(),
                default_value: Value::Int32(20),
                constraint: None,
            },
        ];
        let new_defs = vec![SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "setting1".to_string(),
            default_value: Value::Int32(10),
            constraint: None,
        }];

        let err = SettingDefinition::validate_evolution(&old_defs, &new_defs).unwrap_err();
        assert!(err.to_string().contains("setting setting2 was removed"));
    }

    #[test]
    fn validate_evolution_data_type_changed_fails() {
        let old_defs = vec![SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "setting1".to_string(),
            default_value: Value::Int32(10),
            constraint: None,
        }];
        let new_defs = vec![SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "setting1".to_string(),
            default_value: Value::Float(10.0),
            constraint: None,
        }];

        let err = SettingDefinition::validate_evolution(&old_defs, &new_defs).unwrap_err();
        assert!(err.to_string().contains("data type changed"));
    }

    #[test]
    fn validate_evolution_constraint_introduced_fails() {
        let old_defs = vec![SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "setting1".to_string(),
            default_value: Value::Int32(10),
            constraint: None,
        }];
        let new_defs = vec![SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "setting1".to_string(),
            default_value: Value::Int32(10),
            constraint: Some(Constraint::Int32(Int32Constraint {
                min_value: Some(0),
                max_value: Some(20),
                step: None,
            })),
        }];

        let err = SettingDefinition::validate_evolution(&old_defs, &new_defs).unwrap_err();
        assert!(err.to_string().contains("constraint introduced"));
    }

    #[test]
    fn validate_evolution_constraint_removed_succeeds() {
        let old_defs = vec![SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "setting1".to_string(),
            default_value: Value::Int32(10),
            constraint: Some(Constraint::Int32(Int32Constraint {
                min_value: Some(0),
                max_value: Some(20),
                step: None,
            })),
        }];
        let new_defs = vec![SettingDefinition {
            kind: SettingKindProto::PER_USER as i32,
            name: "setting1".to_string(),
            default_value: Value::Int32(10),
            constraint: None,
        }];

        assert!(SettingDefinition::validate_evolution(&old_defs, &new_defs).is_ok());
    }

    #[test]
    fn validate_evolution_kind_changed_fails() {
        let all_kinds =
            [SettingKindProto::SHARED, SettingKindProto::PER_USER, SettingKindProto::PASSTHROUGH];

        for from_kind in all_kinds {
            for to_kind in all_kinds {
                if from_kind == to_kind {
                    continue;
                }

                let old_defs = vec![SettingDefinition {
                    kind: from_kind as i32,
                    name: "setting1".to_string(),
                    default_value: Value::Int32(10),
                    constraint: None,
                }];
                let new_defs = vec![SettingDefinition {
                    kind: to_kind as i32,
                    name: "setting1".to_string(),
                    default_value: Value::Int32(10),
                    constraint: None,
                }];

                let err = SettingDefinition::validate_evolution(&old_defs, &new_defs).unwrap_err();
                assert!(
                    err.to_string().contains("kind changed"),
                    "Expected 'kind changed' error for transition {:?} -> {:?}",
                    from_kind,
                    to_kind
                );
            }
        }
    }
}
