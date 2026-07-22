// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Data tunnel publisher using middleware.

use log::{info, warn};
use protobuf::Enum;
use rand::prelude::*;
use sdv::comms::{id::ServiceFqin, ContextRef};
use sdv::mw::clientlib;
use sdv::mw::SdvComms;
use sdv_gateway_dt_samples_proto::mirror::{mirror_position_adjust, MirrorPositionAdjust};
use sdv_gateway_dt_samples_proto::tire::{tire_pressure, TirePressure};
use sdv_log::init_logger;
use sdv_mw_rs_com_android_sdv_samples_gateway_dt_publisher::PublisherDescriptors;
use std::default::Default;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

const LOG_TAG: &str = "dt_mw_publisher";
const FQIN_STR: &str = "vm-cdc:com.android.sdv.samples.gateway.DtPublisher/default";

fn random_pick<T: Copy>(source: &[T]) -> T {
    source[rand::rng().random_range(0..source.len())]
}

fn generate_random_mirror_message() -> MirrorPositionAdjust {
    let mut rng = rand::rng();

    MirrorPositionAdjust {
        axis: random_pick(&mirror_position_adjust::Axis::VALUES[1..]).into(),
        intensity: rng.random_range(0.0f32..1.0f32),
        position: random_pick(mirror_position_adjust::Position::VALUES).into(),
        ..Default::default()
    }
}

fn generate_random_tire_message() -> TirePressure {
    let mut rng = rand::rng();

    TirePressure {
        pressure: rng.random_range(30..50),
        location: random_pick(&tire_pressure::Location::VALUES[1..]).into(),
        ..Default::default()
    }
}

#[tokio::main]
async fn main() {
    init_logger(LOG_TAG).unwrap();

    let fqin = ServiceFqin::from_str(FQIN_STR).unwrap();
    let context = ContextRef::create(fqin);
    let comms = Arc::new(SdvComms { context });

    info!("Creating TirePressure Publisher");
    let tire_publisher = clientlib::create_publisher(
        comms.as_ref(),
        PublisherDescriptors::<TirePressure>::TIRE_PRESSURE_INSTANCES_NATIVE_TEST_APP,
    )
    .await
    .unwrap();
    info!("TirePressure Publisher created!");

    info!("Creating MirrorPositionAdjust Publisher");
    let mirror_publisher = clientlib::create_publisher(
        comms.as_ref(),
        PublisherDescriptors::<MirrorPositionAdjust>::MIRROR_POSITION_ADJUST_INSTANCES_NATIVE_TEST_APP,
    )
    .await
    .unwrap();
    info!("MirrorPositionAdjust Publisher created!");

    loop {
        let tire_message = generate_random_tire_message();
        match tire_publisher.publish(&tire_message) {
            Ok(_) => info!("Published message: {tire_message:?}"),
            Err(e) => warn!("Something went wrong while publishing message: {e:?}"),
        };
        tokio::time::sleep(Duration::from_secs(3)).await;

        let mirror_message = generate_random_mirror_message();
        match mirror_publisher.publish(&mirror_message) {
            Ok(_) => info!("Published message: {mirror_message:?}"),
            Err(e) => warn!("Something went wrong while publishing message: {e:?}"),
        };
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}
