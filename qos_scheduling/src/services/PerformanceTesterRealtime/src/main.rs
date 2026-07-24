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

//! Shared library implementing 'PerformanceTesterRealtime' service bundle logic.

#![allow(unused_imports)]

use futures::Stream;
use futures_util::stream::StreamExt;
use log::{debug, error, info, warn};
use sdv::mw::RpcClient;
use sdv::mw::SdvComms;
use sdv::mw::{Availability, Communicate, SubscribeOptions, clientlib};
use sdv::status::SdvResult;
use std::fmt::Debug;
use std::pin::Pin;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use scheduling_tester_proto::scheduling_tester_service::SchedulingPerformanceTestRequest;
use scheduling_tester_proto::scheduling_tester_service::SchedulingPerformanceTestResponse;

sdv::lifecycle::register_service_bundle!(PerformanceTesterRealtimeServiceBundle);

struct PerformanceTesterRealtimeServiceBundle {
    cancellation_token: Option<CancellationToken>,
    context: ContextRef,
}

impl ServiceBundle for PerformanceTesterRealtimeServiceBundle {
    fn new(context: ContextRef) -> Self {
        if let Err(err) = sdv::tracing::try_init_tracing() {
            warn!("Failed to init service bundles tracing: {err}");
        }
        Self { cancellation_token: None, context }
    }

    fn on_start(&mut self) {
        debug!("on_start called for service bundle...");
        let context = self.context;
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());
        let Ok(runtime) =
            tokio::runtime::Builder::new_current_thread().enable_time().enable_io().build()
        else {
            panic!("Failed to start the runtime!");
        };
        debug!("spawning thread for service bundle...");
        let _ = std::thread::spawn(move || {
            runtime.block_on(async move {
                let comms = Arc::new(SdvComms{context});
                debug!("Calling sdv_main...");
                let res = tokio::select! {
                    res = sdv_main(comms) => res,
                    () = cancellation_token.cancelled() => Err(sdv::status::SdvStatus::new(sdv::status::SdvStatusCode::Cancelled)),
                };
                error!("Service bundle loop stopped: {res:?}.");
            });
            drop(runtime);
        });
    }

    fn on_stop(&mut self) {
        self.cancellation_token.as_mut().expect("Must have been created on_start").cancel();
        self.cancellation_token = None;
    }
}

async fn sdv_main(comms: Arc<dyn Communicate>) -> sdv::status::SdvResult<()> {
    info!("Starting service bundle 'PerformanceTesterRealtime'");

    debug!("Creating service bundle...");
    let  _service_bundle =
        match sdv_mw_rs_com_google_sdv_sample_qos_scheduling_performance_tester_realtime::PerformanceTesterRealtime::builder()
            .set_comms(comms.clone())
            .set_server_qos_scheduling_tester_realtime(Arc::new(SchedulingPerformanceTesterRpcImpl::new()))
            .build()
            .await {
            Ok(service) => service,
            Err(e) => {
                error!("Failed to build service bundle: {e}");
                return Err(sdv::status::SdvStatus::with_message(sdv::status::SdvStatusCode::Internal, e.to_string()));
            }
        };

    std::future::pending::<()>().await;

    Ok(())
}

struct SchedulingPerformanceTesterRpcImpl {}

impl SchedulingPerformanceTesterRpcImpl {
    fn new() -> Self {
        Self {}
    }
}

#[async_trait::async_trait]
impl com_google_sdv_sample_qos_scheduling_scheduling_performance_tester_rpc::Interface
    for SchedulingPerformanceTesterRpcImpl
{
    async fn StartSchedulingPerformanceTest(
        &self,
        _caller_id: sdv::comms::id::ServiceFqin,
        request: &SchedulingPerformanceTestRequest,
    ) -> sdv::status::SdvResult<SchedulingPerformanceTestResponse> {
        info!(
            "Received request on PerformanceTesterRealtime/SchedulingPerformanceTester: {:?}",
            request
        );

        let fqin = sdv::comms::id::ServiceFqin::from_str(
            "vm:com.google.sdv.sample.qos_scheduling.PerformanceTesterRealtime/instance",
        )
        .map_err(|e| {
            sdv::status::SdvStatus::with_message(
                sdv::status::SdvStatusCode::Internal,
                e.to_string(),
            )
        })?;

        let scheduling_config = sdv_service_bundles_scheduling::get_scheduling_configuration(&fqin)
            .map_err(|e| {
                sdv::status::SdvStatus::with_message(
                    sdv::status::SdvStatusCode::Internal,
                    e.to_string(),
                )
            })?;

        let thread_config =
            scheduling_config.thread_scheduling_configuration.get("execution-thread").cloned();

        // Verify privilege override: CUSTOM preset has is_privileged: true (CAP_SYS_NICE).
        // Attempting to set real-time scheduling policy should succeed even without explicit rlimit_rtprio in config.
        if let Some(ref cfg) = thread_config {
            match sdv_sample_qos_common::set_scheduling_policy(cfg) {
                Ok(_) => {
                    info!(
                        "PerformanceTesterRealtime verified privilege override: successfully applied RT priority under CUSTOM preset as expected."
                    );
                    const SCHED_OTHER: i32 = 0;
                    info!("Demonstrating SCHED_FLAG_RESET_ON_FORK behavior via fork...");
                    // SAFETY: fork is called to verify scheduling policy inheritance in the child process using nix wrapper; child only calls async-signal-safe functions.
                    match unsafe { nix::unistd::fork() } {
                        Ok(nix::unistd::ForkResult::Child) => {
                            // SAFETY: Child process retrieves its scheduling policy via libc::sched_getscheduler and exits.
                            unsafe {
                                let child_policy = libc::sched_getscheduler(0);
                                libc::_exit(child_policy);
                            }
                        }
                        Ok(nix::unistd::ForkResult::Parent { child }) => {
                            match nix::sys::wait::waitpid(child, None) {
                                Ok(nix::sys::wait::WaitStatus::Exited(_, exit_code)) => {
                                    if exit_code == SCHED_OTHER {
                                        info!(
                                            "SCHED_FLAG_RESET_ON_FORK verified: child process policy successfully reset to SCHED_OTHER (0)!"
                                        );
                                    } else {
                                        error!(
                                            "SCHED_FLAG_RESET_ON_FORK failed: child process inherited policy {}",
                                            exit_code
                                        );
                                    }
                                }
                                Ok(status) => {
                                    error!(
                                        "SCHED_FLAG_RESET_ON_FORK failed: child process did not exit normally: {status:?}"
                                    );
                                }
                                Err(e) => {
                                    error!(
                                        "waitpid failed for child during SCHED_FLAG_RESET_ON_FORK verification: {e}"
                                    );
                                }
                            }
                        }
                        Err(e) => {
                            error!(
                                "Failed to fork child process to verify SCHED_FLAG_RESET_ON_FORK: {e}"
                            );
                        }
                    }
                }
                Err(err) => {
                    warn!(
                        "PerformanceTesterRealtime failed to apply RT priority under CUSTOM preset: {err}"
                    );
                }
            }
        }

        let counter = tokio::task::spawn_blocking(move || {
            sdv_sample_qos_common::run_scheduling_performance_test(thread_config)
        })
        .await
        .unwrap();

        let response = SchedulingPerformanceTestResponse { counter, ..Default::default() };
        Ok(response)
    }
}
