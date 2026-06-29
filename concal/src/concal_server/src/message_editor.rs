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

use protobuf::MessageDyn;
use protobuf::descriptor::FileDescriptorSet;
use protobuf::reflect::FieldDescriptor;
use protobuf::reflect::MessageDescriptor;
use protobuf::reflect::RuntimeType;
use protobuf::reflect::{FileDescriptor, RuntimeFieldType};
use protobuf::text_format::merge_from_str;
use protobuf::well_known_types::any::Any;

#[derive(Debug)]
pub struct MessageEditor {
    msg_descriptor: MessageDescriptor,
    dyn_msg: Box<dyn MessageDyn>,
}

impl MessageEditor {
    pub fn new(data: Any, fds: FileDescriptorSet) -> Result<Self, String> {
        let msg_descriptor = MessageEditor::find_message_descriptor(&data, &fds)?;
        let dyn_msg = MessageEditor::unpack_message(&data, &msg_descriptor)?;
        Ok(MessageEditor { msg_descriptor, dyn_msg })
    }

    pub fn to_any(&self) -> Result<Any, String> {
        match protobuf::well_known_types::any::Any::pack_dyn(self.dyn_msg.as_ref()) {
            Ok(x) => Ok(x),
            Err(e) => Err(format!("Conversion to any failed: {e}")),
        }
    }

    pub fn update_value(&mut self, key: &str, value: &str) -> Result<(), String> {
        let subkeys: Vec<&str> = key.split('.').collect();
        Self::update_value_recursive(self.dyn_msg.as_mut(), &self.msg_descriptor, &subkeys, value)
    }

    fn update_value_recursive(
        msg: &mut dyn MessageDyn,
        desc: &MessageDescriptor,
        subkeys: &[&str],
        value: &str,
    ) -> Result<(), String> {
        match subkeys {
            [] => Err("Empty path".to_string()),
            [key] => {
                if let Some(field) = desc.field_by_name(key) {
                    if let RuntimeFieldType::Singular(_) = field.runtime_field_type() {
                        return Self::update_singular_field(msg, key, value, &field);
                    }
                }
                Err(format!(
                    "Could not find field {key} or unsupported type in {}",
                    desc.full_name()
                ))
            }
            [key, nested_path @ ..] => {
                if let Some(field) = desc.field_by_name(key) {
                    match field.runtime_field_type() {
                        RuntimeFieldType::Map(_, _) if nested_path.len() == 1 => {
                            let map_name = key;
                            let key = nested_path[0];
                            return Self::update_map_field(msg, map_name, key, &field, value);
                        }
                        RuntimeFieldType::Singular(RuntimeType::Message(nested_desc)) => {
                            let nested_msg = field.mut_message(msg);
                            return Self::update_value_recursive(
                                nested_msg,
                                &nested_desc,
                                nested_path,
                                value,
                            );
                        }
                        _ => {}
                    }
                }
                Err(format!(
                    "Could not find field {key} or unsupported nested type in {}",
                    desc.full_name()
                ))
            }
        }
    }

    fn update_singular_field(
        msg: &mut dyn MessageDyn,
        key: &str,
        value: &str,
        field: &FieldDescriptor,
    ) -> Result<(), String> {
        let override_str = Self::construct_singular_textproto(key, value, field);
        merge_from_str(msg, &override_str).map_err(|e| format!("Failed to merge singular: {e:?}"))
    }

    fn update_map_field(
        msg: &mut dyn MessageDyn,
        map_name: &str,
        key: &str,
        field: &FieldDescriptor,
        value: &str,
    ) -> Result<(), String> {
        let override_str = Self::construct_map_textproto(map_name, key, value, field)?;
        merge_from_str(msg, &override_str)
            .map_err(|e| format!("Failed to merge map entry: {e:?} (override: {override_str})"))
    }

    pub fn unpack_message(
        data: &Any,
        message_descriptor: &MessageDescriptor,
    ) -> Result<Box<dyn MessageDyn>, String> {
        let dyn_msg = match data.unpack_dyn(message_descriptor) {
            Ok(x) => x,
            Err(e) => {
                return Err(format!("Failed to unpack dynamic message from data {e}").to_string());
            }
        };
        let dyn_msg = match dyn_msg {
            Some(x) => x,
            None => return Err("Dynamic message contained none value".to_string()),
        };
        Ok(dyn_msg)
    }

    pub fn find_message_descriptor(
        data: &Any,
        metadata: &FileDescriptorSet,
    ) -> Result<MessageDescriptor, String> {
        let file_descriptors = match FileDescriptor::new_dynamic_fds(metadata.file.clone(), &[]) {
            Ok(x) => x,
            Err(e) => return Err(format!("Failed to create file descriptors: {e}").to_string()),
        };
        for fd in file_descriptors {
            for msg in fd.messages() {
                if data.type_url.contains(msg.full_name()) {
                    return Ok(msg);
                }
            }
        }
        Err("Could not find message descriptor".to_string())
    }

    fn construct_singular_textproto(key: &str, value: &str, field: &FieldDescriptor) -> String {
        let mut override_str: String = key.to_string();
        print!("{override_str}");
        match field.singular_runtime_type() {
            RuntimeType::Message(_) => {}
            _ => override_str.push(':'),
        }
        override_str.push_str(value);
        print!("{override_str}");
        override_str
    }

    fn construct_map_textproto(
        map_name: &str,
        key: &str,
        value: &str,
        field: &FieldDescriptor,
    ) -> Result<String, String> {
        let mut override_str = format!("{} {{ ", map_name);
        if let RuntimeFieldType::Map(key_type, _value_type) = field.runtime_field_type() {
            match key_type {
                RuntimeType::String => {
                    override_str.push_str(&format!("key: {:?} ", key));
                }
                _ => {
                    override_str.push_str(&format!("key: {} ", key));
                }
            }
        } else {
            return Err("Expected map field type".to_string());
        }
        override_str.push_str("value: ");
        override_str.push_str(value);
        override_str.push_str(" }");
        Ok(override_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::utilities::load_file_descriptors;
    use protobuf::Message;
    use sdvtestconcal_proto_rust::test_configuration::TestConfiguration;

    fn create_editor() -> MessageEditor {
        let mut test_msg = TestConfiguration::new();
        test_msg.bool_parameter = true;
        test_msg.int_parameter = 42;
        test_msg.str_parameter = "hello".to_string();

        let data = Any::pack(&test_msg).unwrap();
        let fds = load_file_descriptors();
        MessageEditor::new(data, fds).unwrap()
    }

    #[test]
    fn test_update_singular_bool() {
        let mut editor = create_editor();
        assert!(editor.update_value("bool_parameter", "false").is_ok());

        let updated_any = editor.to_any().unwrap();
        let updated_msg = TestConfiguration::parse_from_bytes(&updated_any.value).unwrap();
        assert!(!updated_msg.bool_parameter);
    }

    #[test]
    fn test_update_singular_int() {
        let mut editor = create_editor();
        assert!(editor.update_value("int_parameter", "100").is_ok());

        let updated_any = editor.to_any().unwrap();
        let updated_msg = TestConfiguration::parse_from_bytes(&updated_any.value).unwrap();
        assert_eq!(updated_msg.int_parameter, 100);
    }

    #[test]
    fn test_update_singular_string() {
        let mut editor = create_editor();
        assert!(editor.update_value("str_parameter", "\"world\"").is_ok());

        let updated_any = editor.to_any().unwrap();
        let updated_msg = TestConfiguration::parse_from_bytes(&updated_any.value).unwrap();
        assert_eq!(updated_msg.str_parameter, "world");
    }

    #[test]
    fn test_update_nested_bool() {
        let mut editor = create_editor();
        assert!(editor.update_value("nested_parameter.bool_parameter", "true").is_ok());

        let updated_any = editor.to_any().unwrap();
        let updated_msg = TestConfiguration::parse_from_bytes(&updated_any.value).unwrap();
        assert!(updated_msg.nested_parameter.is_some());
        assert!(updated_msg.nested_parameter.bool_parameter);
    }

    #[test]
    fn test_update_map_value() {
        let mut editor = create_editor();
        assert!(editor.update_value("map_parameter.mykey", "10").is_ok());

        let updated_any = editor.to_any().unwrap();
        let updated_msg = TestConfiguration::parse_from_bytes(&updated_any.value).unwrap();
        assert_eq!(updated_msg.map_parameter.get("mykey"), Some(&10));
    }

    #[test]
    fn test_update_invalid_path() {
        let mut editor = create_editor();
        assert!(editor.update_value("non_existent", "true").is_err());
    }

    #[test]
    fn test_update_empty_path() {
        let mut editor = create_editor();
        assert!(editor.update_value("", "true").is_err());
    }

    #[test]
    fn test_update_map_without_key() {
        let mut editor = create_editor();
        assert!(editor.update_value("map_parameter", "10").is_err());
    }
}
