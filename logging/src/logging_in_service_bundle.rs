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

//! Implementation of an SDV sample Service Bundle to demonstrate logging.

use log::{debug, info};

unsafe extern "C" {
    fn log_message_from_cpp_library();
}

/// A sample SDV Service Bundle struct.
#[derive(Default)]
pub struct LoggingServiceBundle {}

// Registers the new service bundle with lifecycle manager.
// Logger initialization is done within the macro on Service Bundle creation.
// The log tag is derived from Service Bundle FQIN and will be
// `com_android_sdv_sample_logging_LoggingSampleServiceBundle_instance`.
sdv_lifecycle_client::register_service_bundle!(LoggingServiceBundle);

impl ServiceBundle for LoggingServiceBundle {
    /// Creates a new instance of the service bundle.
    fn new(_context: ContextRef) -> LoggingServiceBundle {
        info!("Logging sample service bundle successfully created!");
        LoggingServiceBundle {}
    }

    fn on_start(&mut self) {
        info!("Logging sample service bundle successfully started!");
        // SAFETY: This is safe regardless of whether logger has already
        // been initialized, as a default logger is installed prior to that.
        unsafe {
            log_message_from_cpp_library();
        }
    }

    fn on_stop(&mut self) {
        info!("Logging sample service bundle successfully stopped!");
    }
}

impl Drop for LoggingServiceBundle {
    fn drop(&mut self) {
        debug!("Logging sample service bundle successfully dropped!");
    }
}
