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

use concal_api::configuration::ConfigId;
use concal_api::service_fqin::ServiceFqin;

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::hash::Hash;
use std::string::String;
use std::sync::OnceLock;

fn fqin_str(fqin: ServiceFqin) -> String {
    fqin.vm_name + &fqin.package_name + &fqin.service_name + &fqin.instance_name
}

static CONFIG_NAME_RE: OnceLock<Regex> = OnceLock::new();

pub fn validate(config_id: &HashableConfigId) -> Result<(), String> {
    let name = &config_id.config_name;
    if name.is_empty() {
        return Err("Config name cannot be empty".to_string());
    }
    if name.len() > 48 {
        return Err(format!("Config name is too long: {} characters (max 48)", name.len()));
    }
    let re = CONFIG_NAME_RE.get_or_init(|| Regex::new(r"^[a-z0-9]+(-[a-z0-9]+)*$").unwrap());
    if !re.is_match(name) {
        return Err("Config name must consist of lowercase alphanumeric characters and hyphens, cannot start or end with a hyphen, and cannot contain consecutive hyphens".to_string());
    }
    Ok(())
}

#[derive(Debug, Hash, PartialEq, Eq, Clone, Serialize, Deserialize)]
pub struct HashableConfigId {
    service_fqin: String,
    config_name: String,
}

impl HashableConfigId {
    pub fn fields(&self) -> Vec<String> {
        vec![self.service_fqin.clone(), self.config_name.clone()]
    }
    pub fn contains_empty_fields(&self) -> bool {
        self.service_fqin.is_empty() || self.config_name.is_empty()
    }
}

impl From<ConfigId> for HashableConfigId {
    fn from(value: ConfigId) -> Self {
        HashableConfigId {
            service_fqin: fqin_str(value.service_fqin.unwrap()),
            config_name: value.config_name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_id(name: &str) -> HashableConfigId {
        HashableConfigId { service_fqin: "some-service".to_string(), config_name: name.to_string() }
    }

    #[test]
    fn test_validate() {
        // Valid cases: lowercase alphanumeric and single hyphens
        assert!(validate(&make_id("valid-name")).is_ok());
        assert!(validate(&make_id("valid123")).is_ok());
        assert!(validate(&make_id("a-b-c")).is_ok());

        // Invalid cases:
        // Rule: Maximum length of 48 characters
        assert!(validate(&make_id(&"a".repeat(49))).is_err());
        // Rule: Cannot end with a hyphen
        assert!(validate(&make_id("invalid-")).is_err());
        // Rule: Must start with lowercase alphanumeric (cannot start with hyphen)
        assert!(validate(&make_id("-invalid")).is_err());
        // Rule: No consecutive hyphens
        assert!(validate(&make_id("in--valid")).is_err());
        // Rule: Lowercase alphanumeric only (no uppercase)
        assert!(validate(&make_id("Invalid")).is_err());
        // Rule: Lowercase alphanumeric only (no underscores or other special characters)
        assert!(validate(&make_id("invalid_name")).is_err());
        // Rule: Cannot be empty
        assert!(validate(&make_id("")).is_err());
    }
}
