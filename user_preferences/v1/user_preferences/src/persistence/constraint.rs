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
            (Self::Int32(n), Self::Int32(o)) => check_bounds!(n, o, "Int32"),
            (Self::Int64(n), Self::Int64(o)) => check_bounds!(n, o, "Int64"),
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
                check_bounds!(n, o, "Float")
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
}
