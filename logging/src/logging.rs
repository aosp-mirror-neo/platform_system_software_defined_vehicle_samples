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

//! AAOS SDV Rust logging API sample.

use log::{debug, error, info, trace, warn};
use log_sdv_rust_lib_sample::log_message_from_rust_library;
use sdv_log::init_logger;

unsafe extern "C" {
    fn log_message_from_cpp_library();
}

fn call_with_side_effects() -> i32 {
    println!("Hello!");
    42
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    init_logger("logging_sdv_rust_sample")?;

    trace!("test {} log {}", "VERBOSE", call_with_side_effects());
    debug!("test {} log", "DEBUG");
    info!("test {} log", "INFO");
    warn!("test {} log", "WARNING");
    error!("test {} log", "ERROR");

    // SAFETY: This is safe regardless of whether logger has already
    // been initialized, as a default logger is installed prior to that.
    unsafe {
        log_message_from_cpp_library();
    }
    log_message_from_rust_library();

    // panic!() messages are also redirected to logcat

    panic!("test {} log", "FATAL");
}
