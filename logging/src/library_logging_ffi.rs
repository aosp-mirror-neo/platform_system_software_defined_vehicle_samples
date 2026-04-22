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

//! SDV logging sample for C++-Rust interop.

/// A function callable from C++ that logs a message.
#[unsafe(no_mangle)]
pub extern "C" fn log_message_from_rust_library() {
    log_sdv_rust_lib_sample::log_message_from_rust_library();
}
