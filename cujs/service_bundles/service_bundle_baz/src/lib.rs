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
//! Service Bundle Baz.

use log::{debug, error, info, trace, warn};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

// Utilities.
use sample::availability::wait_for_topic_availability;
use sample::message_formatter_ext::MessageFormatterExt;
use sample::service_bundle_configuration::{create_load, get_communication_interval_or_default};

// SDV libraries.
use sdv::mw::{ClientOptions, Communicate, SdvComms, SubscribeOptions};
use sdv::status::{SdvStatus, SdvStatusCode};
use sdv_mw_clientlib as clientlib;

// Generated code and libraries.
use com_android_sdv_sample_foo_foo_rpc_rpc::Client;
use cuj_sample_catalog_proto::foo_message::FooMessage;
use cuj_sample_catalog_proto::foo_rpc::GetFooRequest;
use sdv_mw_rs_com_android_sdv_sample_baz_service_bundle_baz::ClientDescriptors;
use sdv_mw_rs_com_android_sdv_sample_baz_service_bundle_baz::SubscriberDescriptors;

// System property name for RPC method call interval in ms.
const SYS_PROP_INTERVAL_MS: &str = "persist.com.android.sdv.sample.baz.rpc_interval_ms";
// Default RPC interval in ms.
const DEFAULT_RPC_INTERVAL_MS: u32 = 3_000;
// System property name for subscription interval in ms.
const SYS_PROP_SUB_INTERVAL_MS: &str = "persist.com.android.sdv.sample.baz.sub_interval_ms";
// Default subscriber polling interval in ms.
const DEFAULT_SUB_INTERVAL_MS: u32 = 1_000;
// System property name for RPC method load size.
const SYS_PROP_LOAD_SIZE: &str = "persist.com.android.sdv.sample.baz.load_size";
// System property name for value used to fill the load of PubSub messages.
const SYS_PROP_PAYLOAD_FILLING_VALUE: &str =
    "persist.com.android.sdv.sample.baz.payload_filling_value";

/// Service bundle Baz.
pub struct ServiceBundleBaz {
    // Entry point for comm stack APIs.
    context: ContextRef,
    // Used to shutdown a runtime after on_stop request
    cancellation_token: Option<CancellationToken>,
    // Execution thread to get results when the bundle is stopped.
    execution_thread: Option<JoinHandle<()>>,
}

// Register the new service bundle.
sdv::lifecycle::register_service_bundle!(ServiceBundleBaz);

impl ServiceBundle for ServiceBundleBaz {
    /// Creates a new instance of the ServiceBundleBaz.
    /// Called when service bundle is created by the system.
    ///
    /// Context object is provided as a parameter that gives access to the
    /// communication stack APIs.
    fn new(context: ContextRef) -> ServiceBundleBaz {
        // Memory allocations and static data loading should be done as
        // part of this method.
        //
        // Loading of the dynamic resources (sockets, files, etc)
        // is strongly discouraged due to possible Suspend-to-RAM scenario.
        //
        // The dynamic data can be loaded in the [Self::on_start()] method.
        debug!("Creating {}.", context.get_self_fqin());
        ServiceBundleBaz { context, cancellation_token: None, execution_thread: None }
    }

    /// Called when the service bundle is started by the system.
    fn on_start(&mut self) {
        // Dynamic resources(sockets, files, etc) should be allocated during this call.
        debug!("Starting {}.", self.context.get_self_fqin());

        // Spawn new execution thread to avoid blocking the `on_start` method.
        // New thread creates tokio runtime and starts MW and Comm Stack.
        let new_thread = spawn_execution_thread(self.create_cancellation_token(), self.context);
        self.execution_thread = Some(new_thread);
    }

    /// Called when the service bundle is stopped by the system in preparation
    /// for shutdown or suspend to RAM/Disc.
    fn on_stop(&mut self) {
        // Stop phase requires the service bundle to delete the dynamic resources
        // (sockets, files, etc) that were previously allocated in the [Self::on_start()] method.
        debug!("Stopping {}.", self.context.get_self_fqin());
        // Trigger cancellation token to exit Tokio runtime execution and drop it
        if let Some(cancellation_token) = self.cancellation_token.as_mut() {
            cancellation_token.cancel();
            self.cancellation_token = None;
        } else {
            warn!("Cancellation token must have been created on_start");
        }
        trace!("Joining execution thread {:#?}.", self.execution_thread);
        // TODO (b/392541025): Add waiting timeout to avoid JoinHandle::join be blocked.
        let result = self.execution_thread.take().map(JoinHandle::join);
        trace!("Joined execution thread with {result:?}.");
    }
}

/// Called when the service bundle is destroyed by the system.
impl Drop for ServiceBundleBaz {
    fn drop(&mut self) {
        // Static resources deallocation needs to be implemented in the drop method.
        debug!("Drop {}.", self.context.get_self_fqin());
    }
}

impl ServiceBundleBaz {
    fn create_cancellation_token(&mut self) -> CancellationToken {
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());
        cancellation_token
    }
}

fn spawn_execution_thread(
    cancellation_token: CancellationToken,
    context: ContextRef,
) -> std::thread::JoinHandle<()> {
    let Ok(runtime) =
        tokio::runtime::Builder::new_current_thread().enable_time().enable_io().build()
    else {
        panic!("Failed to start the tokio runtime!");
    };
    std::thread::spawn(move || {
        // Due to async nature of MW/Comms APIs we have
        // to execute a service bundle inside a runtime (Tokio).
        runtime.block_on(async move {
            debug!("Starting {} execution loop", context.get_self_fqin());
            let comms = Arc::new(SdvComms{context});
            // Call `baz_main` which contains a business logic.
            // The function is not supposed to return.
            // The execution must be halted only by `on_stop` request coming from the
            // lifecycle manager.
            let res = tokio::select! {
                res = baz_main(comms) => res,
                () = cancellation_token.cancelled() => Err(SdvStatus::new(SdvStatusCode::Cancelled)),
            };
            debug!("Stopped {} execution loop with result: {res:?}.", context.get_self_fqin());
        });
        // Dropping tokio runtime immediately stops all the execution of a business logic
        // and gracefully free all the allocated resources.
        // Discovering of service units offered by this service bundle are no longer possible.
        //
        // This does not stop a thread created with `tokio::spawn_blocking` or `std::thread::spawn`.
        // The created execution thread will be joined in `onStop` method.
        drop(runtime);
    })
}

// 'baz_main' is supposed to serve as an entry point for all the business logic of a service.
async fn baz_main(comms: Arc<dyn Communicate>) -> sdv::status::SdvResult<()> {
    let mut futures_join_set = tokio::task::JoinSet::new();

    // -- Pub/Sub --
    // Subscription for all FooMessage variant.

    for variant_ref in SubscriberDescriptors::<FooMessage>::ALL_VARIANTS {
        let comms_clone = comms.clone();
        futures_join_set.spawn(async move {
            if let Err(e) = wait_for_topic_availability(comms_clone.as_ref(), *variant_ref).await {
                error!("Error waiting for publisher: {e}");
                return;
            }
            match clientlib::create_subscriber(
                comms_clone.as_ref(),
                *variant_ref,
                &SubscribeOptions::default(),
            )
            .await
            {
                Ok(subscriber) => {
                    debug!("Successfully created subscriber.");
                    monitor_topic_at_constant_interval(subscriber).await;
                }
                Err(e) => {
                    error!("Unable to create subscriber: {e}");
                }
            }
        });
    }
    debug!("Spawned availability and data monitors for all FooMessage variants.");

    // -- RPC --
    // Find RPC service. Retries for max 5 secs if server cannot be found immediately.
    let foo_rpc_client = wait_for_rpc_server_to_be_available(comms.clone()).await?;

    // Calling `FooRPC` method communication interval defined by the system property.
    let interval =
        get_communication_interval_or_default(SYS_PROP_INTERVAL_MS, DEFAULT_RPC_INTERVAL_MS);
    let request = GetFooRequest {
        request: 999,
        load: create_load(SYS_PROP_PAYLOAD_FILLING_VALUE, SYS_PROP_LOAD_SIZE),
        ..Default::default()
    };
    debug!("Set up to call `foo` every {:?} with {}.", interval.period(), request.display());
    futures_join_set.spawn(call_rpc_at_constant_interval(interval, foo_rpc_client, request));

    let mut main_result = Ok(());
    // Wait for subscription and RPC futures.
    while let Some(result) = futures_join_set.join_next().await {
        // One of the futures has completed which indicates an abnormal behavior.
        // Initiating a resubscription could be performed at such a case.
        warn!("{result:?}");
        // Save the 1st detected error as SdvStatus.
        main_result = main_result.and(
            result.map_err(|join_error| SdvStatus::with_cause(SdvStatusCode::Unknown, join_error)),
        );
    }
    main_result
}

// This is an helper function that waits for the server to be available
async fn wait_for_rpc_server_to_be_available(
    comms: Arc<dyn Communicate>,
) -> sdv::status::SdvResult<com_android_sdv_sample_foo_foo_rpc_rpc::Client> {
    let sleep_duration = Duration::from_millis(200);
    let mut retries = 6 * 25; // 25 * 200ms = 5000ms = 5 secs
    let descriptor = ClientDescriptors::<com_android_sdv_sample_foo_foo_rpc_rpc::Client>::MAIN;

    loop {
        let client_result =
            clientlib::create_rpc_client(comms.as_ref(), descriptor, ClientOptions::default())
                .await;
        if client_result.is_ok() {
            debug!("ServiceBundleFoo RPC Server Available.");
            return client_result;
        }

        debug!("ServiceBundleFoo RPC Server Unavailable. Retrying...");
        retries -= 1;
        if retries < 0 {
            return client_result;
        }

        // Retry after sleep
        tokio::time::sleep(sleep_duration).await;
    }
}

async fn monitor_topic_at_constant_interval(
    subscriber: sdv::mw::Subscriber<cuj_sample_catalog_proto::foo_message::FooMessage>,
) {
    let mut interval =
        get_communication_interval_or_default(SYS_PROP_SUB_INTERVAL_MS, DEFAULT_SUB_INTERVAL_MS);
    loop {
        interval.tick().await;
        match subscriber.read_next_messages(1) {
            Ok(messages) => info!("Received: {}", messages.as_slice().display()),
            Err(e) => error!("Baz subscriber encounter and error: {e:?}"),
        }
    }
}

// Calls `FooRPC::foo` on `rpc_client` with `request` with the provided `interval`.
async fn call_rpc_at_constant_interval(
    mut interval: tokio::time::Interval,
    rpc_client: Client,
    request: GetFooRequest,
) {
    loop {
        interval.tick().await;
        match rpc_client.foo(&request).await {
            Ok(response) => {
                info!("Request: {}, Response: {}", request.display(), response.display())
            }
            Err(e) => error!("FooRPC error for {}: {e}", request.display()),
        };
    }
}
