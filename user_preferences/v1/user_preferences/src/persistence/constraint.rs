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
use user_preferences_api::setting::{
    EnumConstraints as EnumConstraintsProto, FloatConstraints as FloatConstraintsProto,
    Int32Constraints as Int32ConstraintsProto, Int64Constraints as Int64ConstraintsProto,
    setting_with_constraints::Constraints as ConstraintsProto,
};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Constraint {
    Float(FloatConstraint),
    Int32(Int32Constraint),
    Int64(Int64Constraint),
    Enum(EnumConstraint),
}

fn is_numeric_bound_narrower<T: PartialOrd>(
    new_min: Option<T>,
    new_max: Option<T>,
    old_min: Option<T>,
    old_max: Option<T>,
) -> bool {
    let min_narrowed = match (new_min, old_min) {
        (Some(n), Some(o)) => n > o,
        (Some(_), None) => true,
        _ => false,
    };
    let max_narrowed = match (new_max, old_max) {
        (Some(n), Some(o)) => n < o,
        (Some(_), None) => true,
        _ => false,
    };
    min_narrowed || max_narrowed
}

fn is_int_step_evolution_safe(
    new_step: Option<i64>,
    new_min: Option<i64>,
    old_step: Option<i64>,
    old_min: Option<i64>,
) -> bool {
    match (new_step, old_step) {
        // Removing step constraint is always safe (relaxes restrictions to continuous)
        (None, Some(_)) | (None, None) => true,
        // Introducing step on previously unstepped setting narrows allowable values (unsafe)
        (Some(_), None) => false,
        // Changing step: new_step must divide old_step evenly (refining step),
        // and minimum bound alignment must be preserved.
        // Negative steps are normalized via absolute value.
        (Some(new_step_val), Some(old_step_val)) => {
            let new_step_abs = new_step_val.unsigned_abs();
            let old_step_abs = old_step_val.unsigned_abs();
            if new_step_abs == 0 || old_step_abs == 0 || !old_step_abs.is_multiple_of(new_step_abs)
            {
                return false;
            }
            let old_min_val = old_min.unwrap_or(0);
            let new_min_val = new_min.unwrap_or(0);
            let min_diff = old_min_val.abs_diff(new_min_val);
            min_diff.is_multiple_of(new_step_abs)
        }
    }
}

/// For float step evolution, changing from some step to no step constraint is allowed,
/// but any other float step change is forbidden.
fn is_float_step_evolution_safe(new_step: Option<f32>, old_step: Option<f32>) -> bool {
    match (new_step, old_step) {
        // Changing from some step to no step constraint (Some -> None) or keeping unconstrained (None -> None) is allowed
        (None, _) => true,
        // Keeping identical step value is allowed
        (Some(ns), Some(os)) if ns == os => true,
        // Any other float step change is forbidden
        _ => false,
    }
}

impl Constraint {
    /// Validates whether evolving from `old` to `self` is a safe, non-breaking schema evolution.
    pub fn validate_evolution(&self, old: &Constraint, setting_name: &str) -> SdvResult<()> {
        let narrowed_err = |type_name: &str| {
            Err(SdvStatus::with_message(
                SdvStatusCode::InvalidArgument,
                format!(
                    "Incompatible schema evolution for setting {setting_name}: {type_name} bounds narrowed"
                ),
            ))
        };

        let step_err = |type_name: &str| {
            Err(SdvStatus::with_message(
                SdvStatusCode::InvalidArgument,
                format!(
                    "Incompatible schema evolution for setting {setting_name}: {type_name} step is incompatible"
                ),
            ))
        };

        macro_rules! check_bounds {
            ($n:ident, $o:ident, $type_name:expr) => {
                if is_numeric_bound_narrower($n.min_value, $n.max_value, $o.min_value, $o.max_value)
                {
                    narrowed_err($type_name)
                } else {
                    Ok(())
                }
            };
        }

        match (self, old) {
            (Self::Int32(n), Self::Int32(o)) => {
                check_bounds!(n, o, "Int32")?;
                if !is_int_step_evolution_safe(
                    n.step.map(|s| s as i64),
                    n.min_value.map(|m| m as i64),
                    o.step.map(|s| s as i64),
                    o.min_value.map(|m| m as i64),
                ) {
                    step_err("Int32")
                } else {
                    Ok(())
                }
            }
            (Self::Int64(n), Self::Int64(o)) => {
                check_bounds!(n, o, "Int64")?;
                if !is_int_step_evolution_safe(n.step, n.min_value, o.step, o.min_value) {
                    step_err("Int64")
                } else {
                    Ok(())
                }
            }
            (Self::Float(n), Self::Float(o)) => {
                if matches!(n.min_value, Some(v) if v.is_nan())
                    || matches!(n.max_value, Some(v) if v.is_nan())
                    || matches!(o.min_value, Some(v) if v.is_nan())
                    || matches!(o.max_value, Some(v) if v.is_nan())
                {
                    return Err(SdvStatus::with_message(
                        SdvStatusCode::InvalidArgument,
                        format!(
                            "Incompatible schema evolution for setting {setting_name}: Float bounds cannot be NaN"
                        ),
                    ));
                }
                check_bounds!(n, o, "Float")?;
                if !is_float_step_evolution_safe(n.step, o.step) {
                    step_err("Float")
                } else {
                    Ok(())
                }
            }
            (Self::Enum(n), Self::Enum(o)) => {
                if let Some(removed) =
                    o.possible_values.iter().find(|val| !n.possible_values.contains(val))
                {
                    Err(SdvStatus::with_message(
                        SdvStatusCode::InvalidArgument,
                        format!(
                            "Incompatible schema evolution for setting {setting_name}: removed enum value {removed}"
                        ),
                    ))
                } else {
                    Ok(())
                }
            }
            (a, b) if std::mem::discriminant(a) != std::mem::discriminant(b) => {
                Err(SdvStatus::with_message(
                    SdvStatusCode::InvalidArgument,
                    format!(
                        "Incompatible schema evolution for setting {setting_name}: constraint type changed"
                    ),
                ))
            }
            _ => Ok(()),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Int32Constraint {
    pub min_value: Option<i32>,
    pub max_value: Option<i32>,
    pub step: Option<i32>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Int64Constraint {
    pub min_value: Option<i64>,
    pub max_value: Option<i64>,
    pub step: Option<i64>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EnumConstraint {
    pub possible_values: ::std::vec::Vec<i32>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FloatConstraint {
    pub min_value: Option<f32>,
    pub max_value: Option<f32>,
    pub step: Option<f32>,
}

impl From<ConstraintsProto> for Constraint {
    fn from(value: ConstraintsProto) -> Self {
        match value {
            ConstraintsProto::FloatConstraints(v) => Constraint::Float(FloatConstraint {
                min_value: v.min_value,
                max_value: v.max_value,
                step: v.step,
            }),
            ConstraintsProto::Int32Constraints(v) => Constraint::Int32(Int32Constraint {
                min_value: v.min_value,
                max_value: v.max_value,
                step: v.step,
            }),
            ConstraintsProto::Int64Constraints(v) => Constraint::Int64(Int64Constraint {
                min_value: v.min_value,
                max_value: v.max_value,
                step: v.step,
            }),
            ConstraintsProto::EnumConstraints(v) => {
                Constraint::Enum(EnumConstraint { possible_values: v.possible_values })
            }
            _ => todo!(),
        }
    }
}

impl From<Constraint> for ConstraintsProto {
    fn from(value: Constraint) -> Self {
        match value {
            Constraint::Float(v) => ConstraintsProto::FloatConstraints(FloatConstraintsProto {
                min_value: v.min_value,
                max_value: v.max_value,
                step: v.step,
                ..Default::default()
            }),
            Constraint::Int32(v) => ConstraintsProto::Int32Constraints(Int32ConstraintsProto {
                min_value: v.min_value,
                max_value: v.max_value,
                step: v.step,
                ..Default::default()
            }),
            Constraint::Int64(v) => ConstraintsProto::Int64Constraints(Int64ConstraintsProto {
                min_value: v.min_value,
                max_value: v.max_value,
                step: v.step,
                ..Default::default()
            }),
            Constraint::Enum(v) => ConstraintsProto::EnumConstraints(EnumConstraintsProto {
                possible_values: v.possible_values,
                ..Default::default()
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use user_preferences_api::setting::{
        EnumConstraints as EnumConstraintsProto, FloatConstraints as FloatConstraintsProto,
        Int32Constraints as Int32ConstraintsProto, Int64Constraints as Int64ConstraintsProto,
        setting_with_constraints::Constraints as ConstraintsProto,
    };

    #[test]
    fn constraints_from_constraints_proto_int32() {
        let proto = ConstraintsProto::Int32Constraints(Int32ConstraintsProto {
            min_value: Some(10),
            max_value: Some(20),
            step: Some(2),
            ..Default::default()
        });

        let constraints: Constraint = proto.into();

        assert_eq!(
            constraints,
            Constraint::Int32(Int32Constraint {
                min_value: Some(10),
                max_value: Some(20),
                step: Some(2),
            })
        );
    }

    #[test]
    fn constraints_from_constraints_proto_int64() {
        let proto = ConstraintsProto::Int64Constraints(Int64ConstraintsProto {
            min_value: Some(10),
            max_value: Some(20),
            step: Some(2),
            ..Default::default()
        });

        let constraints: Constraint = proto.into();

        assert_eq!(
            constraints,
            Constraint::Int64(Int64Constraint {
                min_value: Some(10),
                max_value: Some(20),
                step: Some(2),
            })
        );
    }

    #[test]
    fn constraints_from_constraints_proto_float() {
        let proto = ConstraintsProto::FloatConstraints(FloatConstraintsProto {
            min_value: Some(10.0),
            max_value: Some(20.0),
            step: Some(2.0),
            ..Default::default()
        });

        let constraints: Constraint = proto.into();

        assert_eq!(
            constraints,
            Constraint::Float(FloatConstraint {
                min_value: Some(10.0),
                max_value: Some(20.0),
                step: Some(2.0),
            })
        );
    }

    #[test]
    fn constraints_from_constraints_proto_enum() {
        let proto = ConstraintsProto::EnumConstraints(EnumConstraintsProto {
            possible_values: vec![1, 2, 3],
            ..Default::default()
        });

        let constraints: Constraint = proto.into();

        assert_eq!(
            constraints,
            Constraint::Enum(EnumConstraint { possible_values: vec![1, 2, 3] })
        );
    }

    #[test]
    fn constraints_to_constraints_proto_int32() {
        let constraints = Constraint::Int32(Int32Constraint {
            min_value: Some(10),
            max_value: Some(20),
            step: Some(2),
        });

        let proto: ConstraintsProto = constraints.into();

        assert_eq!(
            proto,
            ConstraintsProto::Int32Constraints(Int32ConstraintsProto {
                min_value: Some(10),
                max_value: Some(20),
                step: Some(2),
                ..Default::default()
            })
        );
    }

    #[test]
    fn constraints_to_constraints_proto_int64() {
        let constraints = Constraint::Int64(Int64Constraint {
            min_value: Some(10),
            max_value: Some(20),
            step: Some(2),
        });

        let proto: ConstraintsProto = constraints.into();

        assert_eq!(
            proto,
            ConstraintsProto::Int64Constraints(Int64ConstraintsProto {
                min_value: Some(10),
                max_value: Some(20),
                step: Some(2),
                ..Default::default()
            })
        );
    }

    #[test]
    fn constraints_to_constraints_proto_float() {
        let constraints = Constraint::Float(FloatConstraint {
            min_value: Some(10.0),
            max_value: Some(20.0),
            step: Some(2.0),
        });

        let proto: ConstraintsProto = constraints.into();

        assert_eq!(
            proto,
            ConstraintsProto::FloatConstraints(FloatConstraintsProto {
                min_value: Some(10.0),
                max_value: Some(20.0),
                step: Some(2.0),
                ..Default::default()
            })
        );
    }

    #[test]
    fn constraints_to_constraints_proto_enum() {
        let constraints = Constraint::Enum(EnumConstraint { possible_values: vec![1, 2, 3] });

        let proto: ConstraintsProto = constraints.into();

        assert_eq!(
            proto,
            ConstraintsProto::EnumConstraints(EnumConstraintsProto {
                possible_values: vec![1, 2, 3],
                ..Default::default()
            })
        );
    }

    #[test]
    fn validate_evolution_int32_bounds() {
        let old = Constraint::Int32(Int32Constraint {
            min_value: Some(10),
            max_value: Some(20),
            step: None,
        });

        let safe_new = Constraint::Int32(Int32Constraint {
            min_value: Some(5),
            max_value: Some(25),
            step: None,
        });
        assert!(safe_new.validate_evolution(&old, "test_setting").is_ok());

        let breaking_min = Constraint::Int32(Int32Constraint {
            min_value: Some(15),
            max_value: Some(20),
            step: None,
        });
        assert!(breaking_min.validate_evolution(&old, "test_setting").is_err());

        let breaking_max = Constraint::Int32(Int32Constraint {
            min_value: Some(10),
            max_value: Some(15),
            step: None,
        });
        assert!(breaking_max.validate_evolution(&old, "test_setting").is_err());
    }

    #[test]
    fn validate_evolution_int64_bounds() {
        let old = Constraint::Int64(Int64Constraint {
            min_value: Some(100),
            max_value: Some(200),
            step: None,
        });

        let safe = Constraint::Int64(Int64Constraint {
            min_value: Some(50),
            max_value: Some(250),
            step: None,
        });
        assert!(safe.validate_evolution(&old, "test_setting").is_ok());

        let breaking_min = Constraint::Int64(Int64Constraint {
            min_value: Some(150),
            max_value: Some(200),
            step: None,
        });
        assert!(breaking_min.validate_evolution(&old, "test_setting").is_err());
    }

    #[test]
    fn validate_evolution_float_bounds() {
        let old = Constraint::Float(FloatConstraint {
            min_value: Some(1.0),
            max_value: Some(10.0),
            step: None,
        });

        let safe = Constraint::Float(FloatConstraint {
            min_value: Some(0.0),
            max_value: Some(15.0),
            step: None,
        });
        assert!(safe.validate_evolution(&old, "test_setting").is_ok());

        let breaking_max = Constraint::Float(FloatConstraint {
            min_value: Some(1.0),
            max_value: Some(8.0),
            step: None,
        });
        assert!(breaking_max.validate_evolution(&old, "test_setting").is_err());
    }

    #[test]
    fn validate_evolution_float_nan() {
        let old = Constraint::Float(FloatConstraint {
            min_value: Some(1.0),
            max_value: Some(10.0),
            step: None,
        });

        let nan_min = Constraint::Float(FloatConstraint {
            min_value: Some(f32::NAN),
            max_value: Some(10.0),
            step: None,
        });
        assert!(nan_min.validate_evolution(&old, "test_setting").is_err());

        let nan_max = Constraint::Float(FloatConstraint {
            min_value: Some(1.0),
            max_value: Some(f32::NAN),
            step: None,
        });
        assert!(nan_max.validate_evolution(&old, "test_setting").is_err());
    }

    #[test]
    fn validate_evolution_enum() {
        let old = Constraint::Enum(EnumConstraint { possible_values: vec![1, 2, 3] });

        let safe = Constraint::Enum(EnumConstraint { possible_values: vec![1, 2, 3, 4] });
        assert!(safe.validate_evolution(&old, "test_setting").is_ok());

        let breaking_enum = Constraint::Enum(EnumConstraint { possible_values: vec![1, 3, 4] });
        let err = breaking_enum.validate_evolution(&old, "test_setting").unwrap_err();
        assert!(err.to_string().contains("removed enum value 2"));
    }

    #[test]
    fn validate_evolution_type_changed() {
        let old = Constraint::Int32(Int32Constraint {
            min_value: Some(10),
            max_value: Some(20),
            step: None,
        });
        let new = Constraint::Float(FloatConstraint {
            min_value: Some(10.0),
            max_value: Some(20.0),
            step: None,
        });

        let err = new.validate_evolution(&old, "test_setting").unwrap_err();
        assert!(err.to_string().contains("constraint type changed"));
    }

    #[test]
    fn validate_evolution_int32_step() {
        let old = Constraint::Int32(Int32Constraint {
            min_value: Some(0),
            max_value: Some(100),
            step: Some(4),
        });

        // 1. Refining step (4 -> 2, divisor) is safe
        let safe_refine = Constraint::Int32(Int32Constraint {
            min_value: Some(0),
            max_value: Some(100),
            step: Some(2),
        });
        assert!(safe_refine.validate_evolution(&old, "test_setting").is_ok());

        // 2. Removing step constraint is safe
        let safe_remove = Constraint::Int32(Int32Constraint {
            min_value: Some(0),
            max_value: Some(100),
            step: None,
        });
        assert!(safe_remove.validate_evolution(&old, "test_setting").is_ok());

        // 3. Coarsening step (4 -> 8) is breaking
        let breaking_coarsen = Constraint::Int32(Int32Constraint {
            min_value: Some(0),
            max_value: Some(100),
            step: Some(8),
        });
        assert!(breaking_coarsen.validate_evolution(&old, "test_setting").is_err());

        // 4. Unaligned step (4 -> 3) is breaking
        let breaking_unaligned = Constraint::Int32(Int32Constraint {
            min_value: Some(0),
            max_value: Some(100),
            step: Some(3),
        });
        assert!(breaking_unaligned.validate_evolution(&old, "test_setting").is_err());

        // 5. Negative step takes absolute value (-2 -> 2 divides 4 evenly) -> safe
        let safe_negative = Constraint::Int32(Int32Constraint {
            min_value: Some(0),
            max_value: Some(100),
            step: Some(-2),
        });
        assert!(safe_negative.validate_evolution(&old, "test_setting").is_ok());

        // 6. Zero step is breaking
        let breaking_zero = Constraint::Int32(Int32Constraint {
            min_value: Some(0),
            max_value: Some(100),
            step: Some(0),
        });
        assert!(breaking_zero.validate_evolution(&old, "test_setting").is_err());
    }

    #[test]
    fn validate_evolution_float_step() {
        let old_with_step = Constraint::Float(FloatConstraint {
            min_value: Some(0.0),
            max_value: Some(100.0),
            step: Some(2.0),
        });

        // 1. Removing step constraint (Some(2.0) -> None) is safe
        let safe_remove = Constraint::Float(FloatConstraint {
            min_value: Some(0.0),
            max_value: Some(100.0),
            step: None,
        });
        assert!(safe_remove.validate_evolution(&old_with_step, "test_setting").is_ok());

        // 2. Keeping the exact same step (Some(2.0) -> Some(2.0)) is safe
        let safe_same = Constraint::Float(FloatConstraint {
            min_value: Some(0.0),
            max_value: Some(100.0),
            step: Some(2.0),
        });
        assert!(safe_same.validate_evolution(&old_with_step, "test_setting").is_ok());

        // 3. Changing float step value (Some(2.0) -> Some(1.0)) is disallowed
        let breaking_change = Constraint::Float(FloatConstraint {
            min_value: Some(0.0),
            max_value: Some(100.0),
            step: Some(1.0),
        });
        assert!(breaking_change.validate_evolution(&old_with_step, "test_setting").is_err());

        // 4. Introducing a float step (None -> Some(2.0)) is breaking
        let old_unconstrained = Constraint::Float(FloatConstraint {
            min_value: Some(0.0),
            max_value: Some(100.0),
            step: None,
        });
        let breaking_introduce = Constraint::Float(FloatConstraint {
            min_value: Some(0.0),
            max_value: Some(100.0),
            step: Some(2.0),
        });
        assert!(breaking_introduce.validate_evolution(&old_unconstrained, "test_setting").is_err());
    }

    #[test]
    fn validate_evolution_int32_step_introducing_fails() {
        let old = Constraint::Int32(Int32Constraint {
            min_value: Some(0),
            max_value: Some(100),
            step: None,
        });

        let breaking = Constraint::Int32(Int32Constraint {
            min_value: Some(0),
            max_value: Some(100),
            step: Some(2),
        });
        assert!(breaking.validate_evolution(&old, "test_setting").is_err());
    }

    #[test]
    fn validate_evolution_int32_step_base_shift() {
        let old = Constraint::Int32(Int32Constraint {
            min_value: Some(10),
            max_value: Some(100),
            step: Some(2),
        });

        // Widening min to 0 with step 2: phase shift (10 - 0) % 2 == 0 -> safe!
        let safe_aligned_shift = Constraint::Int32(Int32Constraint {
            min_value: Some(0),
            max_value: Some(100),
            step: Some(2),
        });
        assert!(safe_aligned_shift.validate_evolution(&old, "test_setting").is_ok());

        // Widening min to 1 with step 2: phase shift (10 - 1) % 2 == 1 != 0 -> breaks even grid!
        let breaking_unaligned_shift = Constraint::Int32(Int32Constraint {
            min_value: Some(1),
            max_value: Some(100),
            step: Some(2),
        });
        assert!(breaking_unaligned_shift.validate_evolution(&old, "test_setting").is_err());
    }
}
