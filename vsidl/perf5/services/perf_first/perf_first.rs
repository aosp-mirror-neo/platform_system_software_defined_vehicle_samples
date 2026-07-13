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

//! Shared library implementing 'PerfFirst' service bundle logic.

use futures::StreamExt;
use log::{debug, error, info, warn};
use protobuf::MessageField;
use rand::prelude::*;
use sample::service_bundle_configuration::get_property;
use sdv::mw::{Communicate, SdvComms, SubscribeOptions, clientlib};
use sdv_mw_rs_com_android_sdv_sample_perf5_perf_first::{
    PublisherDescriptors, SubscriberDescriptors,
};
use sdv_proto_test_messages::nested_test_message::NestedTestMessage;
use sdv_proto_test_messages::repeated_nested_test_message::RepeatedNestedTestMessage;
use sdv_proto_test_messages::small_test_message::{SmallTestMessage, Timestamp};
use sdv_proto_test_messages::test_message::test_message::{InnerTestMessage, TestOneof};
use sdv_proto_test_messages::test_message::TestMessage;
use sdv_proto_test_messages::test_message::{Enum0123, Enum4567};

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio_util::sync::CancellationToken;

sdv::lifecycle::register_service_bundle!(PerfFirstServiceBundle);

// Disable publisher
const SYS_PROP_DISABLE_PUB_FIRST: &str =
    "persist.com.android.sdv.sample.perf5.perf_first.disable_pub";
// Disable subscriber
const SYS_PROP_DISABLE_SUB_FIRST: &str =
    "persist.com.android.sdv.sample.perf5.perf_first.disable_sub";
// Switch to SmallTestMessage pub/sub
const SYS_PROP_SMALL_MESSAGE: &str = "persist.com.android.sdv.sample.perf5.small_test_message";

struct PerfFirstServiceBundle {
    // Used to shutdown a runtime after on_stop request
    cancellation_token: Option<CancellationToken>,
    // Entry point for comm stack APIs
    context: sdv::comms::ContextRef,
}

impl ServiceBundle for PerfFirstServiceBundle {
    // Called once with the process creation
    fn new(context: sdv::comms::ContextRef) -> PerfFirstServiceBundle {
        if let Err(err) = sdv::tracing::try_init_tracing() {
            warn!("Failed to init service bundles tracing: {err}");
        }
        PerfFirstServiceBundle { cancellation_token: None, context }
    }

    // Called on request to start a service bundle
    fn on_start(&mut self) {
        debug!("on_start called for service bundle...");
        let context = self.context;
        // Create a cancellation token and pass it down the thread to a runtime
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_time().build()
        else {
            panic!("Failed to start the runtime!");
        };
        // Since we must not block the current thread - we spawn our own and detach it
        debug!("spawning thread for service bundle...");
        let _ = std::thread::spawn(move || {
            // Due to async nature of MW/Comms APIs we have to execute a service bundle inside
            // a runtime (Tokio)
            runtime.block_on(async move {
                // Call `sdv_main` which contains a business logic. The function is not supposed to
                // return. The execution must be halted only by on_stop request coming from the
                // lifecycle manager.
                debug!("Calling sdv_main...");
                let res = tokio::select! {
                    res = sdv_main(Arc::new(SdvComms{context})) => res,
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
    let disable_pub = get_property::<bool>(SYS_PROP_DISABLE_PUB_FIRST, false);
    let disable_sub = get_property::<bool>(SYS_PROP_DISABLE_SUB_FIRST, false);
    let use_small_test_message = get_property::<bool>(SYS_PROP_SMALL_MESSAGE, false);

    let mut publisher_futures_join_set = tokio::task::JoinSet::new();
    let mut subscriber_futures_join_set = tokio::task::JoinSet::new();

    if !disable_pub {
        spawn_publishers(comms.as_ref(), &mut publisher_futures_join_set, use_small_test_message)
            .await;
    }

    if !disable_sub {
        if use_small_test_message {
            spawn_subscribers(
                SubscriberDescriptors::<SmallTestMessage>::SMALL_TWO,
                comms.as_ref(),
                &mut subscriber_futures_join_set,
            )
            .await?;
        } else {
            spawn_subscribers(
                SubscriberDescriptors::<RepeatedNestedTestMessage>::REPEATED_TWO,
                comms.as_ref(),
                &mut subscriber_futures_join_set,
            )
            .await?;
        }
    }

    while let Some(e) = subscriber_futures_join_set.join_next().await {
        // One of the futures has completed which indicates an abnormal behavior.
        // Initiating a resubscription could be performed at such a case.
        debug!("{e:?}");
    }
    while let Some(e) = publisher_futures_join_set.join_next().await {
        // One of the futures has completed which indicates an abnormal behavior.
        debug!("{e:?}");
    }
    Ok(())
}

async fn spawn_publishers(
    comms: &dyn Communicate,
    publisher_futures_join_set: &mut tokio::task::JoinSet<()>,
    use_small_test_message: bool,
) {
    debug!("Creating publishers...");
    if use_small_test_message {
        let one_variant = PublisherDescriptors::<SmallTestMessage>::SMALL_ONE;
        let publishers: Vec<sdv::mw::Publisher<SmallTestMessage>> =
            vec![clientlib::create_publisher(comms, one_variant).await.unwrap()];

        // Create a stateful closure for the small message.
        let mut id: u32 = 0;
        let message_creator = move || {
            let msg = create_small_test_message(id);
            id += 1; // Increment id on each tick.
            msg
        };

        publisher_futures_join_set.spawn(publish_messages(publishers, message_creator));
    } else {
        let one_variant = PublisherDescriptors::<RepeatedNestedTestMessage>::REPEATED_ONE;
        let publishers: Vec<sdv::mw::Publisher<RepeatedNestedTestMessage>> =
            vec![clientlib::create_publisher(comms, one_variant).await.unwrap()];

        publisher_futures_join_set.spawn(publish_messages(publishers, create_message));
    }
    debug!("Created futures for publishers.");
}

async fn spawn_subscribers<Proto: protobuf::Message + std::fmt::Debug>(
    descriptor: &clientlib::SubscriberDescriptor<Proto>,
    comms: &dyn Communicate,
    subscriber_futures_join_set: &mut tokio::task::JoinSet<()>,
) -> sdv::status::SdvResult<()> {
    debug!("Waiting for publisher for variant '{descriptor:?}'...");
    sample_perf5_utils::wait_for_publisher_to_be_available(comms, descriptor).await;

    // Add event-based subscriber
    let observer =
        clientlib::create_observer(comms, descriptor, &SubscribeOptions::default()).await?;
    debug!("Created observer for subscriber for variant '{descriptor:?}'");
    subscriber_futures_join_set.spawn(read_test_message(observer));
    debug!("Created future for subscriber for variant '{descriptor:?}'");

    // Add polling subscriber
    let sub = clientlib::create_subscriber(comms, descriptor, &SubscribeOptions::default()).await?;
    debug!("Created subscriber for variant '{descriptor:?}'");
    subscriber_futures_join_set.spawn(read_test_message_using_polling(sub));
    debug!("Created future for subscriber for variant '{descriptor:?}'");
    Ok(())
}

async fn read_test_message(
    mut subscription: std::pin::Pin<
        Box<
            dyn futures::stream::Stream<Item = sdv::status::SdvResult<Vec<impl protobuf::Message>>>
                + Send,
        >,
    >,
) {
    // Reading incoming messages and logging them
    while let Some(Ok(_)) = subscription.next().await {
        debug!("Read message.");
    }
}

async fn read_test_message_using_polling(
    mut subscriber: sdv::mw::Subscriber<impl protobuf::Message>,
) {
    let mut interval = tokio::time::interval(tokio::time::Duration::from_millis(1000));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        info!("Reading test message...");
        let span = tracing::info_span!("Poll next message").entered();
        let read_result = subscriber.read_next_messages_buffered(1);
        span.exit();
        match read_result {
            Ok(_) => info!("Received test message using polling"),
            Err(e) => error!("Subscriber encounter and error: {e:?}"),
        }
    }
}

#[tracing::instrument(name = "Create Msg")]
fn create_message() -> RepeatedNestedTestMessage {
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

#[tracing::instrument(name = "Create Small Msg")]
fn create_small_test_message(id: u32) -> SmallTestMessage {
    // Construct message
    let mut message = SmallTestMessage { id, ..Default::default() };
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
    };
    message
}

// Start publishing messages.
async fn publish_messages<M, F>(mut publishers: Vec<sdv::mw::Publisher<M>>, mut message_creator: F)
where
    M: protobuf::Message + Send + 'static,
    F: FnMut() -> M + Send + 'static,
{
    let mut interval = tokio::time::interval(tokio::time::Duration::from_millis(1000));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        info!("Publishing test message...");

        // Create the message once per tick using the provided closure.
        let message = message_creator();

        // Go though publications and publish the same message
        for publisher in &mut publishers {
            match publisher.publish_buffered(&message) {
                Ok(_) => info!("Publisher has sent message"),
                Err(e) => warn!("Error while sending the TestMessage: {e:?}"),
            };
        }
    }
}
