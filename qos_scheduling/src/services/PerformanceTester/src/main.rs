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

//! Shared library implementing 'PerformanceTester' service bundle logic.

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
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use scheduling_tester_proto::scheduling_tester_service::SchedulingPerformanceTestRequest;
use scheduling_tester_proto::scheduling_tester_service::SchedulingPerformanceTestResponse;

type SchedulingTesterClient =
    com_google_sdv_sample_qos_scheduling_scheduling_performance_tester_rpc::Client;

sdv::lifecycle::register_service_bundle!(PerformanceTesterServiceBundle);

struct PerformanceTesterServiceBundle {
    cancellation_token: Option<CancellationToken>,
    context: ContextRef,
}

impl ServiceBundle for PerformanceTesterServiceBundle {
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
    info!("Starting service bundle 'PerformanceTester'");

    debug!("Creating service bundle...");
    let _service_bundle =
        match sdv_mw_rs_com_google_sdv_sample_qos_scheduling_performance_tester::PerformanceTester::builder()
            .set_comms(comms.clone())
            .build()
            .await
        {
            Ok(service) => service,
            Err(e) => {
                error!("Failed to build service bundle: {e}");
                return Err(sdv::status::SdvStatus::with_message(
                    sdv::status::SdvStatusCode::Internal,
                    e.to_string(),
                ));
            }
        };

    let mut futures_join_set = tokio::task::JoinSet::new();

    type Descriptors =
        sdv_mw_rs_com_google_sdv_sample_qos_scheduling_performance_tester::ClientDescriptors<
            SchedulingTesterClient,
        >;

    // Wait for and create all clients in parallel
    let (client_normal, client_elevated, client_realtime, client_policy_offender) = tokio::join!(
        wait_for_and_create_rpc_client(
            comms.as_ref(),
            Descriptors::QOS_SCHEDULING_TESTER_NORMAL,
            "normal",
        ),
        wait_for_and_create_rpc_client(
            comms.as_ref(),
            Descriptors::QOS_SCHEDULING_TESTER_ELEVATED,
            "elevated",
        ),
        wait_for_and_create_rpc_client(
            comms.as_ref(),
            Descriptors::QOS_SCHEDULING_TESTER_REALTIME,
            "realtime",
        ),
        wait_for_and_create_rpc_client(
            comms.as_ref(),
            Descriptors::QOS_SCHEDULING_TESTER_POLICY_OFFENDER,
            "policy-offender",
        ),
    );

    if let (
        Some(client_normal),
        Some(client_elevated),
        Some(client_realtime),
        Some(client_policy_offender),
    ) = (client_normal, client_elevated, client_realtime, client_policy_offender)
    {
        futures_join_set.spawn(async move {
            handle_scheduling_performance_tester_client(
                client_normal,
                client_elevated,
                client_realtime,
                client_policy_offender,
            )
            .await;
        });
    }

    while let Some(e) = futures_join_set.join_next().await {
        error!("Future joined with result: {e:?}");
    }

    Ok(())
}

async fn wait_for_and_create_rpc_client<T: RpcClient>(
    comms: &dyn sdv::mw::Communicate,
    descriptor: &sdv::mw::clientlib::ClientDescriptor<T>,
    name: &str,
) -> Option<T> {
    info!("Waiting for qos-scheduling-tester-{name} to be available...");
    let Ok(mut event_stream) =
        clientlib::create_server_registration_event_stream(comms, descriptor).await
    else {
        error!("Failed to create registration event stream for qos-scheduling-tester-{name}");
        return None;
    };

    while let Some(event) = event_stream.next().await {
        if event == Availability::Available {
            info!("qos-scheduling-tester-{name} is available.");
            break;
        }
    }

    info!("Creating client for qos-scheduling-tester-{name}");
    match clientlib::create_rpc_client(comms, descriptor, sdv::mw::ClientOptions::default()).await {
        Ok(client) => Some(client),
        Err(e) => {
            error!("Failed to create client for qos-scheduling-tester-{name}: {e:?}");
            None
        }
    }
}

fn format_count(count: i32) -> String {
    let count = count as f64;
    if count >= 1_000_000.0 {
        format!("{:.1}M", count / 1_000_000.0)
    } else if count >= 1_000.0 {
        format!("{:.1}K", count / 1_000.0)
    } else {
        format!("{}", count)
    }
}

fn compare_and_log(label1: &str, count1: i32, label2: &str, count2: i32) {
    let c1 = count1 as f64;
    let c2 = count2 as f64;
    let ratio = c2 / c1;
    let comparison = if ratio > 1.0 {
        format!("{label2} is {:.2}x faster", ratio)
    } else {
        format!("{label1} is {:.2}x faster", 1.0 / ratio)
    };
    info!(
        "{label1}: {}, {label2}: {} ({})",
        format_count(count1),
        format_count(count2),
        comparison
    );
}

async fn compare_performance_in_parallel(
    client_a: &SchedulingTesterClient,
    label_a: &str,
    client_b: &SchedulingTesterClient,
    label_b: &str,
) {
    let request = SchedulingPerformanceTestRequest::default();
    let (res_a, res_b) = tokio::join!(
        client_a.StartSchedulingPerformanceTest(&request),
        client_b.StartSchedulingPerformanceTest(&request)
    );

    match (res_a, res_b) {
        (Ok(a), Ok(b)) => compare_and_log(label_a, a.counter, label_b, b.counter),
        (res_a, res_b) => {
            if let Err(err) = res_a {
                error!("Error from {label_a}: {:?}", err);
            }
            if let Err(err) = res_b {
                error!("Error from {label_b}: {:?}", err);
            }
        }
    }
}

async fn handle_scheduling_performance_tester_client(
    client_normal: SchedulingTesterClient,
    client_elevated: SchedulingTesterClient,
    client_realtime: SchedulingTesterClient,
    client_policy_offender: SchedulingTesterClient,
) {
    info!("Sending requests on PerformanceTester/SchedulingPerformanceTester in parallel");

    // Pair 1: Normal vs Elevated
    compare_performance_in_parallel(&client_normal, "Normal", &client_elevated, "Elevated").await;

    // Pair 2: Normal vs Realtime
    info!("Comparing Normal vs Realtime in parallel...");
    compare_performance_in_parallel(&client_normal, "Normal", &client_realtime, "Realtime").await;

    // Verify PolicyOffender
    info!("Verifying PolicyOffender...");
    let request = SchedulingPerformanceTestRequest::default();
    match client_policy_offender.StartSchedulingPerformanceTest(&request).await {
        Ok(_) => info!(
            "PolicyOffender successfully failed to set elevated scheduling policy (returned success to client as expected)."
        ),
        Err(e) => error!(
            "PolicyOffender failed with error: {:?}. This might happen if it unexpectedly succeeded in setting policy.",
            e
        ),
    }
}
