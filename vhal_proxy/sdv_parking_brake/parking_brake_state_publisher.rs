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

//! A sample data tunnel publisher that publishes information about a car's parking brake state.

mod data_generator;

use anyhow::{anyhow, Context};
use data_generator::ParkingBrakeStateGenerator;
use log::{error, info, trace};
use protobuf::Message;
use sdv_comms::dt::Publisher;
use sdv_comms::id::ServiceFqin;
use sdv_comms::sd::{PublisherUnitMetadata, UnitMetadata, UnitRegistrationArgs, UnitType};
use sdv_comms::ContextRef;
use sdv_status_rs::SdvResult;
use std::str::FromStr;
use std::time::Duration;
use tokio::time::sleep;

const LOG_TAG: &str = "SdvParkingBrakeStatePublisher";

const SERVICE_FQIN: &str =
    "sdv-vm:com.android.sdv.sample.vsidl_vhal_proxy_integration.ParkingBrakeStatePublisher/instance";
const UNIT_TYPE: &str = "com.android.sdv.sample.vsidl_vhal_proxy_integration.ParkingBrakeState";
const UNIT_NAME: &str = "sdv-sample-vhal-proxy-parking-brake-state";

const MESSAGE_COUNT: u32 = 8;
const MESSAGE_SIZE: u32 = 6;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // `wrapped_main` is used solely to make sure that any errors are logged via `error!` so that
    // they show up in logs.
    wrapped_main().await.inspect_err(|err| {
        error!("{err:?}");
    })
}

async fn create_sdv_publisher(
    ctx: ContextRef,
    unit_type: &UnitType,
    unit_name: &str,
) -> SdvResult<Publisher> {
    let mut unit_registration_args = UnitRegistrationArgs::new();
    let mut publisher_metadata = PublisherUnitMetadata::new();
    publisher_metadata.set_message_size(MESSAGE_SIZE);
    publisher_metadata.set_message_count(MESSAGE_COUNT);
    unit_registration_args.set_unit_type(unit_type);
    unit_registration_args.set_unit_name(unit_name);
    unit_registration_args.set_unit_metadata(&UnitMetadata::Publisher(publisher_metadata));

    Publisher::create(ctx, unit_registration_args).await
}

async fn wrapped_main() -> anyhow::Result<()> {
    assert!(
        logger::init(
            logger::Config::default()
                .with_tag_on_device(LOG_TAG)
                .with_max_level(log::LevelFilter::Trace)
        ),
        "Logger was already initialized."
    );

    let fqin = ServiceFqin::from_str(SERVICE_FQIN)
        .with_context(|| format!("Failed to parse FQIN '{SERVICE_FQIN}'."))?;
    let ctx = ContextRef::create(fqin);

    info!("Creating publisher");
    let unit_type = UnitType::from_str(UNIT_TYPE)
        .with_context(|| format!("Failed to parse unit type '{UNIT_TYPE}'"))?;
    let publisher = create_sdv_publisher(ctx, &unit_type, UNIT_NAME).await?;

    let mut data_generator = ParkingBrakeStateGenerator::new();
    loop {
        let message = data_generator.generate();

        let mut raw_message = Vec::<u8>::with_capacity(MESSAGE_SIZE.try_into().unwrap());
        // Prepend the message length to the serialized message, so that the reader knows how many
        // bytes to read.
        message
            .write_length_delimited_to_vec(&mut raw_message)
            .with_context(|| "Failed to serialize protobuf message.")?;
        if raw_message.len() > MESSAGE_SIZE.try_into().unwrap() {
            return Err(anyhow!(
                "Message is too long: {} bytes (max: {} bytes)",
                raw_message.len(),
                MESSAGE_SIZE
            ));
        }
        raw_message.resize(MESSAGE_SIZE.try_into().unwrap(), 0);
        match publisher.write_messages(&raw_message) {
            Ok(num_bytes) => trace!("Num bytes written to DT: {num_bytes}"),
            Err(err) => error!("Failed to write message to DT: {err:?}"),
        }
        sleep(Duration::from_millis(2000)).await;
    }
}
