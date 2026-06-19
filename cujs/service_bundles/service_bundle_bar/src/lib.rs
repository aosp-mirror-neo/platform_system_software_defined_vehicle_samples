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
//! Service Bundle Bar.

use async_stream::stream;
use futures::stream::{Stream, StreamExt};
use log::{debug, error, info, trace, warn};
use std::pin::Pin;
use std::sync::Arc;
use std::thread::JoinHandle;
use tokio_util::sync::CancellationToken;

// Utilities.
use sample::availability::wait_for_topic_availability;
use sample::message_formatter_ext::MessageFormatterExt;
use sample::service_bundle_configuration::{create_load, get_communication_interval_or_default};

// SDV libraries.
use sdv::mw::{ClientOptions, Communicate, SdvComms, SubscribeOptions};
use sdv::status::{SdvResult, SdvStatus, SdvStatusCode};
use sdv_mw_clientlib as clientlib;

// Generated code and libraries.
use com_android_sdv_sample_foo_foo_rpc_rpc::Client as FooRpcClient;
use cuj_sample_catalog_proto::foo_message::FooMessage;
use cuj_sample_catalog_proto::foo_rpc::GetFooRequest;
use sdv_mw_rs_com_android_sdv_sample_bar_service_bundle_bar::ClientDescriptors;
use sdv_mw_rs_com_android_sdv_sample_bar_service_bundle_bar::SubscriberDescriptors;

// System property name for RPC method call interval in ms.
const SYS_PROP_INTERVAL_MS: &str = "persist.com.android.sdv.sample.bar.rpc_interval_ms";
// Default RPC Interval in ms.
const DEFAULT_RPC_INTERVAL_MS: u32 = 3_000;
// System property name for RPC method load size.
const SYS_PROP_LOAD_SIZE: &str = "persist.com.android.sdv.sample.bar.load_size";
// System property name for value used to fill the load of PubSub messages.
const SYS_PROP_PAYLOAD_FILLING_VALUE: &str =
    "persist.com.android.sdv.sample.bar.payload_filling_value";

/// Service bundle Bar.
pub struct ServiceBundleBar {
    // Entry point for comm stack APIs.
    context: ContextRef,
    // Used to shutdown a runtime after on_stop request
    cancellation_token: Option<CancellationToken>,
    // Execution thread to get results when the bundle is stopped.
    execution_thread: Option<JoinHandle<()>>,
}

// Register the new service bundle.
sdv::lifecycle::register_service_bundle!(ServiceBundleBar);

impl ServiceBundle for ServiceBundleBar {
    /// Creates a new instance of the ServiceBundleBar.
    /// Called when service bundle is created by the system.
    ///
    /// Context object is provided as a parameter that gives access to the
    /// communication stack APIs.
    fn new(context: ContextRef) -> ServiceBundleBar {
        // Memory allocations and static data loading should be done as
        // part of this method.
        //
        // Loading of the dynamic resources (sockets, files, etc)
        // is strongly discouraged due to possible Suspend-to-RAM scenario.
        //
        // The dynamic data can be loaded in the [Self::on_start()] method.
        debug!("Creating {}.", context.get_self_fqin());
        ServiceBundleBar { context, cancellation_token: None, execution_thread: None }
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
impl Drop for ServiceBundleBar {
    fn drop(&mut self) {
        // Static resources deallocation needs to be implemented in the drop method.
        debug!("Drop {}.", self.context.get_self_fqin());
    }
}

impl ServiceBundleBar {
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
            // Call `bar_main` which contains a business logic.
            // The function is not supposed to return.
            // The execution must be halted only by `on_stop` request coming from the
            // lifecycle manager.
            let res = tokio::select! {
                res = bar_main(comms) => res,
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

// 'bar_main' is supposed to serve as an entry point for all the business logic of a service.
async fn bar_main(comms: Arc<dyn Communicate>) -> SdvResult<()> {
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
            match clientlib::create_observer(
                comms_clone.as_ref(),
                *variant_ref,
                &SubscribeOptions::default(),
            )
            .await
            {
                Ok(observer) => {
                    debug!("Successfully created observer.");
                    monitor_topic(observer).await;
                }
                Err(e) => {
                    error!("Unable to create observer: {e}");
                }
            }
        });
    }
    debug!("Spawned availability and data monitors for all FooMessage variants.");

    // -- RPC --
    // Find RPC service.
    futures_join_set.spawn(monitor_server_availability_and_rpc(comms.clone()));

    let mut main_result = Ok(());
    // Monitor all spawned future for errors.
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

async fn monitor_server_availability_and_rpc(comms: Arc<dyn Communicate>) {
    let descriptor = ClientDescriptors::<FooRpcClient>::MAIN;

    let mut registration_event_stream =
        clientlib::create_server_registration_event_stream(comms.as_ref(), descriptor)
            .await
            .expect("unable to generate a registration event");

    info!("Monitoring availability for {descriptor:#?}");
    let mut monitor_handle: Option<tokio::task::JoinHandle<()>> = None;

    loop {
        match registration_event_stream.next().await {
            Some(sdv::mw::Availability::Available) => {
                info!("{descriptor:#?} became Available.");
                if let Some(handle) = monitor_handle.take() {
                    debug!("Aborting previous monitor_handle task for {descriptor:#?}.");
                    handle.abort();
                }

                let options = ClientOptions::default();
                let foo_rpc_client_result =
                    clientlib::create_rpc_client(comms.as_ref(), descriptor, options).await;

                match foo_rpc_client_result {
                    Ok(foo_rpc_client) => {
                        monitor_handle = Some(tokio::spawn(monitor_rpc(foo_rpc_client)));
                        debug!("RPC calling started");
                    }
                    Err(e) => {
                        error!(
                            "Failed to create rpc client for {descriptor:#?} after availability: {e}. Will retry on next 'Available' event."
                        );
                        // monitor_handle remains None
                    }
                }
            }
            Some(sdv::mw::Availability::Unavailable) => {
                info!("{descriptor:#?} became Unavailable.");
                if let Some(handle) = monitor_handle.take() {
                    debug!(
                        "Aborting monitor_handle task for {descriptor:#?} due to unavailability."
                    );
                    handle.abort();
                }
            }
            None => {
                warn!(
                    "Registration event stream for {descriptor:#?} terminated. Stopping monitoring for this variant."
                );
                if let Some(handle) = monitor_handle.take() {
                    handle.abort();
                }
                break;
            }
        }
    }
}

async fn monitor_rpc(foo_rpc_client: FooRpcClient) {
    let client = Arc::new(foo_rpc_client);
    let interval_ms =
        get_communication_interval_or_default(SYS_PROP_INTERVAL_MS, DEFAULT_RPC_INTERVAL_MS)
            .period()
            .as_millis() as u64;

    let mut join_set = tokio::task::JoinSet::new();

    // 1. Concurrent Unary RPC Task
    let c1 = client.clone();
    join_set.spawn(async move {
        let request = GetFooRequest {
            request: 2024,
            load: create_load(SYS_PROP_PAYLOAD_FILLING_VALUE, SYS_PROP_LOAD_SIZE),
            ..Default::default()
        };
        let mut interval = tokio::time::interval(std::time::Duration::from_millis(interval_ms));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            match c1.foo(&request).await {
                Ok(resp) => info!("Request: {}, Response: {}", request.display(), resp.display()),
                Err(e) => error!("Request failed: {:?}", e),
            }
        }
    });

    // 2. Concurrent Server-Streaming Task (Infinite)
    let c2 = client.clone();
    join_set.spawn(async move {
        let ss_request = GetFooRequest {
            request: 42,
            load: create_load(SYS_PROP_PAYLOAD_FILLING_VALUE, SYS_PROP_LOAD_SIZE),
            ..Default::default()
        };
        loop {
            match c2.fooServerStream(&ss_request).await {
                Ok(mut stream) => {
                    while let Some(result) = stream.next().await {
                        match result {
                            Ok(r) => info!("fooServerStream Response: {}", r.response),
                            Err(e) => {
                                error!("fooServerStream element error: {:?}", e);
                                break;
                            }
                        }
                    }
                }
                Err(e) => error!("fooServerStream failed: {:?}", e),
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    });

    // 3. Concurrent Client-Streaming Task (Infinite, non-overlapping finite streams)
    let c3 = client.clone();
    join_set.spawn(async move {
        let load = create_load(SYS_PROP_PAYLOAD_FILLING_VALUE, SYS_PROP_LOAD_SIZE);
        let stream_size = 5;
        let mut counter = 1;
        loop {
            let load_clone = load.clone();
            let start = counter;
            let end = counter + stream_size - 1;
            // Shift by `stream_size` to make streams non-overlapping so that request
            // sequence numbers are strictly increasing across streams.
            counter += stream_size;

            let cs_output = stream! {
                for i in start..=end {
                    yield GetFooRequest {
                        request: i,
                        load: load_clone.clone(),
                        ..Default::default()
                    };
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            };
            match c3.fooClientStream(Box::pin(cs_output)).await {
                Ok(resp) => info!("fooClientStream Response: {}", resp.response),
                Err(e) => error!("fooClientStream failed: {:?}", e),
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    });

    // Keep monitor_rpc running so the JoinSet is not dropped.
    while let Some(res) = join_set.join_next().await {
        info!("Task completed: {res:?}");
    }
}

async fn monitor_topic(
    mut subscription: Pin<Box<dyn Stream<Item = SdvResult<Vec<FooMessage>>> + Send>>,
) {
    // Reading incoming messages and logging them.
    while let Some(messages) = subscription.next().await {
        match messages {
            Ok(messages) => info!("Received: {}", messages.as_slice().display()),
            Err(e) => warn!("Detected error in FooMessage subscription: {e}"),
        }
    }
}
