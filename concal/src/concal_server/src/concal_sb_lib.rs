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

//! SDV ConCal Server Sample Library to be used by the Lifecycle Manager Runner.

#[cfg(test)]
mod tests;

mod concal_impl;
mod configuration;
mod hashable_config_id;
mod message_editor;
mod persistence;
mod serialization;
mod trie;
mod versioned_object;

use crate::concal_impl::SampleOemConCalServiceBundleImpl;

use log::{error, info, warn};
use sdv_mw_rs_com_android_sdv_sample_oem_concal_sample_oem_con_cal_service_bundle::SampleOemConCalServiceBundle as ConCalServiceBundleMw;
use sdv_mw_rs_sdv_comms::SdvComms;
use std::time::Duration;
use std::{sync::Arc, thread};
use tokio_util::sync::CancellationToken;

/// Service bundle struct definition.
pub struct SampleOemConCalServiceBundle {
    // Entry point for comm stack APIs
    context: sdv_comms::ContextRef,
    // Used to shutdown a runtime after on_stop request
    cancellation_token: Option<CancellationToken>,
    background_thread: Option<std::thread::JoinHandle<()>>,
}

impl SampleOemConCalServiceBundle {
    async fn main_loop(cancellation_token: CancellationToken) {
        while !cancellation_token.is_cancelled() {
            thread::sleep(Duration::from_millis(1000));
        }
    }
}

// Register the new service bundle.
sdv_lifecycle_client::register_service_bundle!(SampleOemConCalServiceBundle);

impl ServiceBundle for SampleOemConCalServiceBundle {
    /// Creates a new instance of the SampleOemConCalServiceBundle.
    /// Called when service bundle is created by the system.
    ///
    /// Context object is provided as a parameter that gives access to the
    /// communication stack APIs.
    fn new(context: ContextRef) -> SampleOemConCalServiceBundle {
        SampleOemConCalServiceBundle { context, cancellation_token: None, background_thread: None }
    }

    /// Called when the service bundle is started by the system.
    fn on_start(&mut self) {
        info!("Starting ConCal service bundle...");
        let context = self.context;
        // Create a cancellation token and pass it down the thread to a runtime
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());
        self.background_thread = Some(thread::spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_multi_thread().enable_all().build() else {
                error!("Failed to build tokio runtime on start");
                return;
            };
            rt.block_on(async {
                let fqin = context.get_self_fqin();
                let state_file_path = match crate::persistence::resolve_or_create_state_file(fqin) {
                    Ok(path) => path,
                    Err(e) => {
                        error!("Failed to initialize state file: {}", e);
                        return;
                    }
                };

                let concal = match SampleOemConCalServiceBundleImpl::new(state_file_path) {
                    Ok(c) => Arc::new(c),
                    Err(e) => {
                        error!("Failed to initialize ConCal service: {}", e);
                        return;
                    }
                };

                let _service = match ConCalServiceBundleMw::new(
                    Arc::new(SdvComms { context }),
                    (concal.clone(), concal.clone(), concal.clone(), concal.clone()),
                )
                .await
                {
                    Ok(service) => service,
                    Err(e) => panic!("{e}"),
                };
                Self::main_loop(cancellation_token.clone()).await;
            });
        }));
        info!("ConCal service bundle is running");
    }

    /// Called when the service bundle is stopped by the system in preparation
    /// for shutdown or suspend to RAM/Disc.
    fn on_stop(&mut self) {
        info!("Stopping ConCal service bundle");
        // Trigger cancellation token to exit Tokio runtime execution and drop it
        self.cancellation_token.as_mut().expect("Must have been created on_start").cancel();
        if let Some(thread) = self.background_thread.take() {
            let join_res = thread.join();
            if join_res.is_err() {
                warn!("Could not join thread to stop ConCal service.");
            }
        }
        self.cancellation_token = None;
        info!("ConCal service bundle stopped");
    }
}

/// Called when the service bundle is destroyed by the system.
impl Drop for SampleOemConCalServiceBundle {
    fn drop(&mut self) {
        self.on_stop();
    }
}
