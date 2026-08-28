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

use sdv::mw::SdvComms;
use sdv::mw::clientlib::{ClientDescriptor, PublisherDescriptor};
use sdv::status::SdvResult;

const MESSAGE_COUNT: u32 = 100;
pub(crate) static MAX_DT_MESSAGE_LENGTH: usize = 2048;

pub struct GenericRpcClient {
    transport: Box<dyn sdv::mw::ClientTransport>,
}

impl sdv::mw::RpcClient for GenericRpcClient {
    const DEFAULT_UNIT_NAME: &'static str = "generic-rpc-client";
    fn new(transport: Box<dyn sdv::mw::ClientTransport>) -> Self {
        Self { transport }
    }
}

impl GenericRpcClient {
    pub async fn call_method(&self, method: &str, request: &[u8]) -> SdvResult<Vec<u8>> {
        self.transport.call_method(method, request).await
    }
}

pub async fn create_lock_command_publisher(
    comms: &SdvComms,
) -> SdvResult<sdv::mw::Publisher<someip_messages_catalog::lock_command::LockCommand>> {
    use sdv::mw::clientlib::create_publisher;

    let desc = PublisherDescriptor::<someip_messages_catalog::lock_command::LockCommand>::new(
        "cloud-lock-command",
    )
    .with_message("com.android.sdv.sample.LockCommand")
    .with_capacity(MESSAGE_COUNT)
    .with_max_message_size(MAX_DT_MESSAGE_LENGTH as u32)
    .with_service_unit_name("com-android-sdv-sample-cloud-lock-command");

    create_publisher(comms, &desc).await
}

pub async fn create_recharge_command_publisher(
    comms: &SdvComms,
) -> SdvResult<sdv::mw::Publisher<protobuf::well_known_types::wrappers::BytesValue>> {
    use sdv::mw::clientlib::create_publisher;

    let desc = PublisherDescriptor::<protobuf::well_known_types::wrappers::BytesValue>::new(
        "recharge-command",
    )
    .with_message("com.android.sdv.sample.RechargeCommand")
    .with_capacity(MESSAGE_COUNT)
    .with_max_message_size(MAX_DT_MESSAGE_LENGTH as u32)
    .with_service_unit_name("com-android-sdv-sample-recharge-command");

    create_publisher(comms, &desc).await
}

pub async fn create_rpc_client(comms: &SdvComms) -> SdvResult<GenericRpcClient> {
    use sdv::mw::ClientOptions;
    use sdv::mw::clientlib::create_rpc_client;

    let descriptor = ClientDescriptor::<GenericRpcClient>::new(
        "com-android-sdv-sample-telemetry-campaign-management",
    )
    .with_service("com.android.sdv.sample.TelemetryCampaignManagement");

    create_rpc_client(comms, &descriptor, ClientOptions::default()).await
}
