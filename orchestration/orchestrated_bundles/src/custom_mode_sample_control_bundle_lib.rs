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
//! Sample implementation of a service bundle, which controls the orchestration via sending
//! custom mode state updates to the RPC server exposed by the Orchestrator Agent.

use anyhow::anyhow;
use com_android_sdv_orchestrator_custom_state_service_rpc::Client;
use futures_util::stream::StreamExt;
use log::info;
use protobuf::{MessageField, well_known_types::timestamp::Timestamp};
use sdv::mw::Communicate;
use sdv::{
    mw::{ClientOptions, RpcClient, SdvComms, UnitName, UnitQuery},
    status::SdvStatus,
};
use sdv_mw_rs_com_android_sdv_sample_orchestrator_custom_mode_control_bundle::CustomModeControlBundle as MwCustomModeControlBundle;
use sdv_orch_api_stable::local_custom_modes::SetCustomStateRequest;
use std::result::Result::Ok;
use std::{
    future::Future,
    sync::Arc,
    thread::{self, JoinHandle},
};
use tokio_util::sync::CancellationToken;

// Register the new service bundle.
sdv::lifecycle::register_service_bundle!(CustomModeControlBundle);

/// bundle struct
pub struct CustomModeControlBundle {
    context: ContextRef,
    cancellation_token: Option<CancellationToken>,
    executor_thread_handle: Option<JoinHandle<Result<(), anyhow::Error>>>,
}

/// Custom mode and custom state that starts bundle1. See orchestrator configuration files.
const CUSTOM_MODE_NAME: &str = "TIRE_PRESSURE";
const STATE_NAME: &str = "front-left";

impl ServiceBundle for CustomModeControlBundle {
    /// Creates a new instance of the CustomModeControlBundle.
    /// Called when service bundle is created by the system.
    ///
    /// Context object is provided as a parameter that gives access to the
    /// communication stack APIs.
    fn new(context: ContextRef) -> CustomModeControlBundle {
        // Memory allocations and static data loading should be done as
        // part of this method.
        //
        // Loading of the dynamic resources (sockets, files, etc)
        // is strongly discouraged due to possible Suspend-to-RAM scenario.

        // The dynamic data can be loaded in the [Self::on_start()] method.
        CustomModeControlBundle { context, cancellation_token: None, executor_thread_handle: None }
    }

    /// Called when the service bundle is started by the system.
    fn on_start(&mut self) {
        info!(
            "control bundle, on_start. Started by default by orchestrator, see orchestrator configuration file."
        );
        //offload word to a separate thread
        let cancellation_token = CancellationToken::new();
        let context_ref = self.context;
        self.cancellation_token = Some(cancellation_token.clone());
        self.executor_thread_handle = Some(thread::spawn(move || {
            run_blocking_with_cancellation(send_custom_mode_state(context_ref), cancellation_token)
        }));
    }

    /// Called when the service bundle is stopped by the system in preparation
    /// for shutdown or suspend to RAM/Disc.
    fn on_stop(&mut self) {
        info!("control bundle, on_stop");
        self.cancellation_token.take().expect("token should be created by on_start").cancel();
        let res = self
            .executor_thread_handle
            .take()
            .expect("Thread should be spawned by on_start")
            .join();
        let flatten_res = match res {
            Ok(inner_res) => inner_res,
            Err(_) => Err(anyhow!("Error joining thread")),
        };
        info!("on_stop cleanup finished, result: {flatten_res:?}");
    }
}

/// Called when the service bundle is destroyed by the system.
impl Drop for CustomModeControlBundle {
    fn drop(&mut self) {
        // Static resources deallocation needs to be implemented in the drop method.
    }
}

async fn send_custom_mode_state(context: ContextRef) -> Result<(), anyhow::Error> {
    let comms = SdvComms { context };
    let service_name = UnitName::builder()
        .vm_name(context.get_self_fqin().get_sdv_vm_name())
        .package_name("com.android.sdv.orchestrator")
        .bundle_name("OrchestratorServiceBundle")
        .service_unit_name(
            com_android_sdv_orchestrator_custom_state_service_rpc::Client::DEFAULT_UNIT_NAME,
        )
        .build()?;

    wait_for_rpc_server(&comms, service_name.clone()).await?;
    let mw_bundle: MwCustomModeControlBundle =
        MwCustomModeControlBundle::new(Arc::new(comms)).await?;
    let client: Client =
        mw_bundle.create_rpc_client(service_name, ClientOptions::default()).await?;

    let request = SetCustomStateRequest {
        mode: String::from(CUSTOM_MODE_NAME),
        value: String::from(STATE_NAME),
        timestamp: MessageField::some(Timestamp::now()),
        ..Default::default()
    };
    info!(
        "Sending custom mode state change request to orchestrator. mode={CUSTOM_MODE_NAME}, state={STATE_NAME}"
    );
    client.SetCustomState(&request).await.map(|_| ()).map_err(|err| err.into())
}

async fn wait_for_rpc_server(
    comms: &SdvComms,
    service_name: UnitName,
) -> Result<(), anyhow::Error> {
    let mut registration_event_stream =
        comms.create_registration_event_stream(&UnitQuery::Name(service_name)).await?;
    loop {
        match registration_event_stream.next().await {
            Some(sdv::mw::Availability::Available) => return Ok(()), // Subscription topic registered.
            Some(sdv::mw::Availability::Unavailable) => {}
            None => return Err(anyhow!("RPC availability stream unexpectedly closed")), // Stream termination
        }
    }
}

fn run_blocking_with_cancellation<T: Future<Output = Result<(), anyhow::Error>>>(
    future: T,
    cancellation_token: CancellationToken,
) -> Result<(), anyhow::Error> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    rt.block_on(async move {
        let res = tokio::select! {
            _ = cancellation_token.cancelled() =>{ Err(SdvStatus::new(sdv::status::SdvStatusCode::Cancelled).into())},
            res = future => {res}
        };
        res
    })
}
