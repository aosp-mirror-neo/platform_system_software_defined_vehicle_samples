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

//! Shared library implementing 'PolicyOffender' service bundle logic.

use log::{debug, error, info, warn};
use sdv::mw::{Communicate, SdvComms};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

use scheduling_tester_proto::scheduling_tester_service::SchedulingPerformanceTestRequest;
use scheduling_tester_proto::scheduling_tester_service::SchedulingPerformanceTestResponse;

sdv::lifecycle::register_service_bundle!(PolicyOffenderServiceBundle);

struct PolicyOffenderServiceBundle {
    cancellation_token: Option<CancellationToken>,
    context: ContextRef,
}

impl ServiceBundle for PolicyOffenderServiceBundle {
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
    info!("Starting service bundle 'PolicyOffender'");

    debug!("Creating service bundle...");
    let  _service_bundle =
        match sdv_mw_rs_com_google_sdv_sample_qos_scheduling_policy_offender::PolicyOffender::builder()
            .set_comms(comms.clone())
            .set_server_qos_scheduling_tester_policy_offender(Arc::new(SchedulingPerformanceTesterRpcImpl::new()))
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
        info!("Received request on PolicyOffender/SchedulingPerformanceTester: {:?}", request);

        // We try to set elevated scheduling properties even though our manifest says Normal.
        // This should fail.
        let thread_config = sdv_service_bundles_scheduling_proto::sdv_service_bundles_scheduling::ThreadSchedulingConfiguration {
            policy: Some(1), // SCHED_FIFO
            priority: Some(50),
            ..Default::default()
        };

        // We use the common code to attempt setting the policy.
        match sdv_sample_qos_common::set_scheduling_policy(&thread_config) {
            Ok(_) => {
                error!(
                    "PolicyOffender successfully set elevated scheduling policy! This SHOULD HAVE FAILED."
                );
                return Err(sdv::status::SdvStatus::with_message(
                    sdv::status::SdvStatusCode::PermissionDenied,
                    "Unexpectedly succeeded in setting elevated scheduling policy",
                ));
            }
            Err(err) => {
                info!(
                    "PolicyOffender failed to set elevated scheduling policy as expected: {}",
                    err
                );
            }
        }

        // Verify rlimit enforcement: NORMAL preset has rlimit_nice: 20 (min nice value 0).
        // Attempting to set nice -5 should exceed the rlimit ceiling and fail with EPERM/EACCES.
        let nice_config = sdv_service_bundles_scheduling_proto::sdv_service_bundles_scheduling::ThreadSchedulingConfiguration {
            nice_value: Some(-5),
            ..Default::default()
        };
        match sdv_sample_qos_common::set_scheduling_policy(&nice_config) {
            Ok(_) => {
                error!(
                    "PolicyOffender unexpectedly succeeded in setting nice -5 below preset ceiling! This SHOULD HAVE FAILED."
                );
                return Err(sdv::status::SdvStatus::with_message(
                    sdv::status::SdvStatusCode::PermissionDenied,
                    "Unexpectedly succeeded in setting nice -5 below preset ceiling",
                ));
            }
            Err(err) => {
                info!(
                    "PolicyOffender verified rlimit enforcement: failed to set nice -5 under preset as expected: {}",
                    err
                );
            }
        }

        // Return success because failing to exceed rlimits is the expected (correct) behavior for an offender.
        Ok(SchedulingPerformanceTestResponse { counter: 0, ..Default::default() })
    }
}
