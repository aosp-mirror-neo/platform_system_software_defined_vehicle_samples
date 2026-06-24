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
//! Sample VM Health Monitor.

use log::{error, info};
use sdv_lifecycle_client::register_service_bundle;
use tokio_util::sync::CancellationToken;
use vm_health_monitoring::monitor_vm_health;

register_service_bundle!(VmHealthMonitoringServiceBundleRunner);

struct VmHealthMonitoringServiceBundleRunner {
    context: ContextRef,
    cancellation_token: Option<CancellationToken>,
    runtime: Option<tokio::runtime::Runtime>,
    thread_handle: Option<tokio::task::JoinHandle<anyhow::Result<()>>>,
}

impl VmHealthMonitoringServiceBundleRunner {
    async fn main(
        cancellation_token: CancellationToken,
        context: sdv_comms::ContextRef,
    ) -> anyhow::Result<()> {
        let mut tasks = monitor_vm_health(context)?;

        tokio::select! {
            // We use JoinSet::join_next() instead of JoinSet::join_all() to enable fail-fast behavior.
            // If any task returns an error or panics, we want to immediately log the error,
            // shutdown the remaining tasks, and exit.
            Some(res) = tasks.join_next() => {
                match res {
                    Ok(Ok(())) => {
                        info!("One of the coordinator tasks finished unexpectedly.");
                    }
                    Ok(Err(e)) => {
                        error!("Coordinator task failed with error: {:?}", e);
                        tasks.shutdown().await;
                        return Err(e);
                    }
                    Err(e) => {
                        error!("Coordinator task panicked: {:?}", e);
                        tasks.shutdown().await;
                        return Err(anyhow::anyhow!(e));
                    }
                }
            }
            _ = cancellation_token.cancelled() => {
                info!("Cancellation requested. Shutting down tasks...");
            }
        }

        tasks.shutdown().await;
        Ok(())
    }
}

impl ServiceBundle for VmHealthMonitoringServiceBundleRunner {
    fn new(context: sdv_comms::ContextRef) -> Self {
        Self {
            context,
            thread_handle: None,
            cancellation_token: None,
            runtime: tokio::runtime::Builder::new_multi_thread().enable_all().build().ok(),
        }
    }

    fn on_start(&mut self) {
        info!("Service is starting");

        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());

        if let Some(runtime) = &self.runtime {
            self.thread_handle =
                Some(runtime.spawn(Self::main(cancellation_token.clone(), self.context)));
        } else {
            error!("Tokio runtime not created")
        }
        info!("Service is running");
    }

    fn on_stop(&mut self) {
        info!("Service is stopping");

        // Trigger cancellation token to exit Tokio runtime execution and drop it
        if let Some(cancellation_toke) = &self.cancellation_token.take() {
            cancellation_toke.cancel();
        } else {
            error!("Cancellation token not created")
        }

        let Some(handle) = self.thread_handle.take() else {
            error!("on_stop, thread_handle not created");
            return;
        };
        let Some(ref rt) = self.runtime else {
            error!("on_stop, runtime not created");
            return;
        };

        rt.block_on(async move {
            let result = handle.await;
            if result.is_err() {
                error!("Monitoring logic exited with error: {:?}", result.err());
            }
        });

        info!("Service stopped");
    }
}
