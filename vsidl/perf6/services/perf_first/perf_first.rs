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

use log::{debug, error, info, warn};
use protobuf::MessageField;
use sdv::mw::SdvComms;
use sdv::mw::{clientlib, Communicate};
use sdv_proto_test_messages::nested_test_message::NestedTestMessage;
use sdv_proto_test_messages::repeated_nested_test_message::RepeatedNestedTestMessageMultiPub;
use sdv_proto_test_messages::test_message::test_message::{InnerTestMessage, TestOneof};
use sdv_proto_test_messages::test_message::TestMessage;
use sdv_proto_test_messages::test_message::{Enum0123, Enum4567};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

sdv::lifecycle::register_service_bundle!(PerfFirstServiceBundle);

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
                let comms = Arc::new(SdvComms { context });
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
    let mut publisher_futures_join_set = tokio::task::JoinSet::new();

    debug!("Getting publishers...");
    // Create publication from comms and put it in an array.
    let publisher = clientlib::create_publisher(
        comms.as_ref(),
        sdv_mw_rs_com_android_sdv_sample_perf6_perf_first::PublisherDescriptors::<
            RepeatedNestedTestMessageMultiPub,
        >::PERF6_MULTI_PUB,
    )
    .await?;

    debug!("Found publisher.");
    publisher_futures_join_set.spawn(publish_test_message(vec![publisher]));
    debug!("Created futures for publishers.");

    while let Some(e) = publisher_futures_join_set.join_next().await {
        // One of the futures has completed which indicates an abnormal behavior.
        error!("{e:?}");
    }
    Ok(())
}

fn create_message() -> RepeatedNestedTestMessageMultiPub {
    let test_message_proto = TestMessage {
        d: f64::MIN,
        f: f32::MAX,
        i32: i32::MIN,
        i64: i64::MAX,
        u32: u32::MIN,
        u64: u64::MAX,
        s32: i32::MIN,
        s64: i64::MAX,
        f32: u32::MIN,
        f64: u64::MAX,
        sf32: i32::MIN,
        sf64: i64::MAX,
        b: true,
        str: "Some String Field".to_string(),
        bb: vec![0xff, 0x00, 0x01, 0xff],
        e0: Enum0123::three.into(),
        e4: Enum4567::seven.into(),
        inner: MessageField::some(InnerTestMessage {
            inner_d: f64::MAX,
            inner_f: f32::MIN,
            inner_i32: i32::MAX,
            ..Default::default()
        }),
        TestOneof: Some(TestOneof::OneofD(f64::MAX)),
        ..Default::default()
    };
    let nested_test_message_proto = NestedTestMessage {
        desc: "A description of a nested test message".to_string(),
        test_message: MessageField::some(test_message_proto),
        ..Default::default()
    };

    RepeatedNestedTestMessageMultiPub {
        desc: format!("RepeatedNestedTestMessageMultiPub with array size {}", 10000),
        nested_test_messages: vec![nested_test_message_proto; 10000],
        ..Default::default()
    }
}

// Start publishing messages.
async fn publish_test_message(
    mut publishers: Vec<sdv::mw::Publisher<RepeatedNestedTestMessageMultiPub>>,
) {
    let mut interval = tokio::time::interval(tokio::time::Duration::from_millis(1000));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        info!("Publishing test message...");
        // Go though publications and publish a message each second
        for publisher in &mut publishers {
            let message = create_message();
            match publisher.publish_buffered(&message) {
                Ok(_) => info!("Publisher has sent message"),
                Err(e) => warn!("Error while sending the RepeatedNestedTestMessageMultiPub {e:?}"),
            };
        }
    }
}
