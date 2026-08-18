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
//! Shared library implementing 'PerformanceTesterElevated' service bundle logic.

use log::{debug, error, info, warn};
use sdv::mw::Communicate;
use sdv::mw::SdvComms;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

use scheduling_tester_proto::scheduling_tester_service::SchedulingPerformanceTestRequest;
use scheduling_tester_proto::scheduling_tester_service::SchedulingPerformanceTestResponse;

sdv::lifecycle::register_service_bundle!(PerformanceTesterElevatedServiceBundle);

struct PerformanceTesterElevatedServiceBundle {
    cancellation_token: Option<CancellationToken>,
    context: ContextRef,
}

impl ServiceBundle for PerformanceTesterElevatedServiceBundle {
    fn new(context: ContextRef) -> Self {
        if let Err(err) = sdv::tracing::try_init_tracing() {
            warn!("Failed to init service bundles tracing: {err}");
        }
        Self { cancellation_token: None, context }
    }

    fn on_start(&mut self) {
        debug!("on_start called for service bundle...");
        let context = self.context;
        // Capture the initial nice value of the main process thread before spawning new threads
        // (which are reset to default nice 0 by SCHED_FLAG_RESET_ON_FORK) so we can raise
        // the nice value back.
        // SAFETY: getpriority queries the process nice priority of the current thread.
        let initial_nice = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
        debug!("Captured initial process nice value on_start: {initial_nice}");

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
                let comms = Arc::new(SdvComms { context });
                debug!("Calling sdv_main...");
                let res = tokio::select! {
                    res = sdv_main(comms, initial_nice) => res,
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

async fn sdv_main(comms: Arc<dyn Communicate>, initial_nice: i32) -> sdv::status::SdvResult<()> {
    info!("Starting service bundle 'PerformanceTesterElevated'");

    debug!("Creating service bundle...");
    let _service_bundle =
        match sdv_mw_rs_com_google_sdv_sample_qos_scheduling_performance_tester_elevated::PerformanceTesterElevated::builder()
            .set_comms(comms.clone())
            .set_server_qos_scheduling_tester_elevated(Arc::new(SchedulingPerformanceTesterRpcImpl::new(initial_nice)))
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

struct SchedulingPerformanceTesterRpcImpl {
    initial_nice: i32,
}

impl SchedulingPerformanceTesterRpcImpl {
    fn new(initial_nice: i32) -> Self {
        Self { initial_nice }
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
            "Received request on PerformanceTesterElevated/SchedulingPerformanceTester: {:?}",
            request
        );

        // Due to SCHED_FLAG_RESET_ON_FORK applied at startup, newly spawned Tokio worker threads
        // are automatically reset by the Linux kernel to default nice 0.
        // To run this benchmark with elevated priority, we apply the initial nice value captured
        // during on_start on the main process thread (permitted by the process's rlimit_nice).
        let thread_config = sdv_service_bundles_scheduling_proto::sdv_service_bundles_scheduling::ThreadSchedulingConfiguration {
            nice_value: Some(self.initial_nice),
            ..Default::default()
        };

        let counter = tokio::task::spawn_blocking(move || {
            sdv_sample_qos_common::run_scheduling_performance_test(Some(thread_config))
        })
        .await
        .unwrap();

        let response = SchedulingPerformanceTestResponse { counter, ..Default::default() };
        Ok(response)
    }
}
