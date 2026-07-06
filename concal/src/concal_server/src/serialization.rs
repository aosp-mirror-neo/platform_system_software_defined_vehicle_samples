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

use crate::concal_impl::{ConCalServiceData, OverrideKey};
use crate::configuration::Configuration;
use crate::hashable_config_id::HashableConfigId;
use crate::versioned_object::VersionedObject;
use protobuf::Message;
use protobuf::descriptor::FileDescriptorSet;
use protobuf::well_known_types::any::Any;
use serde::de::Error as DeError;
use serde::ser::Error as SerError;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashMap;

// --- Helper Translation Functions (Protobuf Messages) ---

fn serialize_proto_map<K, M>(map: &HashMap<K, M>) -> Result<HashMap<K, Vec<u8>>, String>
where
    K: Clone + Eq + std::hash::Hash,
    M: Message,
{
    map.iter()
        .map(|(k, m)| m.write_to_bytes().map(|bytes| (k.clone(), bytes)).map_err(|e| e.to_string()))
        .collect()
}

fn deserialize_proto_map<K, M>(map: HashMap<K, Vec<u8>>) -> Result<HashMap<K, M>, String>
where
    K: Eq + std::hash::Hash,
    M: Message,
{
    map.into_iter()
        .map(|(k, bytes)| M::parse_from_bytes(&bytes).map(|m| (k, m)).map_err(|e| e.to_string()))
        .collect()
}

// --- Configuration Serialization ---

#[derive(Serialize, Deserialize)]
struct SerializableConfiguration {
    data_type_url: String,
    data_value: Vec<u8>,
    descriptor_bytes: Vec<u8>,
    version: String,
}

impl Serialize for Configuration {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let serializable_config = SerializableConfiguration {
            data_type_url: self.data().type_url.clone(),
            data_value: self.data().value.clone(),
            descriptor_bytes: self.descriptor().write_to_bytes().map_err(S::Error::custom)?,
            version: self.version().clone(),
        };
        serializable_config.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Configuration {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let serializable_config = SerializableConfiguration::deserialize(deserializer)?;
        let mut data = Any::new();
        data.type_url = serializable_config.data_type_url;
        data.value = serializable_config.data_value;
        let descriptor = FileDescriptorSet::parse_from_bytes(&serializable_config.descriptor_bytes)
            .map_err(D::Error::custom)?;

        Ok(Configuration::new(data, descriptor, serializable_config.version))
    }
}

// --- ConCalServiceData Serialization ---

#[derive(Serialize, Deserialize)]
struct SerializableConCalServiceData {
    base_configs: Vec<(HashableConfigId, Configuration)>,
    derived_configs: VersionedObject<Vec<(HashableConfigId, Configuration)>>,
    overrides: VersionedObject<Vec<(OverrideKey, Vec<u8>)>>,
    current_update_id: Option<i64>,
}

impl Serialize for ConCalServiceData {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let base_configs: Vec<_> =
            self.base_configs.iter().map(|(k, v)| (k.clone(), v.clone())).collect();

        let derived_versions_vec: Vec<Vec<_>> = self
            .derived_configs
            .versions()
            .iter()
            .map(|map| map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .collect();
        let derived_configs = VersionedObject::from_history(
            derived_versions_vec,
            self.derived_configs.num_versions_kept(),
        );

        let override_versions: Result<Vec<Vec<_>>, _> = self
            .overrides
            .versions()
            .iter()
            .map(|version| {
                serialize_proto_map(version)
                    .map(|map| map.into_iter().collect())
                    .map_err(S::Error::custom)
            })
            .collect();

        let serializable_data = SerializableConCalServiceData {
            base_configs,
            derived_configs,
            overrides: VersionedObject::from_history(
                override_versions?,
                self.overrides.num_versions_kept(),
            ),
            current_update_id: self.current_update_id,
        };

        serializable_data.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ConCalServiceData {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let serializable_data = SerializableConCalServiceData::deserialize(deserializer)?;

        let base_configs: HashMap<_, _> = serializable_data.base_configs.into_iter().collect();

        let (derived_versions_vec, derived_num_versions_kept) =
            serializable_data.derived_configs.into_parts();
        let derived_versions: Vec<HashMap<_, _>> =
            derived_versions_vec.into_iter().map(|vec| vec.into_iter().collect()).collect();
        let derived_configs =
            VersionedObject::from_history(derived_versions, derived_num_versions_kept);

        let (override_versions_vec, override_num_versions_kept) =
            serializable_data.overrides.into_parts();
        let override_versions: Result<Vec<_>, _> = override_versions_vec
            .into_iter()
            .map(|version_vec| {
                let map: HashMap<_, _> = version_vec.into_iter().collect();
                deserialize_proto_map(map).map_err(D::Error::custom)
            })
            .collect();

        Ok(ConCalServiceData {
            base_configs,
            derived_configs,
            overrides: VersionedObject::from_history(
                override_versions?,
                override_num_versions_kept,
            ),
            current_update_id: serializable_data.current_update_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::utilities::test_config;
    use concal_api::config_override::ConfigOverride;
    use std::collections::HashMap;

    #[test]
    fn test_configuration_serde() {
        let config = test_config();
        let serialized = serde_json::to_string(&config).unwrap();
        let deserialized: Configuration = serde_json::from_str(&serialized).unwrap();
        assert_eq!(config, deserialized);
    }

    #[test]
    fn test_concal_service_data_serde() {
        let config1 = test_config();
        let config2 = Configuration::new(
            config1.data().clone(),
            config1.descriptor().clone(),
            "2.0".to_string(),
        );

        let config_id1 = HashableConfigId::from(create_test_config_id("config1"));
        let config_id2 = HashableConfigId::from(create_test_config_id("config2"));

        let mut base_configs = HashMap::new();
        base_configs.insert(config_id1.clone(), config1.clone());

        let mut derived_map = HashMap::new();
        derived_map.insert(config_id2.clone(), config2.clone());
        let derived_configs = VersionedObject::new(derived_map, 3);

        let mut override_map = HashMap::new();
        let mut ovr = ConfigOverride::new();
        ovr.override_id = "ovr1".to_string();
        let override_key =
            OverrideKey { config_id: config_id1.clone(), override_id: "ovr1".to_string() };
        override_map.insert(override_key, ovr);
        let overrides = VersionedObject::new(override_map, 3);

        let data = ConCalServiceData {
            base_configs,
            derived_configs,
            overrides,
            current_update_id: Some(42),
        };

        let serialized = serde_json::to_string(&data).unwrap();
        let deserialized: ConCalServiceData = serde_json::from_str(&serialized).unwrap();
        assert_eq!(data, deserialized);
    }

    fn create_test_config_id(name: &str) -> concal_api::configuration::ConfigId {
        let mut config_id = concal_api::configuration::ConfigId::new();
        config_id.config_name = name.to_string();
        let mut fqin = concal_api::service_fqin::ServiceFqin::new();
        fqin.vm_name = "vm".to_string();
        fqin.package_name = "pkg".to_string();
        fqin.service_name = "svc".to_string();
        fqin.instance_name = "inst".to_string();
        config_id.service_fqin = protobuf::MessageField::some(fqin);
        config_id
    }
}
