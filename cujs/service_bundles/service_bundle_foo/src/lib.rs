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
//! Service Bundle Foo.

use async_stream::try_stream;
use futures::stream::{Stream, StreamExt};
use log::{debug, error, info, trace, warn};
use std::pin::Pin;
use std::sync::Arc;
use std::thread::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::instrument;

// Utilities.
use sample::availability::wait_for_topic_availability;
use sample::message_formatter_ext::MessageFormatterExt;
use sample::service_bundle_configuration::{
    create_load, get_communication_interval_or_default, get_property, get_property_or_none,
    get_publications_amount_per_interval, get_publications_amount_per_lifetime,
};

// SDV libraries.
use sdv::comms::id::ServiceFqin;
use sdv::mw::{Communicate, SdvComms, SubscribeOptions};
use sdv::status::{SdvStatus, SdvStatusCode};
use sdv_mw_clientlib as clientlib;

// Generated code and libraries.
use cuj_sample_catalog_proto::foo_message::FooMessage;
use cuj_sample_catalog_proto::foo_rpc::GetFooRequest;
use cuj_sample_catalog_proto::foo_rpc::GetFooResponse;
use cuj_sample_catalog_proto::qux_message::QuxMessage;
use sdv_mw_rs_com_android_sdv_sample_foo_service_bundle_foo::PublisherDescriptors;
use sdv_mw_rs_com_android_sdv_sample_foo_service_bundle_foo::ServiceBundleFoo as MwServiceBundleFoo;
use sdv_mw_rs_com_android_sdv_sample_foo_service_bundle_foo::SubscriberDescriptors;

// System property name for publication interval in ms.
const SYS_PROP_INTERVAL: &str = "persist.com.android.sdv.sample.foo.pub_interval_ms";
// Default publishing interval in ms.
const DEFAULT_PUB_INTERVAL_MS: u32 = 3_000;
// System property name for publication amount per interval.
const SYS_PROP_PUB_AMOUNT_PER_INTERVAL: &str = "persist.com.android.sdv.sample.foo.pub_amount";
// System property name for value of PubSub messages.
const SYS_PROP_MESSAGE_VALUE: &str = "persist.com.android.sdv.sample.foo.pub_message_value";
// System property name for maximum publishing amount per bundle execution.
const SYS_PROP_PUB_AMOUNT_PER_EXECUTION: &str =
    "persist.com.android.sdv.sample.foo.pub_maximum_amount";
// System property name for publication message load size.
const SYS_PROP_LOAD_SIZE: &str = "persist.com.android.sdv.sample.foo.load_size";
// System property name for value used to fill the load of PubSub messages.
const SYS_PROP_PAYLOAD_FILLING_VALUE: &str =
    "persist.com.android.sdv.sample.foo.payload_filling_value";
// System property name for value returned by RPC calls.
const SYS_PROP_RPC_RESPONSE: &str = "persist.com.android.sdv.sample.foo.rpc_response";

/// Service bundle Foo.
pub struct ServiceBundleFoo {
    // Entry point for comm stack APIs.
    context: ContextRef,
    // Used to shutdown a runtime after on_stop request
    cancellation_token: Option<CancellationToken>,
    // Execution thread to get results when the bundle is stopped.
    execution_thread: Option<JoinHandle<()>>,
}

// Register the new service bundle.
sdv::lifecycle::register_service_bundle!(ServiceBundleFoo);

impl ServiceBundle for ServiceBundleFoo {
    /// Creates a new instance of the ServiceBundleFoo.
    /// Called when service bundle is created by the system.
    ///
    /// Context object is provided as a parameter that gives access to the
    /// communication stack APIs.
    #[instrument(skip(context), fields(fqin = %context.get_self_fqin()))]
    fn new(context: ContextRef) -> ServiceBundleFoo {
        // Init tracing.
        if let Err(err) = sdv_tracing::try_init_tracing() {
            warn!("Failed to init service bundles tracing: {err}");
        }
        // Memory allocations and static data loading should be done as
        // part of this method.
        //
        // Loading of the dynamic resources (sockets, files, etc)
        // is strongly discouraged due to possible Suspend-to-RAM scenario.
        //
        // The dynamic data can be loaded in the [Self::on_start()] method.
        debug!("Creating {}.", context.get_self_fqin());
        ServiceBundleFoo { context, cancellation_token: None, execution_thread: None }
    }

    /// Called when the service bundle is started by the system.
    #[instrument(skip(self), fields(fqin = %self.context.get_self_fqin()))]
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
    #[instrument(skip(self), fields(fqin = %self.context.get_self_fqin()))]
    fn on_stop(&mut self) {
        // Stop phase requires the service bundle to delete the dynamic resources
        // (sockets, files, etc) that were previously allocated in the [Self::on_start()] method.
        debug!("Stopping {}.", self.context.get_self_fqin());
        // Trigger cancellation token to exit Tokio runtime execution and drop it.
        if let Some(cancellation_token) = self.cancellation_token.as_mut() {
            cancellation_token.cancel();
            self.cancellation_token = None;
        } else {
            warn!("Cancellation token must have been created on_start.");
        }
        trace!("Joining execution thread {:#?}.", self.execution_thread);
        // TODO (b/392541025): Add waiting timeout to avoid JoinHandle::join be blocked.
        let result = self.execution_thread.take().map(JoinHandle::join);
        trace!("Joined execution thread with {result:?}.");
    }
}

/// Called when the service bundle is destroyed by the system.
impl Drop for ServiceBundleFoo {
    #[instrument(skip(self), fields(fqin = %self.context.get_self_fqin()))]
    fn drop(&mut self) {
        // Static resources deallocation needs to be implemented in the drop method.
        debug!("Drop {}.", self.context.get_self_fqin());
    }
}

impl ServiceBundleFoo {
    fn create_cancellation_token(&mut self) -> CancellationToken {
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());
        cancellation_token
    }
}

#[instrument(skip_all)]
fn spawn_execution_thread(
    cancellation_token: CancellationToken,
    context: ContextRef,
) -> JoinHandle<()> {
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
            // Create a middleware generated service bundle object.
            let _mw_service_bundle_foo =
                match MwServiceBundleFoo::builder()
                    .set_comms(comms.clone())
                    .set_server_main(Arc::new(FooRPCImpl::new()))
                    .build().await {
                    Ok(service) => service,
                    Err(e) => panic!("Unable to create Middleware ServiceBundleFoo: {e}"),
                };
            // Call `foo_main` which contains a business logic.
            // The function is not supposed to return.
            // The execution must be halted only by `on_stop` request coming from the
            // lifecycle manager.
            let res = tokio::select! {
                res = foo_main(comms) => res,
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

// 'foo_main' is supposed to serve as an entry point for all the business logic of a service.
#[instrument(skip_all)]
async fn foo_main(comms: Arc<dyn Communicate>) -> sdv::status::SdvResult<()> {
    let mut futures_join_set = tokio::task::JoinSet::new();
    // -- Publication of FooMessages --
    let publisher =
        clientlib::create_publisher(comms.as_ref(), PublisherDescriptors::<FooMessage>::CORE)
            .await?;
    futures_join_set.spawn(publish_foo(vec![publisher]));

    // -- Subscription to QuxMessages --
    let descriptor = SubscriberDescriptors::<QuxMessage>::UNIQUE;
    wait_for_topic_availability(comms.as_ref(), descriptor).await?;
    match clientlib::create_observer(comms.as_ref(), descriptor, &SubscribeOptions::default()).await
    {
        Ok(sub) => {
            // Monitor any subscription event.
            futures_join_set.spawn(monitor_topic(sub));
        }
        Err(e) => {
            error!("Unable to create observer for QuxMessage: {e}");
        }
    };
    debug!("QuxMessages publications observer started");

    let mut main_result = Ok(());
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

// Start publishing foo messages.
#[instrument(skip_all)]
async fn publish_foo(publishers: Vec<sdv::mw::Publisher<FooMessage>>) {
    let mut interval =
        get_communication_interval_or_default(SYS_PROP_INTERVAL, DEFAULT_PUB_INTERVAL_MS);
    let amount_per_interval =
        get_publications_amount_per_interval(SYS_PROP_PUB_AMOUNT_PER_INTERVAL);
    let maximum_lifetime_amount =
        get_publications_amount_per_lifetime(SYS_PROP_PUB_AMOUNT_PER_EXECUTION);
    let load = create_load(SYS_PROP_PAYLOAD_FILLING_VALUE, SYS_PROP_LOAD_SIZE);
    let message = FooMessage {
        value: get_property::<u32>(SYS_PROP_MESSAGE_VALUE, 42),
        load,
        ..Default::default()
    };
    if maximum_lifetime_amount != 0 {
        debug!(
            "Set up to send {maximum_lifetime_amount} message: every {:?} x{amount_per_interval} {:?}.",
            interval.period(),
            message.display()
        );
    } else {
        debug!(
            "Set up to send every {:?} x{amount_per_interval} {}.",
            interval.period(),
            message.display()
        );
    }
    let mut foo_messages_sent = 0;
    loop {
        interval.tick().await;
        for _ in 0..amount_per_interval {
            if maximum_lifetime_amount == 0 || foo_messages_sent < maximum_lifetime_amount {
                for publisher in &publishers {
                    match publisher.publish(&message) {
                        Ok(_) => info!("Sent {:?}", message.display()),
                        Err(e) => warn!("Error to sent the FooMessage: {e:?}"),
                    };
                }
                // Increment and log only when limit was set by user.
                if maximum_lifetime_amount != 0 {
                    foo_messages_sent = foo_messages_sent.saturating_add(1);
                    debug!("Sent {foo_messages_sent} from {maximum_lifetime_amount} messages");
                }
            }
        }
    }
}

/// `FooRPC` implementation.
struct FooRPCImpl {
    default_response: Option<u32>,
}

impl FooRPCImpl {
    fn new() -> Self {
        Self { default_response: get_property_or_none::<u32>(SYS_PROP_RPC_RESPONSE) }
    }
}

#[async_trait::async_trait]
impl com_android_sdv_sample_foo_foo_rpc_rpc::Interface for FooRPCImpl {
    async fn foo(
        &self,
        _caller_id: ServiceFqin,
        request: &GetFooRequest,
    ) -> sdv::status::SdvResult<GetFooResponse> {
        let response = self.default_response.unwrap_or(request.request);
        Ok(GetFooResponse { response, load: request.load.clone(), ..Default::default() })
    }

    async fn fooClientStream(
        &self,
        _caller_id: ServiceFqin,
        mut request: Pin<Box<dyn Stream<Item = GetFooRequest> + Send>>,
    ) -> sdv::status::SdvResult<GetFooResponse> {
        let mut last_request = 0;
        let mut last_load = None;
        while let Some(req) = request.next().await {
            info!("Request: fooClientStream request: {}", req.request);
            last_request = req.request;
            last_load = req.load;
        }
        let response = self.default_response.unwrap_or(last_request);
        Ok(GetFooResponse { response, load: last_load, ..Default::default() })
    }

    async fn fooServerStream(
        &self,
        _caller_id: ServiceFqin,
        request: &GetFooRequest,
    ) -> sdv::status::SdvResult<
        Pin<Box<dyn Stream<Item = sdv::status::SdvResult<GetFooResponse>> + Send>>,
    > {
        info!("Request: fooServerStream request: {}", request.request);
        let load = request.load.clone();
        let output = try_stream! {
            for i in 1.. {
                info!("Response: fooServerStream response #{}", i);
                yield GetFooResponse { response: i, load: load.clone(), ..Default::default() };
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        };
        Ok(Box::pin(output))
    }
}

// Monitor QuxMessages and log received values.
async fn monitor_topic(
    mut subscription: std::pin::Pin<
        Box<dyn futures::stream::Stream<Item = sdv::status::SdvResult<Vec<QuxMessage>>> + Send>,
    >,
) {
    let mut messages_received: usize = 0;
    let mut errors_detected: usize = 0;
    // Reading incoming messages and logging them.
    while let Some(messages) = subscription.next().await {
        match messages {
            Ok(messages) => {
                messages_received = messages_received.saturating_add(messages.len());
                info!(
                    "Received in total {messages_received} messages, {errors_detected} errors detected. The latest received {}",
                    messages.as_slice().display()
                );
            }
            Err(e) => {
                errors_detected = errors_detected.saturating_add(1);
                warn!("Detected {errors_detected} errors, received in total {messages_received} messages: {e}");
            }
        }
    }
}
