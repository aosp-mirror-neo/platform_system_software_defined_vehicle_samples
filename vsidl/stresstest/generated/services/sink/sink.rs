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

//! Shared library implementing 'Sink' service bundle logic.

use async_trait::async_trait;
use com_android_sdv_sample_stresstest_large_message_rpc_rpc::Client as LargeMessageRpcClient;
use com_android_sdv_sample_stresstest_small_message_rpc_rpc::Client as SmallMessageRpcClient;
use futures::Stream;
use futures::StreamExt;
use log::{debug, error, info, warn};
use protobuf::MessageField;
use rand::prelude::*;
use sample::service_bundle_configuration::get_property;
use sdv::mw::{Availability, ClientOptions, RpcClient, SubscribeOptions};
use sdv::mw::{Communicate, SdvComms, clientlib};
use sdv::status::SdvResult;
use sdv_mw_rs_com_android_sdv_sample_stresstest_sink::{ClientDescriptors, SubscriberDescriptors};
use sdv_proto_test_messages::nested_test_message::NestedTestMessage;
use sdv_proto_test_messages::repeated_nested_test_message::RepeatedNestedTestMessage;
use sdv_proto_test_messages::test_message::TestMessage;
use sdv_proto_test_messages::test_message::test_message::{InnerTestMessage, TestOneof};
use sdv_proto_test_messages::test_message::{Enum0123, Enum4567};
use std::cmp::max;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use stresstest_catalog_proto::stress::LargeMessage;
use stresstest_catalog_proto::stress::SmallMessage;
// Add interval import
use tokio::time::Interval;
use tokio::time::{interval, sleep};
use tokio_util::sync::CancellationToken;

sdv::lifecycle::register_service_bundle!(SinkServiceBundle);

/// Enable subscriber for small messages
const SYS_PROP_SUB_SMALL: &str = "persist.com.android.sdv.sample.stresstest.sink.sub_small";
/// Enable subscriber for large messages
const SYS_PROP_SUB_LARGE: &str = "persist.com.android.sdv.sample.stresstest.sink.sub_large";
/// Enable RPC client for small messages
const SYS_PROP_RPC_SMALL: &str = "persist.com.android.sdv.sample.stresstest.sink.rpc_small";
/// Enable RPC client for large messages
const SYS_PROP_RPC_LARGE: &str = "persist.com.android.sdv.sample.stresstest.sink.rpc_large";
/// Target RPC call frequency in Hz (calls per second). If 0 or less, the RPC loop won't run.
const SYS_PROP_RPC_FREQUENCY_HZ: &str =
    "persist.com.android.sdv.sample.stresstest.sink.rpc_frequency_hz";
/// Use create_subscriber (single message stream) instead of create_observer (batch stream)
const SYS_PROP_USE_SUBSCRIBER: &str =
    "persist.com.android.sdv.sample.stresstest.sink.use_subscriber";

/// Set custom instance name of service bundle Source
const SYS_PROP_SOURCE_INSTANCE_NAME: &str =
    "persist.com.android.sdv.sample.stresstest.source.instance_name";

struct SinkServiceBundle {
    // Used to shutdown a runtime after on_stop request
    cancellation_token: Option<CancellationToken>,
    // Entry point for comm stack APIs
    context: sdv::comms::ContextRef,
}

impl ServiceBundle for SinkServiceBundle {
    // Called once with the process creation
    fn new(context: sdv::comms::ContextRef) -> SinkServiceBundle {
        if let Err(err) = sdv::tracing::try_init_tracing() {
            warn!("Failed to init service bundles tracing: {err}");
        }
        SinkServiceBundle { cancellation_token: None, context }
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
                // At this point service units (publications / RPC servers offered by a service
                // bundle) can be already discovered through SD.
                // Call `sdv_main` which contains a business logic. The function is not supposed to
                // return. The execution must be halted only by on_stop request coming from the
                // lifecycle manager.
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
    let enable_sub_small = get_property::<bool>(SYS_PROP_SUB_SMALL, false);
    let enable_sub_large = get_property::<bool>(SYS_PROP_SUB_LARGE, false);
    let enable_rpc_small = get_property::<bool>(SYS_PROP_RPC_SMALL, false);
    let enable_rpc_large = get_property::<bool>(SYS_PROP_RPC_LARGE, false);
    let use_subscriber = get_property::<bool>(SYS_PROP_USE_SUBSCRIBER, false);

    let instance_name =
        get_property::<String>(SYS_PROP_SOURCE_INSTANCE_NAME, String::from("instance"));
    let subscribe_option = SubscribeOptions::default();

    let mut futures_join_set = tokio::task::JoinSet::new();

    if enable_sub_small {
        let descriptor = SubscriberDescriptors::<SmallMessage>::SMALL_MESSAGE;
        debug!("Waiting for publisher for SmallMessage...");
        wait_for_publisher_to_be_available(comms.as_ref(), descriptor).await?;

        if use_subscriber {
            // Create Subscriber
            let subscriber =
                clientlib::create_subscriber(comms.as_ref(), descriptor, &subscribe_option).await?;
            debug!("Created subscriber for SmallMessage");
            futures_join_set.spawn(read_small_message(subscriber, instance_name.clone()));
            debug!("Created future for subscriber for SmallMessage");
        } else {
            // Create Observer
            let subscription =
                clientlib::create_observer(comms.as_ref(), descriptor, &subscribe_option).await?;
            debug!("Created observer for SmallMessage");
            futures_join_set.spawn(read_small_message(subscription, instance_name.clone()));
            debug!("Created future for observer for SmallMessage");
        }
    }

    if enable_sub_large {
        let descriptor = SubscriberDescriptors::<LargeMessage>::LARGE_MESSAGE;
        debug!("Waiting for publisher for LargeMessage...");
        wait_for_publisher_to_be_available(comms.as_ref(), descriptor).await?;
        let subscriber =
            clientlib::create_observer(comms.as_ref(), descriptor, &subscribe_option).await?;
        debug!("Created observer for LargeMessage");
        futures_join_set.spawn(read_large_message(subscriber, instance_name.clone()));
        debug!("Created future for subscriber for LargeMessage");
    }

    if enable_rpc_small {
        let descriptor = ClientDescriptors::<SmallMessageRpcClient>::SMALL_MESSAGE_RPC;
        let client =
            wait_for_rpc_client_to_be_available(comms.as_ref(), descriptor, instance_name.clone())
                .await?;
        futures_join_set.spawn(call_small_rpc(client, instance_name.clone()));
    }

    if enable_rpc_large {
        let descriptor = ClientDescriptors::<LargeMessageRpcClient>::LARGE_MESSAGE_RPC;
        let client =
            wait_for_rpc_client_to_be_available(comms.as_ref(), descriptor, instance_name.clone())
                .await?;
        futures_join_set.spawn(call_large_rpc(client, instance_name.clone()));
    }

    while let Some(e) = futures_join_set.join_next().await {
        // One of the futures has completed which indicates an abnormal behavior.
        // Initiating a resubscription could be performed at such a case.
        error!("Future joined with result: {e:?}");
    }
    Ok(())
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
// ---------------------------- PUBSUB ----------------------------
// ----------------------------------------------------------------

fn calculate_elapsed_time(
    start_secs: u64,
    start_nanos: u32,
) -> Result<Duration, std::time::SystemTimeError> {
    // 1. Reconstruct the starting SystemTime
    let start_duration = Duration::new(start_secs, start_nanos);
    let start_time = UNIX_EPOCH + start_duration;

    // 2. Get the current time
    let current_time = SystemTime::now();

    // 3. Calculate the duration since the start time
    current_time.duration_since(start_time)
}

/// Waits for the publisher to become available on this or cross-VM.
pub async fn wait_for_publisher_to_be_available<Proto: protobuf::Message + std::fmt::Debug>(
    comms: &dyn Communicate,
    descriptor: &clientlib::SubscriberDescriptor<Proto>,
) -> SdvResult<()> {
    debug!("Waiting for publisher {descriptor:#?}");
    let mut event_stream =
        clientlib::create_registration_event_stream(comms, descriptor).await.map_err(|e| {
            error!("unable to generate a registration event: {e:?}");
            e
        })?;

    loop {
        debug!("Waiting for publisher loop.");
        match event_stream.next().await {
            Some(Availability::Available) => break, // Subscription topic registered.
            Some(Availability::Unavailable) => {
                debug!("Still waiting for publisher...");
            } // Topic unregistered (ignore for now).
            None => {
                debug!("Stream terminated.");
                break;
            } // Stream termination.
        }
    }
    debug!("Publisher found");
    Ok(())
}

#[async_trait]
trait MessageReader<T> {
    // ... (rest of trait and impls)
    /// Fetches the next available batch of messages.
    /// Returns `None` if the source is exhausted.
    async fn next_messages(&mut self) -> Option<SdvResult<Vec<T>>>;
}

#[async_trait]
impl<T: Send + protobuf::Message> MessageReader<T>
    for Pin<Box<dyn Stream<Item = SdvResult<Vec<T>>> + Send>>
{
    async fn next_messages(&mut self) -> Option<SdvResult<Vec<T>>> {
        self.next().await
    }
}

#[async_trait]
impl<T: Send + protobuf::Message> MessageReader<T> for sdv::mw::Subscriber<T> {
    async fn next_messages(&mut self) -> Option<SdvResult<Vec<T>>> {
        Some(self.read_next_messages(u32::MAX))
    }
}

async fn read_small_message<R>(mut reader: R, instance_name: String)
where
    R: MessageReader<SmallMessage> + Send,
{
    let mut per_sec_message_count: u32 = 0;
    let mut total_message_count: u32 = 0;
    let mut start_time = Instant::now();
    let mut max_received_id: u32 = 0;
    let mut total_latency: Duration = Duration::from_secs(0);
    let mut latency_count: u32 = 0;

    loop {
        // Reading incoming messages and logging them.
        while let Some(Ok(messages)) = reader.next_messages().await {
            for message in messages {
                debug!("Received small message: {:?}", message.id);
                per_sec_message_count += 1;
                total_message_count += 1;
                max_received_id = max(max_received_id, message.id);

                // Calculate latency
                if let Some(sent_time) = message.timestamp.as_ref() {
                    match calculate_elapsed_time(sent_time.seconds, sent_time.nanos) {
                        Ok(latency) => {
                            total_latency += latency;
                            latency_count += 1;
                        }
                        Err(e) => {
                            error!("Failed to calculate latency: {e}");
                        }
                    }
                }
            }

            // Print stats every second
            if start_time.elapsed() >= Duration::from_secs(1) {
                let loss_percentage = if max_received_id > 0 {
                    let lost_count = max_received_id.saturating_sub(total_message_count);
                    (lost_count as f64 / max_received_id as f64) * 100.0
                } else {
                    // If no messages expected yet (max_id is 0), loss is 0%.
                    0.0
                };

                info!(
                    "Received {per_sec_message_count} small messages from instance '{instance_name}' in the last second"
                );
                info!(
                    "Total received {total_message_count} of {max_received_id} small messages from instance '{instance_name}'. Loss: {loss_percentage:.2}%"
                );

                if latency_count > 0 {
                    let avg_latency = total_latency / latency_count;
                    info!("Average small message latency: {:?}", avg_latency.as_nanos());
                    total_latency = Duration::from_secs(0);
                    latency_count = 0;
                }

                per_sec_message_count = 0;
                start_time = Instant::now();
            }
        }
        debug!("read_small_message stream closed");
    }
}

async fn read_large_message<R>(mut reader: R, instance_name: String)
where
    R: MessageReader<LargeMessage> + Send,
{
    let mut per_sec_message_count: u32 = 0;
    let mut total_message_count: u32 = 0;
    let mut start_time = Instant::now();
    let mut max_received_id: u32 = 0;
    let mut total_latency: Duration = Duration::from_secs(0);
    let mut latency_count: u32 = 0;

    loop {
        // Reading incoming messages and logging them.
        while let Some(Ok(messages)) = reader.next_messages().await {
            for message in messages {
                debug!("Received large message: {:?}", message.id);
                per_sec_message_count += 1;
                total_message_count += 1;
                max_received_id = max(max_received_id, message.id);

                // Calculate latency
                if let Some(sent_time) = message.timestamp.as_ref() {
                    match calculate_elapsed_time(sent_time.seconds, sent_time.nanos) {
                        Ok(latency) => {
                            total_latency += latency;
                            latency_count += 1;
                        }
                        Err(e) => {
                            error!("Failed to calculate latency: {e}");
                        }
                    }
                }
            }

            // Print stats every second
            if start_time.elapsed() >= Duration::from_secs(1) {
                let loss_percentage = if max_received_id > 0 {
                    let lost_count = max_received_id.saturating_sub(total_message_count);
                    (lost_count as f64 / max_received_id as f64) * 100.0
                } else {
                    // If no messages expected yet (max_id is 0), loss is 0%.
                    0.0
                };

                info!(
                    "Received {per_sec_message_count} large messages from instance '{instance_name}' in the last second"
                );
                info!(
                    "Total received {total_message_count} of {max_received_id} large messages from instance '{instance_name}'. Loss: {loss_percentage:.2}%"
                );

                if latency_count > 0 {
                    let avg_latency = total_latency / latency_count;
                    info!("Average large message latency: {:?}", avg_latency.as_nanos());
                    total_latency = Duration::from_secs(0);
                    latency_count = 0;
                }

                per_sec_message_count = 0;
                start_time = Instant::now();
            }
        }
        debug!("read_large_message stream closed");
    }
}

// ----------------------------------------------------------------
// ----------------------------  RPC  -----------------------------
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
            "RPC {message_type_label} frequency ({frequency_hz} Hz) from property '{prop_name}' is negative and invalid. Loop will not be frequency-limited."
        );
        None // Treat invalid frequency like max speed (no timer)
    } else if frequency_hz > 0.0 {
        // Initialize interval timer only if frequency is positive
        let interval_duration = Duration::from_secs_f64(1.0 / frequency_hz);
        info!(
            "Starting {message_type_label} RPC calls with frequency: {frequency_hz} Hz (interval: {interval_duration:?}) from property '{prop_name}'"
        );
        Some(interval(interval_duration))
    } else {
        // frequency_hz == 0.0
        info!(
            "Starting {message_type_label} RPC calls with frequency: 0 Hz (running as fast as possible) from property '{prop_name}'"
        );
        None // No timer needed for max speed
    }
}

/// Waits for the RPC client to become available on this or cross-VM.
async fn wait_for_rpc_client_to_be_available<Client: RpcClient>(
    comms: &dyn Communicate,
    descriptor: &clientlib::ClientDescriptor<Client>,
    instance_name: String,
) -> SdvResult<Client> {
    let sleep_duration = Duration::from_secs(1);
    let mut retries = 30;

    info!("Waiting for {} to be available...", instance_name);
    let mut event_stream = clientlib::create_server_registration_event_stream(comms, descriptor)
        .await
        .map_err(|e| {
            error!("Failed to create registration event stream: {e:?}");
            e
        })?;

    loop {
        match event_stream.next().await {
            Some(Availability::Available) => break,
            _ => {
                retries -= 1;
                if retries < 0 {
                    return Err(sdv::status::SdvStatus::new(
                        sdv::status::SdvStatusCode::DeadlineExceeded,
                    ));
                }
                sleep(sleep_duration).await;
            }
        }
    }

    clientlib::create_rpc_client(comms, descriptor, ClientOptions::default()).await
}

async fn call_small_rpc(client: SmallMessageRpcClient, instance_name: String) {
    let mut id: u32 = 1;
    let mut message_count: u32 = 0;
    let mut start_time = Instant::now();
    let mut total_latency: Duration = Duration::from_secs(0);
    let mut latency_count: u32 = 0;

    let mut interval_timer = setup_frequency_interval(SYS_PROP_RPC_FREQUENCY_HZ, "small");

    loop {
        // Conditionally wait for the next tick ONLY if an interval timer exists
        if let Some(ref mut timer) = interval_timer {
            // Wait for the next tick before making the call
            timer.tick().await;
        }

        let request = SmallMessage { id, ..Default::default() };
        id += 1;

        let request_time = Instant::now();
        match client.SmallRpcCall(&request).await {
            Ok(response) => {
                message_count += 1;
                let response_time = Instant::now();
                let latency = response_time.duration_since(request_time);
                total_latency += latency;
                latency_count += 1;
                debug!("Request: {request:?}, Response: {response:?}");
            }
            Err(e) => error!("RPC error for {request:?}: {e}"),
        };

        // Print stats every second
        let elapsed = start_time.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let actual_freq = message_count as f64 / elapsed.as_secs_f64();
            info!(
                "Made {message_count} small RPC requests calling instance '{instance_name}' in the last {elapsed:?}. Actual frequency: {actual_freq:.2} Hz"
            );
            if latency_count > 0 {
                let avg_latency = total_latency / latency_count;
                info!(
                    "Average small RPC latency calling instance '{}' ({} samples): {:?}",
                    instance_name,
                    latency_count,
                    avg_latency.as_nanos()
                );
                // Reset for next interval
                total_latency = Duration::from_secs(0);
                latency_count = 0;
            }
            message_count = 0;
            start_time = Instant::now();
        }
    }
}

async fn call_large_rpc(client: LargeMessageRpcClient, instance_name: String) {
    let mut id: u32 = 1;
    let mut message_count: u32 = 0;
    let mut start_time = Instant::now();
    let content = create_repeated_nested_test_message(); // Create content once
    let mut total_latency: Duration = Duration::from_secs(0);
    let mut latency_count: u32 = 0;

    let mut interval_timer = setup_frequency_interval(SYS_PROP_RPC_FREQUENCY_HZ, "large");

    loop {
        // Conditionally wait for the next tick ONLY if an interval timer exists
        if let Some(ref mut timer) = interval_timer {
            // Wait for the next tick before making the call
            timer.tick().await;
        }

        let request =
            LargeMessage { id, content: MessageField::some(content.clone()), ..Default::default() };
        id += 1;

        let request_time = Instant::now();
        match client.LargeRpcCall(&request).await {
            Ok(response) => {
                message_count += 1;
                let response_time = Instant::now();
                let latency = response_time.duration_since(request_time);
                total_latency += latency;
                latency_count += 1;
                debug!("Request: {request:?}, Response: {response:?}");
            }
            Err(e) => {
                error!("Large RPC error for request ID {:?}: {:?}", request.id, e);
            }
        };

        // Print stats every second
        let elapsed = start_time.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let actual_freq = message_count as f64 / elapsed.as_secs_f64();
            info!(
                "Made {message_count} large RPC requests calling instance '{instance_name}' in the last {elapsed:?}. Actual frequency: {actual_freq:.2} Hz"
            );
            if latency_count > 0 {
                let avg_latency = total_latency / latency_count;
                info!(
                    "Average large RPC latency calling instance '{}' ({} samples): {:?}",
                    instance_name,
                    latency_count,
                    avg_latency.as_nanos()
                );
                // Reset for next interval
                total_latency = Duration::from_secs(0);
                latency_count = 0;
            }
            message_count = 0;
            start_time = Instant::now();
        }
    }
}
