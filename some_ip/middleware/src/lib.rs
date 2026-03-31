// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.
//!  SOME/IP sample client with data tunnel.
#![allow(missing_docs)]

use futures::StreamExt;

use rand::Rng;

use sdv_mw_rs_com_android_sdv_sample_someip_rear_tire_service::{
    PublisherDescriptors, SubscriberDescriptors,
};

use log::{debug, error, info, trace, warn};
use sdv::mw::clientlib;
use sdv::mw::SdvComms;
use sdv::mw::SubscribeOptions;
use sdv::status::SdvResult;
use sdv::status::{SdvStatus, SdvStatusCode};
use someip_messages_catalog::composite_tire::SomeIpCompositeTirePressure;
use someip_messages_catalog::tire::SomeIpTirePressure;
use std::thread::JoinHandle;
use tokio::time::Duration;
use tokio_util::sync::CancellationToken;

const PUBLISHER_START_TIMEOUT: u64 = 5000;
const PUBLISHER_POLL_INTERVAL: u64 = 200;

pub struct MiddlewareSomeIpSampleService {
    // Entry point for comm stack APIs.
    context: ContextRef,
    // Used to shutdown a runtime after on_stop request
    cancellation_token: Option<CancellationToken>,
    // Execution thread to get results when the bundle is stopped.
    execution_thread: Option<JoinHandle<()>>,
}

// Register the new service bundle.
sdv::lifecycle::register_service_bundle!(MiddlewareSomeIpSampleService);

impl ServiceBundle for MiddlewareSomeIpSampleService {
    /// Creates a new instance of the MiddlewareSomeIpSampleService.
    /// Called when service bundle is created by the system.
    ///
    /// Context object is provided as a parameter that gives access to the
    /// communication stack APIs.
    fn new(context: ContextRef) -> MiddlewareSomeIpSampleService {
        // Memory allocations and static data loading should be done as
        // part of this method.
        //
        // Loading of the dynamic resources (sockets, files, etc)
        // is strongly discouraged due to possible Suspend-to-RAM scenario.
        //
        // The dynamic data can be loaded in the [Self::on_start()] method.
        debug!("Creating {}.", context.get_self_fqin());
        MiddlewareSomeIpSampleService { context, cancellation_token: None, execution_thread: None }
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
impl Drop for MiddlewareSomeIpSampleService {
    fn drop(&mut self) {
        // Static resources deallocation needs to be implemented in the drop method.
        debug!("Drop {}.", self.context.get_self_fqin());
    }
}

impl MiddlewareSomeIpSampleService {
    fn create_cancellation_token(&mut self) -> CancellationToken {
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());
        cancellation_token
    }
}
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

            // Call `foo_main` which contains a business logic.
            // The function is not supposed to return.
            // The execution must be halted only by `on_stop` request coming from the
            // lifecycle manager.
            let res = tokio::select! {
                res = rear_tire_service_main(context) => res,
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

async fn rear_tire_service_main(context: ContextRef) -> sdv::status::SdvResult<()> {
    // SdvComms requires a running binder thread.
    binder::ProcessState::start_thread_pool();
    let sdv_comms = SdvComms { context };

    info!("Waiting for some-ip-tire-pressure-rear-right publisher");
    let mut tp_observer = wait_for_observer(
        &sdv_comms,
        SubscriberDescriptors::<SomeIpTirePressure>::SOME_IP_TIRE_PRESSURE_REAR_RIGHT,
    )
    .await?;

    info!("Waiting for some-ip-composite-tire-pressure-rear-right publisher");
    let mut ctp_observer = wait_for_observer(
        &sdv_comms,
        SubscriberDescriptors::<SomeIpCompositeTirePressure>::SOME_IP_COMPOSITE_TIRE_PRESSURE_REAR_RIGHT,
    )
    .await?;

    info!("Observers created!");
    tokio::spawn(async move {
        loop {
            match tp_observer.next().await {
                Some(Ok(messages)) => {
                    for message in messages {
                        check_tire_pressure(message.pressure);
                    }
                }
                Some(Err(_)) => {
                    // error reading message
                    error!("ERROR on reading SomeIpTirePressure::REAR_RIGHT!");
                }
                _ => {
                    error!("Got none on Tire Pressure observer");
                }
            }
        }
    });

    tokio::spawn(async move {
        loop {
            match ctp_observer.next().await {
                Some(Ok(messages)) => {
                    for message in messages {
                        let outer_pressure = message.outer_pressure;
                        let nested_pressure = message.nested_pressure.pressure;
                        info!("Received composite tire pressure. Outer pressure: {outer_pressure}, Nested pressure {nested_pressure}");
                    }
                }
                Some(Err(_)) => {
                    // error reading message
                    error!("ERROR on reading SomeIpCompositeTirePressure::REAR_RIGHT!");
                }
                _ => {
                    error!("Got none on Composite Tire Pressure observer");
                }
            }
        }
    });

    info!("Started SDV someip Service");
    let mut tp_message = SomeIpTirePressure::new();
    let mut composite_tp_message = SomeIpCompositeTirePressure::new();

    let tp_publisher = clientlib::create_publisher(
        &sdv_comms,
        PublisherDescriptors::<SomeIpTirePressure>::SOME_IP_TIRE_PRESSURE_REAR_LEFT,
    )
    .await?;

    let ctp_publisher =  clientlib::create_publisher(
            &sdv_comms,
            PublisherDescriptors::<SomeIpCompositeTirePressure>::SOME_IP_COMPOSITE_TIRE_PRESSURE_REAR_LEFT,
        )
        .await?;

    let mut counter = 0;
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        counter += 1;
        if counter % 2 == 0 {
            tp_message.pressure = rand::thread_rng().gen_range(0..40);
            if let Err(err) = tp_publisher.publish(&tp_message) {
                error!("Error publishing {err:?}");
            } else {
                info!(
                    "Published to 'SomeIpTirePressure::REAR_LEFT': TirePressure {}",
                    tp_message.pressure
                );
            }
        } else {
            composite_tp_message.outer_pressure = rand::thread_rng().gen_range(0..40);
            let mut nested_message = SomeIpTirePressure::new();
            nested_message.pressure = rand::thread_rng().gen_range(0..40);
            composite_tp_message.nested_pressure = Some(nested_message).into();
            if let Err(err) = ctp_publisher.publish(&composite_tp_message) {
                error!("Error publishing {err:?}");
            } else {
                info!(
                    "Published to 'SomeIpCompositeTirePressure::REAR_LEFT': CompositeTirePressure (Outer: {}, Nested: {})",
                    composite_tp_message.outer_pressure,
                    composite_tp_message.nested_pressure.pressure
                );
            }
        }
    }
}

async fn wait_for_observer<T: protobuf::Message + std::fmt::Debug>(
    sdv_comms: &SdvComms,
    descriptor: &clientlib::SubscriberDescriptor<T>,
) -> SdvResult<std::pin::Pin<Box<dyn futures::stream::Stream<Item = SdvResult<Vec<T>>> + Send>>> {
    let mut counter = 0;
    let counter_end = PUBLISHER_START_TIMEOUT.div_ceil(PUBLISHER_POLL_INTERVAL);
    loop {
        match clientlib::create_observer(
            sdv_comms,
            descriptor,
            &SubscribeOptions::builder()
                .read_on_subscribe(true)
                .min_interval(std::time::Duration::from_secs(1))
                .build()?,
        )
        .await
        {
            Ok(observer) => {
                return Ok(observer);
            }
            Err(e) => {
                tokio::time::sleep(Duration::from_millis(PUBLISHER_POLL_INTERVAL)).await;
                counter += 1;
                if counter == counter_end {
                    return Err(e);
                }
            }
        }
    }
}

fn check_tire_pressure(pressure: u32) {
    if pressure > 32u32 {
        info!("Warning! Tire Pressure too high {pressure:?} \u{26A0}");
    } else if pressure < 25u32 {
        info!("Warning! Tire Pressure too low {pressure:?} \u{26A0}");
    } else {
        info!("Tire Pressure is good {pressure:?} \u{1F7E2}");
    }
}
