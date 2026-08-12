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

//! A sample data tunnel subscriber that reads information about a car's remaining range.

use futures_util::stream::StreamExt;
use log::{debug, error, info, warn};
use sdv::comms::ContextRef;
use sdv::comms::id::ServiceFqin;
use sdv::mw::SdvComms;
use sdv::mw::{SubscribeOptions, clientlib};
use std::future;
use std::sync::Arc;

use vhal_proxy_range_remaining_proto::range_remaining::RangeRemaining;

#[tokio::main(flavor = "multi_thread")]
async fn main() -> anyhow::Result<()> {
    sdv_log::init_logger("SdvRangeRemaining")
        .map_err(|e| anyhow::anyhow!("sdv_log::init_logger - Error {e:?}"))?;

    if let Err(err) = sdv::tracing::try_init_tracing() {
        warn!("Failed to init tracing: {err}");
    }

    binder::ProcessState::start_thread_pool();

    info!("Starting SdvRangeRemaining subscriber binary...");

    sdv::comms::wait_for_agents()
        .map_err(|e| anyhow::anyhow!("Error waiting for Comm Stack agents - Error {e:?}"))?;

    let fqin_builder = ServiceFqin::builder();
    let manager_fqin = fqin_builder
        .sdv_vm_name("sdv-vm")
        .sdv_package_name("com.android.sdv.sample.vsidl_vhal_proxy_integration")
        .service_bundle_name("SdvRangeRemaining")
        .service_instance_name("instance")
        .build()
        .map_err(|e| anyhow::anyhow!("Subscriber should have a valid FQIN - Error {e:?}"))?;

    let context: ContextRef = ContextRef::create(manager_fqin);
    let comms = Arc::new(SdvComms { context });

    debug!("Calling sdv_main...");

    tokio::spawn(async move {
        if let Err(res) = sdv_main(comms).await {
            error!("Service loop stopped: {res:?}.");
        }
    });

    debug!("sdv_range_remaining_subscriber has started successfully");

    future::pending::<()>().await;
    Ok(())
}

async fn sdv_main(comms: Arc<dyn sdv::mw::Communicate>) -> sdv::status::SdvResult<()> {
    info!("Starting subscriber 'SdvRangeRemaining'");

    let mut subscriber = match clientlib::create_observer(
        comms.as_ref(),
        sdv_mw_rs_com_android_sdv_sample_vsidl_vhal_proxy_integration_subscriber_bundle::SubscriberDescriptors::<RangeRemaining>::SDV_SAMPLE_VHAL_PROXY_RANGE_REMAINING,
        &SubscribeOptions::default(),
    ).await {
        Ok(s) => s,
        Err(e) => {
            error!("Failed to create subscriber: {e:?}");
            return Err(e);
        }
    };

    while let Some(msgs_result) = subscriber.next().await {
        match msgs_result {
            Ok(msgs) => {
                for msg in msgs {
                    info!("Received the following protobuf message: {msg:?}");
                }
            }
            Err(e) => {
                error!("Error receiving messages from subscriber: {e:?}");
                // Continue to try and receive more messages, but log the error.
            }
        }
    }

    Ok(())
}
