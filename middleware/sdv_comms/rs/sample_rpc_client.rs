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

//! Sample SDV RPC client code

use futures::stream::StreamExt;
use log::info;
use sdv_comms::ContextRef;
use sdv_comms::id::ServiceFqin;
use sdv_comms::rpc::{Client, ClientOptions};
use sdv_comms::sd::ServiceDiscoveryManager;
use sdv_comms::sd::ServiceUnitDefinition;
use sdv_comms::sd::UnitNameDiscoveryArgs;
use sdv_status_rs::SdvResult;
use std::str::FromStr;
use std::time::Duration;
use tracing::info_span;

static CLIENT_FQIN_STR: &str = "vm-cdc:com.android.sdv.samples.rpc.Client/default";

static SERVER_FQIN_STR: &str = "vm-cdc:com.android.sdv.samples.rpc.Server/default";
static SERVER_UNIT_NAME: &str = "unitname";

// Sets up the RPC Client
async fn create_client(ctx: ContextRef, server_fqin: &ServiceFqin) -> SdvResult<Client> {
    let name_args = UnitNameDiscoveryArgs::new_builder()
        .set_sdv_package_name(server_fqin.get_sdv_package_name().to_string())
        .set_service_bundle_name(server_fqin.get_service_bundle_name().to_string())
        .set_service_unit_name(SERVER_UNIT_NAME.to_string())
        .build()
        .expect("UnitNameDiscoveryArgs build() failed");

    let mut discovery_result: Vec<ServiceUnitDefinition> = Vec::new();
    for attempt in 0..3 {
        discovery_result =
            ServiceDiscoveryManager::new(ctx).list_units_by_name(&name_args).collect().await;
        if !discovery_result.is_empty() {
            break;
        }
        if attempt < 2 {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    assert_eq!(
        discovery_result.len(),
        1,
        "Unexpected service discovery result. Server must be started before client"
    );
    let server_identifier = discovery_result[0].get_unit_identifier();

    let _ = info_span!("Create Client Span").entered();
    Client::create(ctx, server_identifier, &ClientOptions::default()).await
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    sdv_tracing::init_tracing();
    sdv_log::init_logger("sdv_sample_rpc_client")?;

    // This will be obtained from Service Lifecycle functions.
    let client_fqin = ServiceFqin::from_str(CLIENT_FQIN_STR).expect("Valid ServiceFqin");
    let ctx: ContextRef = ContextRef::create(client_fqin);

    // Sets up the RPC Client.
    let server_fqin = ServiceFqin::from_str(SERVER_FQIN_STR).expect("Expect valid ServerFqin");
    let client = create_client(ctx, &server_fqin).await?;

    // Calls RPC method.
    let response = client.unary_call("echo", b"hello_world").await?;
    let response_str = std::str::from_utf8(&response)?;

    info!("Received response: {response_str}");
    println!("Received response: {response_str}");

    Ok(())
}
