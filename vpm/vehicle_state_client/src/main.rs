//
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
//
//! Vehicle and Power Mode Service.

use futures_util::StreamExt;
use log::info;
use sdv_comms::ContextRef;
use sdv_comms::id::ServiceFqin;
use sdv_mw_rs_com_android_sdv_vpm_vehicle_client_subscriber_vehicle_state_subscriber::VehicleStateSubscriber;
use sdv_mw_rs_com_android_sdv_vpm_vehicle_client_subscriber_vehicle_state_subscriber::subscriber;
use sdv_mw_rs_comms::SubscribeOptions;
use sdv_mw_rs_sdv_comms::SdvComms;
use std::sync::Arc;

static LOG_TAG: &str = "vehicle-state-subs";

#[tokio::main]
async fn main() {
    sdv_log::init_logger(LOG_TAG).unwrap();
    info!("Vehicle State subscriber is starting client starting");
    let context = create_context();
    let comms = SdvComms { context };
    let mut bundle = VehicleStateSubscriber::new(Arc::new(comms.clone())).await.unwrap();
    let subscriber_options = SubscribeOptions::builder()
        .vm_name(comms.context.get_self_fqin().get_sdv_vm_name().to_string())
        .build()
        .unwrap();
    let mut subscriber = bundle
        .create_observer(
            subscriber::Variant::<sdv_vpm_api::vehicle::VehicleStateChange>::UNIQUE,
            &subscriber_options,
        )
        .await
        .unwrap();
    while let Some(Ok(vehicle_state_changes)) = subscriber.next().await {
        for vehicle_state_change in vehicle_state_changes {
            println!("Received vehicle state {vehicle_state_change:?}")
        }
    }
}

fn create_context() -> ContextRef {
    let fqin = ServiceFqin::builder()
        .sdv_vm_name("vm")
        .sdv_package_name("com.android.sdv.vpm.vehicle.client.subscriber")
        .service_bundle_name("VehicleStateSubscriber")
        .service_instance_name("default")
        .build()
        .unwrap();

    ContextRef::create(fqin)
}
