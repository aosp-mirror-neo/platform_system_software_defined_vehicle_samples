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
//! CUJs protobuf messages formatting extension.

// CUJs catalog messages.
use cuj_sample_catalog_proto::foo_message::FooMessage;
use cuj_sample_catalog_proto::foo_rpc::GetFooRequest;
use cuj_sample_catalog_proto::foo_rpc::GetFooResponse;
use cuj_sample_catalog_proto::qux_message::QuxMessage;

/// CUJ message(s) extension for nice formatting.
///
/// Allows to format all messages in one unified way by calling `display` method.
pub trait MessageFormatterExt {
    /// Generates a nice formatted string for one messages.
    ///
    /// Note: Using `String` type` for simplicity, can be migrated to `Display` in future.
    fn display(&self) -> String {
        let message_type_name = Self::get_message_type_name();
        let get_message_fields = self.get_message_fields();
        format!("{message_type_name} [{get_message_fields}]")
    }

    /// Short nice formatted string for one messages.
    fn get_message_fields(&self) -> String;

    /// Type of the message as string.
    fn get_message_type_name() -> &'static str;
}

// Specialization for slices of the messages.
// Allows to log several messages in one line.
impl<T: MessageFormatterExt> MessageFormatterExt for &[T] {
    /// Generates a nice formatted string for slice of Messages.
    fn display(&self) -> String {
        let values = self.iter().fold(String::new(), |string, message| {
            let message_fields = message.get_message_fields();
            if string.is_empty() { message_fields } else { format!("{string}; {message_fields}") }
        });
        let len = self.len();
        let message_type_name = T::get_message_type_name();
        format!("x{len} {message_type_name}(s): [{values}]\n")
    }

    fn get_message_fields(&self) -> String {
        panic!("This method shall be never called on slice of T");
    }

    fn get_message_type_name() -> &'static str {
        T::get_message_type_name()
    }
}

// FooMessage specialization.
// The load can be very big and reduced to the load size value.
impl MessageFormatterExt for FooMessage {
    fn get_message_fields(&self) -> String {
        let load = display_load(&self.load);
        let value = self.value;
        format!("value={value}, {load}")
    }

    fn get_message_type_name() -> &'static str {
        "FooMessage"
    }
}

// QuxMessage specialization.
// The load can be very big and reduced to the load size value.
impl MessageFormatterExt for QuxMessage {
    fn get_message_fields(&self) -> String {
        let load = display_load(&self.load);
        let value = &self.value;
        format!("value={value}, {load}")
    }

    fn get_message_type_name() -> &'static str {
        "QuxMessage"
    }
}

// GetFooRequest specialization.
// The load can be very big and reduced to the load size value.
impl MessageFormatterExt for GetFooRequest {
    fn get_message_fields(&self) -> String {
        let load = display_load(&self.load);
        let request = self.request;
        format!("request={request}, {load}")
    }

    fn get_message_type_name() -> &'static str {
        "GetFooRequest"
    }
}

// GetFooResponse specialization.
// The load can be very big and reduced to the load size value.
impl MessageFormatterExt for GetFooResponse {
    fn get_message_fields(&self) -> String {
        let load = display_load(&self.load);
        let response = self.response;
        format!("response={response}, {load}")
    }

    fn get_message_type_name() -> &'static str {
        "GetFooResponse"
    }
}

// Generates a nice formatted string for optional vector of load.
fn display_load(load: &Option<Vec<u8>>) -> String {
    load.as_ref().map_or("empty load".into(), |load| format!("{} bytes load", load.len()))
}
