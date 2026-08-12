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

//! A sample data tunnel publisher that publishes information about a car's tire pressure.

mod data_generator;

use data_generator::TirePressureGenerator;
use log::{debug, error, info, trace, warn};
use sdv::comms::ContextRef;
use sdv::comms::id::ServiceFqin;
use sdv::mw::SdvComms;
use sdv::mw::clientlib;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;

use tire_pressure_proto::tire_pressure::TirePressure;

#[tokio::main(flavor = "multi_thread")]
async fn main() -> anyhow::Result<()> {
    sdv_log::init_logger("SdvTirePressurePublisher")
        .map_err(|e| anyhow::anyhow!("sdv_log::init_logger - Error {e:?}"))?;

    if let Err(err) = sdv::tracing::try_init_tracing() {
        warn!("Failed to init tracing: {err}");
    }

    binder::ProcessState::start_thread_pool();

    info!("Starting SdvTirePressurePublisher binary...");

    sdv::comms::wait_for_agents()
        .map_err(|e| anyhow::anyhow!("Error waiting for Comm Stack agents - Error {e:?}"))?;

    let fqin_builder = ServiceFqin::builder();
    let manager_fqin = fqin_builder
        .sdv_vm_name("sdv-vm")
        .sdv_package_name("com.android.sdv.sample.vsidl_vhal_proxy_integration")
        .service_bundle_name("TirePressurePublisher")
        .service_instance_name("instance")
        .build()
        .map_err(|e| anyhow::anyhow!("Publisher should have a valid FQIN - Error {e:?}"))?;

    let context: ContextRef = ContextRef::create(manager_fqin);
    let comms = Arc::new(SdvComms { context });

    debug!("Calling sdv_main...");

    log::debug!("sdv_tire_pressure_publisher has started successfully");

    if let Err(res) = sdv_main(comms).await {
        error!("Service loop stopped: {res:?}.");
        return Err(anyhow::anyhow!("Service loop stopped: {res:?}"));
    }

    Ok(())
}

async fn sdv_main(comms: Arc<dyn sdv::mw::Communicate>) -> sdv::status::SdvResult<()> {
    info!("Starting publisher 'SdvTirePressurePublisher'");

    let _service_bundle =
        match sdv_mw_rs_com_android_sdv_sample_vsidl_vhal_proxy_integration_tire_pressure_publisher::TirePressurePublisher::builder()
            .set_comms(comms.clone())
            .build()
            .await
        {
            Ok(service) => service,
            Err(e) => {
                error!("Failed to build service bundle: {e}");
                return Err(sdv::status::SdvStatus::with_message(
                    sdv::status::SdvStatusCode::Internal,
                    e.to_string(),
                ));
            }
        };

    // TODO(b/527452357): Remove these overrides once VHAL proxy supports natively generated
    // vsidlc service unit names and variable-length messages.
    let descriptor_fl = sdv_mw_rs_com_android_sdv_sample_vsidl_vhal_proxy_integration_tire_pressure_publisher::PublisherDescriptors::<TirePressure>::SDV_SAMPLE_VHAL_PROXY_TIRE_PRESSURE_FRONT_LEFT
        .clone()
        .with_max_message_size(6)
        .with_service_unit_name("sdv-sample-vhal-proxy-tire-pressure-front-left");

    let mut publisher_fl = match clientlib::create_publisher(comms.as_ref(), &descriptor_fl).await {
        Ok(p) => p,
        Err(e) => {
            error!("Failed to create publisher for front left: {e:?}");
            return Err(e);
        }
    };

    let descriptor_fr = sdv_mw_rs_com_android_sdv_sample_vsidl_vhal_proxy_integration_tire_pressure_publisher::PublisherDescriptors::<TirePressure>::SDV_SAMPLE_VHAL_PROXY_TIRE_PRESSURE_FRONT_RIGHT
        .clone()
        .with_max_message_size(6)
        .with_service_unit_name("sdv-sample-vhal-proxy-tire-pressure-front-right");

    let mut publisher_fr = match clientlib::create_publisher(comms.as_ref(), &descriptor_fr).await {
        Ok(p) => p,
        Err(e) => {
            error!("Failed to create publisher for front right: {e:?}");
            return Err(e);
        }
    };

    let descriptor_rl = sdv_mw_rs_com_android_sdv_sample_vsidl_vhal_proxy_integration_tire_pressure_publisher::PublisherDescriptors::<TirePressure>::SDV_SAMPLE_VHAL_PROXY_TIRE_PRESSURE_REAR_LEFT
        .clone()
        .with_max_message_size(6)
        .with_service_unit_name("sdv-sample-vhal-proxy-tire-pressure-rear-left");

    let mut publisher_rl = match clientlib::create_publisher(comms.as_ref(), &descriptor_rl).await {
        Ok(p) => p,
        Err(e) => {
            error!("Failed to create publisher for rear left: {e:?}");
            return Err(e);
        }
    };

    let descriptor_rr = sdv_mw_rs_com_android_sdv_sample_vsidl_vhal_proxy_integration_tire_pressure_publisher::PublisherDescriptors::<TirePressure>::SDV_SAMPLE_VHAL_PROXY_TIRE_PRESSURE_REAR_RIGHT
        .clone()
        .with_max_message_size(6)
        .with_service_unit_name("sdv-sample-vhal-proxy-tire-pressure-rear-right");

    let mut publisher_rr = match clientlib::create_publisher(comms.as_ref(), &descriptor_rr).await {
        Ok(p) => p,
        Err(e) => {
            error!("Failed to create publisher for rear right: {e:?}");
            return Err(e);
        }
    };

    let mut data_generator = TirePressureGenerator::new();
    loop {
        let message = data_generator.generate();
        // TODO(b/526597116): Revert to `publish(&message)` once fixed-size padding is no longer required by the VHAL proxy subscriber.
        match publisher_fl.publish_buffered(&message) {
            Ok(_) => trace!("Message published to DT (FL)"),
            Err(err) => error!("Failed to publish message to DT (FL): {err:?}"),
        }
        match publisher_fr.publish_buffered(&message) {
            Ok(_) => trace!("Message published to DT (FR)"),
            Err(err) => error!("Failed to publish message to DT (FR): {err:?}"),
        }
        match publisher_rl.publish_buffered(&message) {
            Ok(_) => trace!("Message published to DT (RL)"),
            Err(err) => error!("Failed to publish message to DT (RL): {err:?}"),
        }
        match publisher_rr.publish_buffered(&message) {
            Ok(_) => trace!("Message published to DT (RR)"),
            Err(err) => error!("Failed to publish message to DT (RR): {err:?}"),
        }
        sleep(Duration::from_millis(2000)).await;
    }
}
