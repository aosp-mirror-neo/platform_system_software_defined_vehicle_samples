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
//! SDV CommStack Client Application
use clap::{Args, Parser, Subcommand};
use futures::StreamExt;
use log::{error, info};
use sdv_comms::ContextRef;
use sdv_comms::dt::{InstantReader, Publisher, Subscriber, SubscriberOptions, SubscriberStream};
use sdv_comms::id::{ServiceFqin, UnitIdentifier};
use sdv_comms::sd::{
    PublisherUnitMetadata, ServiceDiscoveryManager, ServiceUnitChangeEvent, UnitMetadata,
    UnitNameDiscoveryArgs, UnitRegistrationArgs, UnitType,
};
use sdv_status_rs::{SdvResult, SdvStatus, SdvStatusCode, derive};
use serde::Serialize;
use std::process;
use std::str::FromStr;
use std::thread;
use std::time::{Duration, Instant};
use tokio::time::timeout;
use tracing::{info_span, instrument};
use zerocopy::FromBytes;

const MESSAGE_HEADER: u32 = 0xFEEDC0DE;
const SDV_PACKAGE_NAME: &str = "google.sdv.comms";
const SERVICE_BUNDLE_NAME: &str = "CommsClientApp";
const SERVICE_UNIT_TYPE: &str = "CommsClientAppUnit";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PubSubType {
    Topic,
    ServiceUnit,
}

fn result_to_json(result: &SdvResult<String>) -> String {
    match result {
        Ok(output) => format!("{{\"Status\":\"Ok\",\"Result\":{output}}}"),
        Err(e) => format!("{{\"Status\":\"Error\",\"Message\":\"{e}\"}}"),
    }
}

async fn create_publisher(
    ctx: ContextRef,
    unit_name: &str,
    unit_type_suffix: &str,
    message_size: u32,
    topic: Option<&str>,
) -> SdvResult<Publisher> {
    let unit_type = make_unit_type(SDV_PACKAGE_NAME, SERVICE_BUNDLE_NAME, unit_type_suffix)?;
    let mut unit_registration_args = UnitRegistrationArgs::new();
    unit_registration_args.set_unit_type(&unit_type);
    unit_registration_args.set_unit_name(unit_name);

    let mut publisher_metadata = PublisherUnitMetadata::new();
    publisher_metadata.set_message_size(message_size);
    publisher_metadata.set_message_count(2);

    if let Some(t) = topic {
        publisher_metadata.set_topic(t);
    }

    unit_registration_args.set_unit_metadata(&UnitMetadata::Publisher(publisher_metadata));
    Publisher::create(ctx, unit_registration_args).await
}

async fn discover_and_subscribe(
    ctx: ContextRef,
    remote_unit_name: &str,
) -> SdvResult<SubscriberStream> {
    let name_args = UnitNameDiscoveryArgs::new_builder()
        .set_sdv_package_name(SDV_PACKAGE_NAME)
        .set_service_bundle_name(SERVICE_BUNDLE_NAME)
        .set_service_unit_name(remote_unit_name.to_string())
        .build()
        .map_err(derive!(SdvStatusCode::Internal, "UnitNameDiscoveryArgs::build() failed!"))?;

    let mut event_stream = ServiceDiscoveryManager::new(ctx)
        .subscribe_service_unit_change_by_name(&name_args)
        .await
        .map_err(derive!(SdvStatusCode::Internal, "Failed to subscribe for unit registration!"))?;

    // Wait for publication to be available to subscribe
    let event = timeout(Duration::from_millis(10000), event_stream.next()).await.map_err(
        derive!(SdvStatusCode::DeadlineExceeded, "Timed out waiting for registration event!"),
    )?;

    let sud = match event {
        Some(ServiceUnitChangeEvent::Registered(sud)) => sud,
        _ => {
            return Err(SdvStatus::with_message(
                SdvStatusCode::Internal,
                "Received unexpected ServiceUnitChangeEvent!",
            ));
        }
    };

    let options = SubscriberOptions { fetch_last_message: false };
    SubscriberStream::create(ctx, &sud.get_unit_identifier(), Duration::ZERO, options)
        .await
        .map_err(derive!(SdvStatusCode::Internal, "SubscriberStream::create() failed!"))
}

async fn discover_and_subscribe_by_topic(
    ctx: ContextRef,
    unit_type_suffix: &str,
    topic: &str,
) -> SdvResult<SubscriberStream> {
    let unit_type = make_unit_type(SDV_PACKAGE_NAME, SERVICE_BUNDLE_NAME, unit_type_suffix)?;
    let mut event_stream = ServiceDiscoveryManager::new(ctx)
        .subscribe_service_unit_change_by_topic(&unit_type, topic)
        .await
        .map_err(derive!(
            SdvStatusCode::Internal,
            "Failed to subscribe for topic change listener!"
        ))?;

    // Wait for topic publication to be available
    let event = timeout(Duration::from_secs(30), event_stream.next()).await.map_err(derive!(
        SdvStatusCode::DeadlineExceeded,
        "Timed out waiting for topic registration event!"
    ))?;

    let sud = match event {
        Some(ServiceUnitChangeEvent::Registered(sud)) => sud,
        _ => {
            return Err(SdvStatus::with_message(
                SdvStatusCode::Internal,
                "Received unexpected ServiceUnitChangeEvent!",
            ));
        }
    };

    let options = SubscriberOptions { fetch_last_message: false };
    SubscriberStream::create(ctx, &sud.get_unit_identifier(), Duration::ZERO, options)
        .await
        .map_err(derive!(SdvStatusCode::Internal, "SubscriberStream::create() failed!"))
}

/// SDV CommStack Client App
#[derive(Parser, Debug)]
#[command(version = "0.1", about = "SDV CommStack Client App", long_about = None)]
struct App {
    #[command(subcommand)]
    cmd: Commands,
}

#[derive(Subcommand, Debug, Clone)]
enum Commands {
    /// Displays a list of available publications
    Discover(DiscoverArgs),
    /// Creates a new publication and writes messages into it
    Publish(PublishArgs),
    /// Subscribe and read messages from the specified publication
    Subscribe(SubscribeArgs),
    /// Subscribe and read messages from all the publications of the specified untit type
    SubscribeMpub(SubscribeMpubArgs),
    /// Retrieves the last message in the specified publication
    GetLastMessage(GetLastMessageArgs),
    /// Runs local performance test
    LocalPerfTest(LocalPerfTestArgs),
    /// Runs ping-pong performance test [Not implemented]
    PingPongClient(PingPongClientArgs),
    /// Runs ping-pong server [Not implemented]
    PingPongServer(PingPongServerArgs),
}

#[derive(Debug, Args, Clone)]
struct DiscoverArgs {
    /// Package Name to look for
    #[arg(short, long)]
    package_name: String,

    /// Bundle Name to look for
    #[arg(short, long)]
    bundle_name: String,

    /// Service Unit Type name to look for
    #[arg(short, long, default_value = "")]
    service_unit_type: String,

    /// VM Name to look for (only used for name lookups)
    #[arg(short, long, default_value = "")]
    vm_name: String,

    /// Service Unit Name to look for
    #[arg(short, long, default_value = "")]
    service_unit_name: String,
}

#[derive(Debug, Args, Clone)]
struct PublishArgs {
    /// Instance Name
    #[arg(short, long)]
    instance_name: String,

    /// Publisher's Package Name
    #[arg(short, long, default_value_t = SDV_PACKAGE_NAME.to_string())]
    package_name: String,

    /// Publisher's Bundle Name
    #[arg(short, long, default_value_t = SERVICE_BUNDLE_NAME.to_string())]
    bundle_name: String,

    /// Publisher's Service Unit Type
    #[arg(short, long, default_value_t = SERVICE_UNIT_TYPE.to_string())]
    service_unit_type: String,

    /// Publisher's Service Unit Name
    #[arg(short, long)]
    service_unit_name: String,

    /// Publication's message size in bytes
    #[arg(short, long, default_value_t = 16)]
    message_size: u32,

    /// Publication's queue size in messages
    #[arg(short, long, default_value_t = 32)]
    queue_size: u32,

    /// The number of messages to publish. Must be multiple of bundle_messages
    #[arg(short, long, default_value_t = 50)]
    quantity: u32,

    /// The number of messages per bundle
    #[arg(short, long, default_value_t = 1)]
    bundle_messages: u32,

    /// Interval between messages in microseconds
    #[arg(short, long)]
    interval_usec: Option<u32>,

    /// Interval between messages in milliseconds (Depteceated. Use interval_usec instead)
    #[arg(short, long, default_value_t = 500)]
    interval_msec: u32,

    /// Warm up delay in seconds before the first message is published
    #[arg(short, long)]
    warm_up_delay_sec: Option<u32>,

    /// Cool down delay in seconds after the last message is published
    #[arg(short, long)]
    cool_down_delay_sec: Option<u32>,
}

#[derive(Debug, Args, Clone)]
struct SubscribeArgs {
    /// Instance Name
    #[arg(short, long)]
    instance_name: String,

    /// Publisher's Package Name
    #[arg(short, long, default_value_t = SDV_PACKAGE_NAME.to_string())]
    package_name: String,

    /// Publisher's Bundle Name
    #[arg(short, long, default_value_t = SERVICE_BUNDLE_NAME.to_string())]
    bundle_name: String,

    /// Publisher's Service Unit Name
    #[arg(short, long)]
    service_unit_name: String,

    /// The number of messages to read
    #[arg(short, long, default_value_t = 10)]
    quantity: u32,

    /// Fetch last message
    #[arg(short, long, default_value_t = false)]
    fetch_last_message: bool,
}

#[derive(Debug, Args, Clone)]
struct SubscribeMpubArgs {
    /// Instance Name
    #[arg(short, long)]
    instance_name: String,

    /// Publisher's Package Name
    #[arg(short, long, default_value_t = SDV_PACKAGE_NAME.to_string())]
    package_name: String,

    /// Publisher's Bundle Name
    #[arg(short, long, default_value_t = SERVICE_BUNDLE_NAME.to_string())]
    bundle_name: String,

    /// UnitType to subscribe
    #[arg(short, long)]
    service_unit_type: String,

    /// The number of messages to read
    #[arg(short, long, default_value_t = 10)]
    quantity: u32,

    /// Duration in seconds (0 = infinite)
    #[arg(short, long, default_value_t = 0)]
    duration_sec: u32,

    /// Fetch last message
    #[arg(short, long, default_value_t = false)]
    fetch_last_message: bool,
}

#[derive(Debug, Args, Clone)]
struct GetLastMessageArgs {
    /// Instance Name
    #[arg(short, long)]
    instance_name: String,

    /// Publisher's Package Name
    #[arg(short, long, default_value_t = SDV_PACKAGE_NAME.to_string())]
    package_name: String,

    /// Publisher's Bundle Name
    #[arg(short, long, default_value_t = SERVICE_BUNDLE_NAME.to_string())]
    bundle_name: String,

    /// Publisher's Service Unit Name
    #[arg(short, long)]
    service_unit_name: String,
}

#[derive(Debug, Args, Clone)]
struct LocalPerfTestArgs {
    /// Publication's message size in bytes
    #[arg(short, long, default_value_t = 16)]
    message_size: u32,

    /// The number of messages to publish
    #[arg(short, long, default_value_t = 50)]
    quantity: u32,

    /// Interval between messages in milliseconds
    #[arg(short, long, default_value_t = 500)]
    interval_msec: u32,

    /// Validate received message
    #[arg(short, long, default_value_t = false)]
    validate: bool,
}

#[derive(Debug, Args, Clone)]
struct PingPongClientArgs {
    /// Instance Name
    #[arg(short, long)]
    instance_name: String,

    /// Publisher's Service Unit Name
    #[arg(short, long)]
    service_unit_name: String,

    /// Publication's message size in bytes
    #[arg(short, long, default_value_t = 16)]
    message_size: u32,

    /// The number of messages to publish
    #[arg(short, long, default_value_t = 50)]
    quantity: u32,

    /// Interval between messages in milliseconds
    #[arg(short, long, default_value_t = 500)]
    interval_msec: u32,

    /// Optional Topic name to use instead of direct unit-based ping-pong
    #[arg(long, default_value = "")]
    topic: String,
}

#[derive(Debug, Args, Clone)]
struct PingPongServerArgs {
    /// Instance Name
    #[arg(short, long)]
    instance_name: String,

    /// Publisher's Service Unit Name
    #[arg(short, long)]
    service_unit_name: String,

    /// Optional Topic name to use instead of direct unit-based ping-pong
    #[arg(long, default_value = "")]
    topic: String,

    /// Optional number of messages to process before exiting (needed for topic mode)
    #[arg(short, long)]
    quantity: Option<u32>,
}

#[derive(Serialize, Default)]
struct ServiceEntry {
    fqin: String,
    unit_name: String,
    sid: u64,
}

#[derive(Serialize, Default)]
struct DiscoverResult {
    duration_msec: u32,
    services: Vec<ServiceEntry>,
}

#[derive(Serialize, Default)]
struct PublishResult {
    publisher_fqin: String,
    duration_msec: u32,
    messages_written: u32,
}

#[derive(Serialize, Default)]
struct SubscribeResult {
    duration_msec: u32,
    messages_read: u32,
    messages_missed: u32,
    messages_corrupted: u32,
    messages_out_of_order: u32,
    first_message: u32,
}

#[derive(Serialize, Default)]
struct GetLastMessageResult {
    duration_msec: u32,
    message_size: u32,
    message: Vec<u8>,
}

#[derive(Serialize, Default)]
struct LocalPerfTestResult {
    total_duration_msec: u64,
    total_messages: u64,
    total_bytes: u64,
    avg_read_write_msg_nsec: u64,
    avg_read_write_mbps: u64,
}

#[derive(Serialize, Default)]
struct PingPongClientResult {
    total_duration_msec: u32,
    message_size: u32,
    messages_processed: u32,
    min_round_trip_time_usec: u64,
    max_round_trip_time_usec: u64,
    avg_round_trip_time_usec: u64,
    total_round_trip_time_usec: u64,
    total_transmitted_bytes: u64,
}

#[derive(Serialize, Default)]
struct PingPongServerResult {
    total_duration_msec: u32,
    messages_processed: u32,
}

fn make_unit_type(
    package_name: &str,
    bundle_name: &str,
    unit_type_suffix: &str,
) -> SdvResult<UnitType> {
    let unit_type_str = format!("{package_name}.{bundle_name}#{unit_type_suffix}");
    UnitType::from_str(&unit_type_str).map_err(derive!(
        SdvStatusCode::Internal,
        format!("Unable to make a UnitType from string {}", &unit_type_str)
    ))
}

fn generate_default_unit_type() -> SdvResult<UnitType> {
    make_unit_type(SDV_PACKAGE_NAME, SERVICE_BUNDLE_NAME, SERVICE_UNIT_TYPE)
}

fn make_service_fqin(
    package_name: &str,
    bundle_name: &str,
    instance_name: &str,
) -> SdvResult<ServiceFqin> {
    let fqin_str = format!("vm-name:{package_name}.{bundle_name}/{instance_name}");
    ServiceFqin::from_str(&fqin_str).map_err(derive!(
        SdvStatusCode::Internal,
        format!("Unable to make a service FQIN from string {}", &fqin_str)
    ))
}

fn generate_default_fqin() -> SdvResult<ServiceFqin> {
    make_service_fqin(
        SDV_PACKAGE_NAME,
        SERVICE_BUNDLE_NAME,
        &format!("instance{}", process::id()).to_string(),
    )
}

fn prepare_message(message_id: u32, message: &mut [u8], only_header: bool) {
    assert!(message.len() > 8 && message.len().is_multiple_of(4));
    let message_u32 = <[u32]>::mut_from_bytes(message).unwrap();
    message_u32[0] = MESSAGE_HEADER;
    if !only_header {
        let mut counter = message_id;
        for it in message_u32.iter_mut().skip(1) {
            *it = counter;
            counter += 1;
        }
    }
}

#[allow(dead_code)]
fn validate_message(message: &[u8], only_header: bool) -> SdvResult<u32> {
    assert!(message.len() > 8 && message.len().is_multiple_of(4));
    let message_u32 = <[u32]>::ref_from_bytes(message).unwrap();
    if message_u32[0] != MESSAGE_HEADER {
        return Err(SdvStatus::with_message(
            SdvStatusCode::Internal,
            format!(
                "Invalid message header! Expected 0x{:08X}, found 0x{:08X}.",
                MESSAGE_HEADER, message_u32[0],
            ),
        ));
    }

    if only_header {
        return Ok(0);
    }

    let message_id = message_u32[1];
    let mut counter = message_id;
    for it in message_u32.iter().skip(1) {
        if *it != counter {
            return Err(SdvStatus::with_message(
                SdvStatusCode::Internal,
                format!(
                    "Invalid message body! Expected 0x{:08X}, found 0x{:08X} at index {}.",
                    counter,
                    *it,
                    counter - message_id
                ),
            ));
        }
        counter += 1;
    }
    Ok(message_id)
}

async fn do_discover(args: &DiscoverArgs) -> SdvResult<String> {
    let start_time = Instant::now();
    let fqin = make_service_fqin(SDV_PACKAGE_NAME, SERVICE_BUNDLE_NAME, "discover")?;
    let ctx = ContextRef::create(fqin);

    let mut result = DiscoverResult::default();

    let suds = if !args.service_unit_type.is_empty() {
        let unit_type =
            make_unit_type(&args.package_name, &args.bundle_name, &args.service_unit_type)?;

        ServiceDiscoveryManager::new(ctx).list_units_by_type(&unit_type).collect::<Vec<_>>().await
    } else {
        let name_args = UnitNameDiscoveryArgs::new_builder()
            .set_sdv_vm_name(&args.vm_name)
            .set_sdv_package_name(&args.package_name)
            .set_service_bundle_name(&args.bundle_name)
            .set_service_unit_name(args.service_unit_name.clone())
            .build()
            .map_err(derive!(SdvStatusCode::Internal, "UnitNameDiscoveryArgs::build() failed!"))?;

        ServiceDiscoveryManager::new(ctx).list_units_by_name(&name_args).collect::<Vec<_>>().await
    };

    for sud in suds {
        result.services.push(ServiceEntry {
            fqin: sud.get_service_bundle_identity().get_fqin().to_string(),
            unit_name: sud.get_unit_identifier().get_unit_name().to_string(),
            sid: sud.get_unit_identifier().get_sid(),
        });
    }

    result.duration_msec = start_time.elapsed().as_millis() as u32;
    serde_json::to_string(&result)
        .map_err(derive!(SdvStatusCode::Internal, "serde_json::to_string() failed!"))
}

#[instrument]
async fn do_publish(args: &PublishArgs) -> SdvResult<String> {
    if args.message_size < 8 {
        return Err(SdvStatus::with_message(
            SdvStatusCode::InvalidArgument,
            "The message size must be at least 8 bytes long",
        ));
    }

    if !args.message_size.is_multiple_of(4) {
        return Err(SdvStatus::with_message(
            SdvStatusCode::InvalidArgument,
            "The message size must be divisible by 4",
        ));
    }

    if args.bundle_messages < 1 || args.bundle_messages > args.queue_size {
        return Err(SdvStatus::with_message(
            SdvStatusCode::InvalidArgument,
            "The number of messages in a bundle can't be less than 1 or more than queue size",
        ));
    }

    if !args.quantity.is_multiple_of(args.bundle_messages) {
        return Err(SdvStatus::with_message(
            SdvStatusCode::InvalidArgument,
            "The total number of published messages `--quantity` must be multiple of the number of messages in a single bundle `--bundle-messages`",
        ));
    }

    let start_time = Instant::now();

    let fqin = make_service_fqin(&args.package_name, &args.bundle_name, &args.instance_name)?;
    let ctx = ContextRef::create(fqin);

    let unit_type = make_unit_type(&args.package_name, &args.bundle_name, &args.service_unit_type)?;

    let mut unit_registration_args = UnitRegistrationArgs::new();
    unit_registration_args.set_unit_type(&unit_type);
    unit_registration_args.set_unit_name(&args.service_unit_name);
    let mut publisher_metadata = PublisherUnitMetadata::new();
    publisher_metadata.set_message_size(args.message_size);
    publisher_metadata.set_message_count(args.queue_size);
    unit_registration_args.set_unit_metadata(&UnitMetadata::Publisher(publisher_metadata));
    let create_publisher_span = info_span!("publisher::create").entered();
    let publisher = Publisher::create(ctx, unit_registration_args).await?;
    create_publisher_span.exit();

    let mut result =
        PublishResult { publisher_fqin: ctx.get_self_fqin().to_string(), ..Default::default() };

    let mut pub_buff = vec![0x00_u8; (args.message_size * args.bundle_messages) as usize];

    // warm up delay
    if let Some(warm_up_delay_sec) = args.warm_up_delay_sec {
        info!("Warming up for {warm_up_delay_sec} seconds.");
        thread::sleep(Duration::from_secs(warm_up_delay_sec as u64));
    }

    // The interval_msec argument is retained for backward compatibility. If interval_usec is
    // specified, it overrides the value of interval_msec.
    let sleep_duration_usec = args.interval_usec.unwrap_or(args.interval_msec * 1000);

    info!(
        "Starting to publish {} messages to {} with {} usec interval.",
        args.quantity, args.service_unit_name, sleep_duration_usec
    );

    let sleep_duration = Duration::from_micros(sleep_duration_usec as u64);

    for counter in 0..(args.quantity / args.bundle_messages) {
        thread::sleep(sleep_duration);
        for msg_idx in 0..args.bundle_messages {
            let msg_offset = (msg_idx * args.message_size) as usize;
            let msg_size = args.message_size as usize;
            prepare_message(
                counter * args.bundle_messages + msg_idx,
                &mut pub_buff[msg_offset..(msg_offset + msg_size)],
                false,
            );
        }
        let span = info_span!("publisher::write_messages").entered();
        let written = publisher
            .write_messages(&pub_buff)
            .map_err(derive!(SdvStatusCode::Internal, "publisher.write_messages() failed!"))?;
        span.exit();
        if written != args.bundle_messages {
            return Err(SdvStatus::with_message(
                SdvStatusCode::Internal,
                format!(
                    "publisher.write_messages() returns {}, expected {}.",
                    written, args.bundle_messages
                ),
            ));
        }
        result.messages_written += args.bundle_messages;
    }
    result.duration_msec = start_time.elapsed().as_millis() as u32;
    info!("Finished publishing to {}.", args.service_unit_name);
    // Cooling down
    if let Some(cool_down_delay_sec) = args.cool_down_delay_sec {
        info!("Cooling down for {cool_down_delay_sec} seconds.");
        thread::sleep(Duration::from_secs(cool_down_delay_sec as u64));
    }

    serde_json::to_string(&result)
        .map_err(derive!(SdvStatusCode::Internal, "serde_json::to_string() failed!"))
}

#[instrument]
async fn do_subscribe(args: &SubscribeArgs) -> SdvResult<String> {
    let start_time = Instant::now();
    let fqin = make_service_fqin(&args.package_name, &args.bundle_name, &args.instance_name)?;
    let ctx = ContextRef::create(fqin);

    let name_args = UnitNameDiscoveryArgs::new_builder()
        .set_sdv_package_name(&args.package_name)
        .set_service_bundle_name(&args.bundle_name)
        .set_service_unit_name(args.service_unit_name.clone())
        .build()
        .map_err(derive!(SdvStatusCode::Internal, "UnitNameDiscoveryArgs::build() failed!"))?;

    let suds =
        ServiceDiscoveryManager::new(ctx).list_units_by_name(&name_args).collect::<Vec<_>>().await;

    if suds.is_empty() {
        return Err(SdvStatus::with_message(
            SdvStatusCode::Internal,
            "Unable to find any publication",
        ));
    } else if suds.len() > 1 {
        return Err(SdvStatus::with_message(
            SdvStatusCode::Internal,
            "Found more than one publication",
        ));
    }

    let mut result = SubscribeResult::default();
    let unit_id = suds[0].get_unit_identifier();

    // Subscribe to the publication
    let options = SubscriberOptions { fetch_last_message: args.fetch_last_message };
    let create_subscriber_span = info_span!("subscriber::create").entered();
    let mut subscriber = SubscriberStream::create(ctx, &unit_id, Duration::ZERO, options)
        .await
        .map_err(derive!(SdvStatusCode::Internal, "Subscriber::create() failed!"))?;
    create_subscriber_span.exit();

    let message_size = subscriber.get_publisher_unit_metadata().get_message_size() as usize;
    let mut last_message_id_opt: Option<u32> = None;

    info!("Subscribed and waiting for {} messages from {:?}.", args.quantity, unit_id);

    while let Some(parcel) = subscriber.next().await {
        let buffer = match parcel {
            Ok((_count, buffer)) => buffer,
            Err(err) => {
                error!("SubscriberStream.next() got error {}", err);
                if err.status_code() == SdvStatusCode::DataLoss {
                    // Data loss is recoverable and we just skip it
                    continue;
                } else {
                    error!("Unrecoverable error {}; terminating.", err);
                    // All other errors aren't recoverable
                    break;
                    //continue;
                }
            }
        };

        // It's legit for stream to trigger next() with an empty buffer. Just skip it
        if buffer.is_empty() {
            info!("Subscriber got empty buffer; ignoring.");
            continue;
        }

        if (buffer.len() % message_size) != 0 {
            return Err(SdvStatus::with_message(
                SdvStatusCode::Internal,
                format!(
                    "SubscriberStream returns a buffer with a size ({} bytes) that isn't aligned to the message size ({} bytes)",
                    buffer.len(),
                    message_size
                ),
            ));
        }

        for slice_start in (0..buffer.len()).step_by(message_size) {
            let message_span =
                info_span!("subscriber::message", id = result.messages_read).entered();
            let message_slice = &buffer[slice_start..(slice_start + message_size)];
            match validate_message(message_slice, false) {
                Ok(message_id) => {
                    if let Some(last_message_id) = last_message_id_opt {
                        if message_id <= last_message_id {
                            error!(
                                "Messages must be received in sequence! Received {} after {}.",
                                message_id, last_message_id
                            );
                            result.messages_out_of_order += 1;
                            continue;
                        }
                        let delta = message_id - last_message_id;
                        if delta > 1 {
                            result.messages_missed += delta - 1;
                        }
                    } else {
                        // First uncorrupted message
                        result.first_message = message_id;
                    }
                    last_message_id_opt = Some(message_id);
                }
                Err(e) => {
                    error!("Received a corrupted message! {:?}", e);
                    result.messages_corrupted += 1;
                }
            }
            result.messages_read += 1;
            message_span.exit();
            if result.messages_read >= args.quantity {
                break;
            }
        }
        if result.messages_read >= args.quantity {
            break;
        }
    }

    result.duration_msec = start_time.elapsed().as_millis() as u32;
    serde_json::to_string(&result)
        .map_err(derive!(SdvStatusCode::Internal, "serde_json::to_string() failed!"))
}

#[instrument]
async fn do_subscribe_mpub(args: &SubscribeMpubArgs) -> SdvResult<String> {
    let start_time = Instant::now();
    let fqin = make_service_fqin(&args.package_name, &args.bundle_name, &args.instance_name)?;
    let ctx = ContextRef::create(fqin);
    let mut result = SubscribeResult::default();

    let unit_type = make_unit_type(&args.package_name, &args.bundle_name, &args.service_unit_type)?;

    // Subscribe to the unit type
    let options = SubscriberOptions { fetch_last_message: args.fetch_last_message };
    let create_subscriber_span = info_span!("SubscriberStream::create_for_multipub").entered();
    let mut subscriber =
        SubscriberStream::create_for_multipub(ctx, &unit_type, Duration::ZERO, options)
            .await
            .map_err(derive!(
                SdvStatusCode::Internal,
                "SubscriberStream::create_for_multipub() failed!"
            ))?;
    create_subscriber_span.exit();

    let message_size = subscriber.get_publisher_unit_metadata().get_message_size() as usize;
    let mut last_message_id_opt: Option<u32> = None;

    info!(
        "Subscribed and waiting for {} messages from publications with unit type {:?}.",
        args.quantity, unit_type
    );

    let duration = if args.duration_sec == 0 {
        Duration::MAX
    } else {
        Duration::from_secs(args.duration_sec.into())
    };
    let mut timeout = duration;
    loop {
        // Use tokio::select! to poll both stream->next() and sleep(timeout) branches
        tokio::select! {
            next_res = subscriber.next() => {
                let Some(parcel) = next_res else {
                    continue;
                };
                let buffer = match parcel {
                    Ok((_count, buffer)) => buffer,
                    Err(err) => {
                        error!("SubscriberStream.next() got error {err}; terminating!");
                        break;
                    }
                };

                // It's legit for stream to trigger next() with an empty buffer. Just skip it
                if buffer.is_empty() {
                    info!("Subscriber got empty buffer; ignoring.");
                    continue;
                }

                if (buffer.len() % message_size) != 0 {
                    return Err(SdvStatus::with_message(
                        SdvStatusCode::Internal,
                        format!("SubscriberStream returns a buffer with a size ({} bytes) that isn't aligned to the message size ({} bytes)",buffer.len(), message_size),
                    ));
                }

                for slice_start in (0..buffer.len()).step_by(message_size) {
                    let message_span =
                        info_span!("subscriber::message", id = result.messages_read).entered();
                    let message_slice = &buffer[slice_start..(slice_start + message_size)];
                    if let Ok(message_id) = validate_message(message_slice, false) {
                        if last_message_id_opt.is_none() {
                            // First uncorrupted message
                            result.first_message = message_id;
                        }
                        last_message_id_opt = Some(message_id);
                    } else {
                        result.messages_corrupted += 1;
                    }
                    result.messages_read += 1;
                    message_span.exit();
                    if result.messages_read >= args.quantity {
                        break;
                    }
                }
                if result.messages_read >= args.quantity {
                    break;
                }

                let elapsed = start_time.elapsed();
                if  elapsed >= duration {
                    break;
                } else {
                    timeout = duration - elapsed;
                }
            },
            _ = tokio::time::sleep(timeout) => {
                break;
            }
        }
    }

    info!(
        "Read {}/{} messages from publications with unit type {:?}.",
        result.messages_read, args.quantity, unit_type
    );

    result.duration_msec = start_time.elapsed().as_millis() as u32;
    serde_json::to_string(&result)
        .map_err(derive!(SdvStatusCode::Internal, "serde_json::to_string() failed!"))
}

#[instrument]
async fn do_get_last_message(args: &GetLastMessageArgs) -> SdvResult<String> {
    let start_time = Instant::now();
    let fqin = make_service_fqin(&args.package_name, &args.bundle_name, &args.instance_name)?;
    let ctx = ContextRef::create(fqin);

    let name_args = UnitNameDiscoveryArgs::new_builder()
        .set_sdv_package_name(&args.package_name)
        .set_service_bundle_name(&args.bundle_name)
        .set_service_unit_name(args.service_unit_name.clone())
        .build()
        .map_err(derive!(SdvStatusCode::Internal, "UnitNameDiscoveryArgs::build() failed!"))?;

    let suds =
        ServiceDiscoveryManager::new(ctx).list_units_by_name(&name_args).collect::<Vec<_>>().await;

    if suds.is_empty() {
        return Err(SdvStatus::with_message(
            SdvStatusCode::Internal,
            "Unable to find any publication",
        ));
    } else if suds.len() > 1 {
        return Err(SdvStatus::with_message(
            SdvStatusCode::Internal,
            "Found more than one publication",
        ));
    }

    let mut result = GetLastMessageResult::default();
    let unit_id = suds[0].get_unit_identifier();
    // Fetch the last message and check its size
    let span = info_span!("get_last_message").entered();
    result.message = InstantReader::get_last_message(ctx, &unit_id)
        .await
        .map_err(derive!(SdvStatusCode::Internal, "InstantReader::get_last_message() failed!"))?;
    span.exit();
    result.message_size = result.message.len() as u32;

    result.duration_msec = start_time.elapsed().as_millis() as u32;
    serde_json::to_string(&result)
        .map_err(derive!(SdvStatusCode::Internal, "serde_json::to_string() failed!"))
}

async fn do_local_perf_test(args: &LocalPerfTestArgs) -> SdvResult<String> {
    if args.quantity < 8 {
        return Err(SdvStatus::with_message(
            SdvStatusCode::InvalidArgument,
            "The message quantity must be at least 8",
        ));
    }

    if args.message_size < 8 {
        return Err(SdvStatus::with_message(
            SdvStatusCode::InvalidArgument,
            "The message size must be at least 8 bytes long",
        ));
    }

    if !args.message_size.is_multiple_of(4) {
        return Err(SdvStatus::with_message(
            SdvStatusCode::InvalidArgument,
            "The message size must be divisible by 4",
        ));
    }

    let fqin = generate_default_fqin()?;
    let ctx = ContextRef::create(fqin.clone());

    let unit_name = "testunit".to_string();
    let unit_type = generate_default_unit_type()?;

    let mut unit_registration_args = UnitRegistrationArgs::new();
    unit_registration_args.set_unit_type(&unit_type);
    unit_registration_args.set_unit_name(&unit_name);
    let mut publisher_metadata = PublisherUnitMetadata::new();
    publisher_metadata.set_message_size(args.message_size);
    // message queue is always 2 elements
    publisher_metadata.set_message_count(2);
    unit_registration_args.set_unit_metadata(&UnitMetadata::Publisher(publisher_metadata));
    let publisher = Publisher::create(ctx, unit_registration_args).await?;

    let pub_buff = vec![0xBA_u8; args.message_size as usize];
    let mut sub_buff = vec![0x00_u8; args.message_size as usize];

    // Subscribe to the publication
    let subscriber_options = SubscriberOptions { fetch_last_message: false };
    let unit_id = UnitIdentifier::new(ctx.get_self_identity(), unit_name);
    let subscriber = Subscriber::create(ctx, &unit_id, subscriber_options)
        .await
        .map_err(derive!(SdvStatusCode::Internal, "Subscriber::create() failed!"))?;

    let start_time = Instant::now();
    let mut result = LocalPerfTestResult::default();

    for _ in 0..args.quantity {
        let written = publisher
            .write_messages(&pub_buff)
            .map_err(derive!(SdvStatusCode::Internal, "publisher.write_messages() failed!"))?;
        if written != 1 {
            return Err(SdvStatus::with_message(
                SdvStatusCode::Internal,
                format!("publisher.write_messages() returns {written}, expected 1."),
            ));
        }
        let read = subscriber.read_messages(&mut sub_buff)?;
        if read != 1 {
            return Err(SdvStatus::with_message(
                SdvStatusCode::Internal,
                format!("subscriber.read_messages() returns {read}, expected 1."),
            ));
        }

        if args.validate && pub_buff != sub_buff {
            return Err(SdvStatus::with_message(
                SdvStatusCode::Internal,
                format!(
                    "subscriber.read_messages() returns corrupted message: [{:02x}, {:02x}, ...].",
                    sub_buff[0], sub_buff[1]
                ),
            ));
        }
    }

    result.total_messages = args.quantity.into();
    result.total_bytes = result.total_messages * args.message_size as u64;
    let total_duration_nsec = start_time.elapsed().as_nanos();
    if total_duration_nsec == 0 {
        return Err(SdvStatus::with_message(
            SdvStatusCode::Internal,
            "Total duration is 0 nanoseconds, cannot compute the average read/write speed.",
        ));
    }
    result.total_duration_msec = (total_duration_nsec / 1_000_000u128) as u64;
    result.avg_read_write_msg_nsec = (total_duration_nsec / (result.total_messages as u128)) as u64;
    result.avg_read_write_mbps =
        (((result.total_bytes as u128 * 1_000_000_000u128) / total_duration_nsec) >> 20) as u64;

    serde_json::to_string(&result)
        .map_err(derive!(SdvStatusCode::Internal, "serde_json::to_string() failed!"))
}

async fn do_ping_pong_client(args: &PingPongClientArgs) -> SdvResult<String> {
    let pub_sub_type =
        if args.topic.is_empty() { PubSubType::ServiceUnit } else { PubSubType::Topic };

    let fqin = make_service_fqin(SDV_PACKAGE_NAME, SERVICE_BUNDLE_NAME, &args.instance_name)?;
    let ctx = ContextRef::create(fqin);
    let client_unit_name = args.service_unit_name.clone();
    let server_unit_name = client_unit_name.clone() + "-server";

    let client_start_time = Instant::now();

    // Create a client publication (for sending Ping packets)
    let request_topic =
        if pub_sub_type == PubSubType::Topic { Some(format!("{}-ping", args.topic)) } else { None };

    // Create a client publication (for sending Ping packets)
    let ping_publisher = create_publisher(
        ctx,
        &client_unit_name,
        "CommsClientAppPingUnit",
        args.message_size,
        request_topic.as_deref(),
    )
    .await?;

    // Create a service listener or directly subscribe to topic
    let mut pong_subscriber = match pub_sub_type {
        PubSubType::Topic => {
            discover_and_subscribe_by_topic(
                ctx,
                "CommsClientAppPongUnit",
                &format!("{}-pong", args.topic),
            )
            .await?
        }
        PubSubType::ServiceUnit => discover_and_subscribe(ctx, &server_unit_name).await?,
    };

    let mut result = PingPongClientResult {
        message_size: args.message_size,
        min_round_trip_time_usec: u64::MAX,
        ..Default::default()
    };
    let mut ping_buff = vec![0xBA_u8; args.message_size as usize];
    for counter in 0..args.quantity {
        // prepare and write one message
        prepare_message(counter, &mut ping_buff, true);
        let start_time = Instant::now();
        let written = ping_publisher
            .write_messages(&ping_buff)
            .map_err(derive!(SdvStatusCode::Internal, "publisher.write_messages() failed!"))?;
        if written != 1 {
            return Err(SdvStatus::with_message(
                SdvStatusCode::Internal,
                format!("publisher.write_messages() returns {written}, expected 1."),
            ));
        }

        // wait for pong message from the server
        if let Some(Ok((messages_read, data))) = pong_subscriber.next().await {
            let duration_usec: u64 = start_time.elapsed().as_micros().try_into().unwrap();
            if messages_read != 1 {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::Internal,
                    format!("SubscriberStream returns {messages_read} messages. Expected 1!"),
                ));
            }
            let _ = validate_message(&data, true)?;
            result.total_round_trip_time_usec += duration_usec;
            if result.min_round_trip_time_usec > duration_usec {
                result.min_round_trip_time_usec = duration_usec;
            }
            if result.max_round_trip_time_usec < duration_usec {
                result.max_round_trip_time_usec = duration_usec;
            }
            result.messages_processed += 1;
        } else {
            return Err(SdvStatus::with_message(
                SdvStatusCode::Internal,
                "SubscriberStream returns error!",
            ));
        }
    }

    result.total_transmitted_bytes = result.messages_processed as u64 * result.message_size as u64;
    result.avg_round_trip_time_usec =
        result.total_round_trip_time_usec / result.messages_processed as u64;
    result.total_duration_msec = client_start_time.elapsed().as_millis().try_into().unwrap();
    serde_json::to_string(&result)
        .map_err(derive!(SdvStatusCode::Internal, "serde_json::to_string() failed!"))
}

async fn do_ping_pong_server(args: &PingPongServerArgs) -> SdvResult<String> {
    let pub_sub_type =
        if args.topic.is_empty() { PubSubType::ServiceUnit } else { PubSubType::Topic };

    let fqin = make_service_fqin(SDV_PACKAGE_NAME, SERVICE_BUNDLE_NAME, &args.instance_name)?;
    let ctx = ContextRef::create(fqin);
    let client_unit_name = args.service_unit_name.clone();
    let server_unit_name = client_unit_name.clone() + "-server";

    let server_start_time = Instant::now();

    let (mut ping_subscriber, pong_publisher) = match pub_sub_type {
        PubSubType::Topic => {
            let request_topic = format!("{}-ping", args.topic);
            let subscriber =
                discover_and_subscribe_by_topic(ctx, "CommsClientAppPingUnit", &request_topic)
                    .await?;

            let message_size = subscriber.get_publisher_unit_metadata().get_message_size();
            if message_size == 0 {
                return Err(SdvStatus::with_message(
                    SdvStatusCode::FailedPrecondition,
                    "Client is registered but message size is 0!",
                ));
            }

            // Create the server publication eagerly
            let response_topic = format!("{}-pong", args.topic);
            let publisher = create_publisher(
                ctx,
                &server_unit_name,
                "CommsClientAppPongUnit",
                message_size,
                Some(&response_topic),
            )
            .await?;

            (subscriber, publisher)
        }
        PubSubType::ServiceUnit => {
            let ping_subscriber = discover_and_subscribe(ctx, &client_unit_name).await?;
            let message_size = ping_subscriber.get_publisher_unit_metadata().get_message_size();

            // Create a server publication (for sending Pong packets)
            let pong_publisher = create_publisher(
                ctx,
                &server_unit_name,
                "CommsClientAppPongUnit",
                message_size,
                None,
            )
            .await?;

            (ping_subscriber, pong_publisher)
        }
    };

    let mut result = PingPongServerResult::default();
    while let Some(parcel) = ping_subscriber.next().await {
        let Ok((messages_read, data)) = parcel else {
            break;
        };
        if messages_read != 1 {
            return Err(SdvStatus::with_message(
                SdvStatusCode::Internal,
                format!("SubscriberStream returns {messages_read} messages. Expected 1!"),
            ));
        }

        let written = pong_publisher
            .write_messages(&data)
            .map_err(derive!(SdvStatusCode::Internal, "publisher.write_messages() failed!"))?;
        if written != 1 {
            return Err(SdvStatus::with_message(
                SdvStatusCode::Internal,
                format!("publisher.write_messages() returns {written}, expected 1."),
            ));
        }
        result.messages_processed += 1;
    }

    result.total_duration_msec = server_start_time.elapsed().as_millis().try_into().unwrap();
    serde_json::to_string(&result)
        .map_err(derive!(SdvStatusCode::Internal, "serde_json::to_string() failed!"))
}

#[tokio::main]
async fn main() {
    binder::ProcessState::start_thread_pool();
    sdv_tracing::init_tracing();
    info!("args: {:?}", std::env::args());
    let args = App::parse();

    let result = match args.cmd {
        Commands::Discover(discover_args) => do_discover(&discover_args).await,
        Commands::Publish(publish_args) => do_publish(&publish_args).await,
        Commands::Subscribe(subscribe_args) => do_subscribe(&subscribe_args).await,
        Commands::SubscribeMpub(subscribe_mpub_args) => {
            do_subscribe_mpub(&subscribe_mpub_args).await
        }
        Commands::GetLastMessage(get_last_message_args) => {
            do_get_last_message(&get_last_message_args).await
        }
        Commands::LocalPerfTest(local_perf_test_args) => {
            do_local_perf_test(&local_perf_test_args).await
        }
        Commands::PingPongClient(ping_pong_client_args) => {
            do_ping_pong_client(&ping_pong_client_args).await
        }
        Commands::PingPongServer(ping_pong_server_args) => {
            do_ping_pong_server(&ping_pong_server_args).await
        }
    };

    println!("{}", result_to_json(&result));
}
