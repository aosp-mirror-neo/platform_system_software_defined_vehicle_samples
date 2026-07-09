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

//! Producer native service for the SDV middleware sample.

use anyhow::{Context, Result};
use log::info;
use sdv::mw::SdvComms;
use std::str::FromStr;
use std::sync::Arc;

use sdv_samples_mw_rs_base_service_producer::sdv_main;

static SERVICE_FQIN_STR: &str = "vm-cdc:com.android.sdv.samples.mw.rs.Producer/default";

#[tokio::main]
async fn main() -> Result<()> {
    let log_tag = SERVICE_FQIN_STR
        .split_once(':')
        .map_or("sdv_mw_native_rs_producer", |(_prefix, suffix)| suffix);
    sdv_log::init_logger_permissive(log_tag)?;
    info!("Starting sdv_mw_native_rs_producer");

    binder::ProcessState::start_thread_pool();

    // Create Context
    let fqin = sdv::comms::id::ServiceFqin::from_str(SERVICE_FQIN_STR).context("Parsing FQIN")?;
    let context = sdv::comms::ContextRef::create(fqin);

    // Initialize SdvComms
    let comms = Arc::new(SdvComms { context });

    // Call sdv_main
    sdv_main(comms).await.map_err(|e| anyhow::anyhow!("{e:?}"))
}
