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

//! Shared library implementing 'Source' service bundle logic.

use log::{debug, error, info, warn};
use protobuf::MessageField;
use rand::prelude::*;
use sample::service_bundle_configuration::get_property;
use sdv::comms::id::ServiceFqin;
use sdv::mw::{Communicate, SdvComms, clientlib};
use sdv_mw_rs_com_android_sdv_sample_stresstest_source::PublisherDescriptors;
use sdv_mw_rs_com_android_sdv_sample_stresstest_source::Source;
use sdv_proto_test_messages::nested_test_message::NestedTestMessage;
use sdv_proto_test_messages::repeated_nested_test_message::RepeatedNestedTestMessage;
use sdv_proto_test_messages::test_message::TestMessage;
use sdv_proto_test_messages::test_message::test_message::{InnerTestMessage, TestOneof};
use sdv_proto_test_messages::test_message::{Enum0123, Enum4567};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use stresstest_catalog_proto::stress::LargeMessage;
use stresstest_catalog_proto::stress::SmallMessage;
use stresstest_catalog_proto::stress::Timestamp;
use tokio::time::Interval;
use tokio::time::{interval, sleep};
use tokio_util::sync::CancellationToken;

sdv::lifecycle::register_service_bundle!(SourceServiceBundle);

/// Enable publisher of small message
const SYS_PROP_PUB_SMALL: &str = "persist.com.android.sdv.sample.stresstest.source.pub_small";
/// Enable publisher of large message
const SYS_PROP_PUB_LARGE: &str = "persist.com.android.sdv.sample.stresstest.source.pub_large";
/// Enable RPC server of small message
const SYS_PROP_RPC_SMALL: &str = "persist.com.android.sdv.sample.stresstest.source.rpc_small";
/// Enable RPC server of large message
const SYS_PROP_RPC_LARGE: &str = "persist.com.android.sdv.sample.stresstest.source.rpc_large";
/// Target publishing frequency in Hz (messages per second). If 0 or less, the publisher loop won't run.
const SYS_PROP_PUB_FREQUENCY_HZ: &str =
    "persist.com.android.sdv.sample.stresstest.source.pub_frequency_hz";

struct SourceServiceBundle {
    // Used to shutdown a runtime after on_stop request
    cancellation_token: Option<CancellationToken>,
    // Entry point for comm stack APIs
    context: sdv::comms::ContextRef,
}

impl ServiceBundle for SourceServiceBundle {
    // Called once with the process creation
    fn new(context: sdv::comms::ContextRef) -> SourceServiceBundle {
        if let Err(err) = sdv::tracing::try_init_tracing() {
            warn!("Failed to init service bundles tracing: {err}");
        }
        SourceServiceBundle { cancellation_token: None, context }
    }

    // Called on request to start a service bundle
    fn on_start(&mut self) {
        debug!("on_start called for service bundle...");
        let context = self.context;
        // Create a cancellation token and pass it down the thread to a runtime
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());
        let Ok(runtime) =
            tokio::runtime::Builder::new_current_thread().enable_time().enable_io().build()
        else {
            panic!("Failed to start the runtime!");
        };
        // Since we must not block the current thread - we spawn our own and detach it
        debug!("spawning thread for service bundle...");
        let _ = std::thread::spawn(move || {
            // Due to async nature of MW/Comms APIs we have to execute a service bundle inside
            // a runtime (Tokio)
            runtime.block_on(async move {
                let comms = Arc::new(SdvComms{context});
                // Call `sdv_main` which contains a business logic. The function is not supposed to
                // return. The execution must be halted only by on_stop request coming from the
                // lifecycle manager.
                // At this point the service bundle units can be already discovered through SD.
                debug!("Calling sdv_main...");
                let res = tokio::select! {
                    res = sdv_main(comms) => res,
                    () = cancellation_token.cancelled() => Err(sdv::status::SdvStatus::new(sdv::status::SdvStatusCode::Cancelled)),
                };
                error!("Service bundle loop stopped: {res:?}.");
            });
            // Manually drop the runtime for transparency reason. It will immediately stop all the
            // execution of a business logic and gracefully free all the allocated resources.
            // Discovering of service units offered by this service bundle are no longer possible.
            // NOTE: It will NOT stop any thread created by users themselves. For example by
            // calling `tokio::spawn_blocking` or `std::thread::spawn`. Developers should handle
            // such cases on their own.
            drop(runtime);
        });
    }

    // Called on request to stop a service bundle
    fn on_stop(&mut self) {
        // Trigger cancellation token to exit Tokio runtime execution and drop it
        self.cancellation_token.as_mut().expect("Must have been created on_start").cancel();
        self.cancellation_token = None;
    }
}

// 'sdv_main' is supposed to serve as an entry point for all the business logic of a service.
// The code above might be replace by a single macro which should be used to annotated this
// function.
async fn sdv_main(comms: Arc<dyn Communicate>) -> sdv::status::SdvResult<()> {
    let enable_pub_small = get_property::<bool>(SYS_PROP_PUB_SMALL, false);
    let enable_pub_large = get_property::<bool>(SYS_PROP_PUB_LARGE, false);
    let enable_rpc_small = get_property::<bool>(SYS_PROP_RPC_SMALL, false);
    let enable_rpc_large = get_property::<bool>(SYS_PROP_RPC_LARGE, false);

    debug!("Creating service bundle...");
    let _service_bundle = Source::builder()
        .set_comms(comms.clone())
        .set_server_small_message_rpc(Arc::new(SmallMessageRPCImpl::new()))
        .set_server_large_message_rpc(Arc::new(LargeMessageRPCImpl::new()))
        .build()
        .await
        .map_err(|e| {
            error!("Failed to build service bundle: {e}");
            sdv::status::SdvStatus::with_message(
                sdv::status::SdvStatusCode::Internal,
                e.to_string(),
            )
        })?;

    let mut futures_join_set = tokio::task::JoinSet::new();

    if enable_pub_small {
        let descriptor = PublisherDescriptors::<SmallMessage>::SMALL_MESSAGE;
        if let Ok(publisher) = clientlib::create_publisher(comms.as_ref(), descriptor).await {
            futures_join_set.spawn(publish_small_message(publisher, 0));
        } else {
            error!("Failed to create publisher SmallMessage");
        }
    }

    if enable_pub_large {
        let descriptor = PublisherDescriptors::<LargeMessage>::LARGE_MESSAGE;
        if let Ok(publisher) = clientlib::create_publisher(comms.as_ref(), descriptor).await {
            futures_join_set.spawn(publish_large_message(publisher));
        } else {
            error!("Failed to create publisher LargeMessage");
        }
    }

    if enable_rpc_small || enable_rpc_large {
        futures_join_set.spawn(keep_rpc_server_alive());
    }

    while let Some(e) = futures_join_set.join_next().await {
        // One of the futures has completed which indicates an abnormal behavior.
        error!("Future joined with result: {e:?}");
    }
    Ok(())
}

// ----------------------------------------------------------------
// ---------------------------- PUBSUB ----------------------------
// ----------------------------------------------------------------

/// Retrieves the target frequency from a system property and initializes a Tokio interval timer.
///
/// # Parameters
///
/// * `prop_name` - The name of the system property containing the frequency in Hz.
/// * `message_type_label` - A descriptive label for the message type (e.g., "small PubSub", "large RPC") used in logging.
///
/// # Returns
///
/// * `Some(Interval)` if the frequency property is positive. The interval is set based on the frequency.
/// * `None` if the frequency property is zero (meaning max speed) or negative (invalid).
///
/// Logs informational messages about the configured frequency or errors if the frequency is invalid.
fn setup_frequency_interval(prop_name: &str, message_type_label: &str) -> Option<Interval> {
    // Get target frequency from system property
    let frequency_hz = get_property::<f64>(prop_name, 0.0);

    if frequency_hz < 0.0 {
        error!(
            "PubSub {message_type_label} message frequency ({frequency_hz} Hz) from property '{prop_name}' is negative and invalid. Loop will not be frequency-limited."
        );
        None // Treat invalid frequency like max speed (no timer)
    } else if frequency_hz > 0.0 {
        // Initialize interval timer only if frequency is positive
        let interval_duration = Duration::from_secs_f64(1.0 / frequency_hz);
        info!(
            "Starting {message_type_label} PubSub messages with frequency: {frequency_hz} Hz (interval: {interval_duration:?}) from property '{prop_name}'"
        );
        Some(interval(interval_duration))
    } else {
        // frequency_hz == 0.0
        info!(
            "Starting {message_type_label} PubSub messages with frequency: 0 Hz (running as fast as possible) from property '{prop_name}'"
        );
        None // No timer needed for max speed
    }
}

/// Repeatedly publish small messages at a specified frequency (stress test)
async fn publish_small_message(publisher: sdv::mw::Publisher<SmallMessage>, variant: i32) {
    let mut id: u32 = 1;
    let mut message_count: u32 = 0;
    let mut start_time = Instant::now();

    let mut interval_timer = setup_frequency_interval(SYS_PROP_PUB_FREQUENCY_HZ, "small");

    loop {
        // Conditionally wait for the next tick ONLY if an interval timer exists
        if let Some(ref mut timer) = interval_timer {
            // Wait for the next tick before making the call
            timer.tick().await;
        }

        debug!("Publishing small message {id:?}...");

        // Construct message
        let mut message = SmallMessage { id, ..Default::default() };
        id += 1;
        let now = SystemTime::now();
        match now.duration_since(UNIX_EPOCH) {
            Ok(duration) => {
                let timestamp = Timestamp {
                    seconds: duration.as_secs(),
                    nanos: duration.subsec_nanos(),
                    ..Default::default()
                };
                message.timestamp = MessageField::some(timestamp);
            }
            Err(e) => {
                error!("System time error: {e}");
            }
        }

        // Publish message
        match publisher.publish(&message) {
            Ok(_) => {
                message_count += 1;
                debug!("Publisher has sent small message {id:?}")
            }
            Err(e) => warn!("Error while sending small message: {e:?}"),
        };

        // Print stats every second
        let elapsed = start_time.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let actual_freq = message_count as f64 / elapsed.as_secs_f64();
            info!(
                "Sent {message_count} small messages for variant {variant} in the last {elapsed:?}. Actual frequency: {actual_freq:.2} Hz"
            );
            // Tell the compiler this thread has done and the CPU can pick up another one if any.
            // This is useful to be sure multiple instances of same ServiceBundle have opportunity to
            // get executed
            tokio::task::yield_now().await;
            message_count = 0;
            start_time = Instant::now();
        }
    }
}

/// Repeatedly publish large messages at a specified frequency (stress test)
async fn publish_large_message(publisher: sdv::mw::Publisher<LargeMessage>) {
    let mut id: u32 = 1;
    let mut message_count: u32 = 0;
    let mut start_time = Instant::now();
    let content = create_repeated_nested_test_message();

    let mut interval_timer = setup_frequency_interval(SYS_PROP_PUB_FREQUENCY_HZ, "large");

    loop {
        // Conditionally wait for the next tick ONLY if an interval timer exists
        if let Some(ref mut timer) = interval_timer {
            // Wait for the next tick before making the call
            timer.tick().await;
        }

        debug!("Publishing large message {id:?}...");
        // Go though publications and publish a message each second
        let mut message =
            LargeMessage { id, content: MessageField::some(content.clone()), ..Default::default() };
        id += 1;
        let now = SystemTime::now();
        match now.duration_since(UNIX_EPOCH) {
            Ok(duration) => {
                let timestamp = Timestamp {
                    seconds: duration.as_secs(),
                    nanos: duration.subsec_nanos(),
                    ..Default::default()
                };
                message.timestamp = MessageField::some(timestamp);
            }
            Err(e) => {
                error!("System time error: {e}");
            }
        }

        match publisher.publish(&message) {
            Ok(_) => {
                message_count += 1;
                debug!("Publisher has sent large message {id:?}")
            }
            Err(e) => warn!("Error while sending large message: {e:?}"),
        };

        // Print stats every second
        let elapsed = start_time.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let actual_freq = message_count as f64 / elapsed.as_secs_f64();
            info!(
                "Sent {message_count} large messages in the last {elapsed:?}. Actual frequency: {actual_freq:.2} Hz"
            );
            message_count = 0;
            start_time = Instant::now();
        }
    }
}

#[tracing::instrument(name = "Create Msg")]
fn create_repeated_nested_test_message() -> RepeatedNestedTestMessage {
    const NUM_NESTED_TEST_MESSAGES: usize = 10000;
    let mut rng = rand::rng();

    let test_message_proto = TestMessage {
        d: rng.random(),
        f: rng.random(),
        i32: rng.random(),
        i64: rng.random(),
        u32: rng.random(),
        u64: rng.random(),
        s32: rng.random(),
        s64: rng.random(),
        f32: rng.random(),
        f64: rng.random(),
        sf32: rng.random(),
        sf64: rng.random(),
        b: true,
        str: "Some String Field".to_string(),
        bb: vec![0xff, 0x00, 0x01, 0xff],
        e0: Enum0123::three.into(),
        e4: Enum4567::seven.into(),
        inner: MessageField::some(InnerTestMessage {
            inner_d: rng.random(),
            inner_f: rng.random(),
            inner_i32: rng.random(),
            ..Default::default()
        }),
        TestOneof: Some(TestOneof::OneofD(rng.random())),
        ..Default::default()
    };
    let nested_test_message_proto = NestedTestMessage {
        desc: "A description of a nested test message".to_string(),
        test_message: MessageField::some(test_message_proto),
        ..Default::default()
    };

    RepeatedNestedTestMessage {
        desc: format!("RepeatedNestedTestMessage with array size {NUM_NESTED_TEST_MESSAGES}"),
        nested_test_messages: vec![nested_test_message_proto; NUM_NESTED_TEST_MESSAGES],
        ..Default::default()
    }
}

// ----------------------------------------------------------------
// ----------------------------  RPC  -----------------------------
// ----------------------------------------------------------------

struct SmallMessageRPCImpl {}

impl SmallMessageRPCImpl {
    fn new() -> Self {
        Self {}
    }
}

#[async_trait::async_trait]
impl com_android_sdv_sample_stresstest_small_message_rpc_rpc::Interface for SmallMessageRPCImpl {
    #[allow(non_snake_case, missing_docs)]
    async fn SmallRpcCall(
        &self,
        _caller_id: ServiceFqin,
        request: &stresstest_catalog_proto::stress::SmallMessage,
    ) -> sdv::status::SdvResult<stresstest_catalog_proto::stress::SmallMessage> {
        debug!("Received small request {:?}", request.id);
        // use request as response
        Ok(request.clone())
    }
}

struct LargeMessageRPCImpl {}

impl LargeMessageRPCImpl {
    fn new() -> Self {
        Self {}
    }
}

#[async_trait::async_trait]
impl com_android_sdv_sample_stresstest_large_message_rpc_rpc::Interface for LargeMessageRPCImpl {
    #[allow(non_snake_case, missing_docs)]
    async fn LargeRpcCall(
        &self,
        _caller_id: ServiceFqin,
        request: &stresstest_catalog_proto::stress::LargeMessage,
    ) -> sdv::status::SdvResult<stresstest_catalog_proto::stress::LargeMessage> {
        debug!("Received large request {:?}", request.id);
        // use request as response
        Ok(request.clone())
    }
}

// Keep RPC server threads alive
async fn keep_rpc_server_alive() {
    loop {
        debug!("Keeping alive RPC servers...");
        sleep(Duration::from_secs(60)).await;
    }
}
