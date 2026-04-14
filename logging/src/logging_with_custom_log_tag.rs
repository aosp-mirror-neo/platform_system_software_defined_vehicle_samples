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

//! Implementation of an SDV sample Service Bundle to demonstrate logging with
//! custom log tag configured in Service Bundle metadata.

use crate::{ContextRef, ServiceBundle};
use log::info;

unsafe extern "C" {
    fn log_message_from_cpp_library();
}

/// A sample SDV Service Bundle struct.
#[derive(Default)]
pub struct LoggingWithCustomLogTag {}

impl ServiceBundle for LoggingWithCustomLogTag {
    /// Creates a new instance of the service bundle.
    fn new(_context: ContextRef) -> LoggingWithCustomLogTag {
        info!("Logging with custom log tag sample service bundle successfully created!");
        LoggingWithCustomLogTag {}
    }

    fn on_start(&mut self) {
        info!("Logging with custom log tag sample service bundle successfully started!");
        // SAFETY: This is safe regardless of whether logger has already
        // been initialized, as a default logger is installed prior to that.
        unsafe {
            log_message_from_cpp_library();
        }
    }

    fn on_stop(&mut self) {
        info!("Logging with custom log tag sample service bundle successfully stopped!");
    }
}
