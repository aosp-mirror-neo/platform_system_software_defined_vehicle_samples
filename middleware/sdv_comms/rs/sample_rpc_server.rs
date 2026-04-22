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

//! Sample SDV RPC server code

use lazy_static::lazy_static;
//use log::info;
use sdv_comms::ContextRef;
use sdv_comms::id::ServiceFqin;
use sdv_comms::rpc::{Server, ServerOptions, UnaryRpcMethod};
use sdv_comms::sd::ServerUnitMetadata;
use sdv_comms::sd::UnitMetadata;
use sdv_comms::sd::UnitRegistrationArgs;
use sdv_comms::sd::UnitType;
use sdv_status_rs::SdvResult;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;

static UNIT_TYPE_STR: &str = "com.android.sdv.samples.SampleBundleRpc1#EchoService";
static SERVER_FQIN_STR: &str = "vm-cdc:com.android.sdv.samples.rpc.Server/default";
static SERVER_UNIT_NAME: &str = "unitname";

lazy_static! {
    static ref UNIT_TYPE: UnitType =
        UnitType::from_str(UNIT_TYPE_STR).expect("Expect Valid UnitType");
}

// Sets up the RPC Server
async fn create_server(ctx: ContextRef) -> SdvResult<Server> {
    let mut unit_registration_args = UnitRegistrationArgs::new();
    {
        let mut server_unit_metadata = ServerUnitMetadata::new();
        server_unit_metadata.set_version(1);

        unit_registration_args.set_unit_name(SERVER_UNIT_NAME);
        unit_registration_args.set_unit_type(&UNIT_TYPE);
        unit_registration_args.set_unit_metadata(&UnitMetadata::Server(server_unit_metadata));
    }
    let method: UnaryRpcMethod = Arc::new(|caller_fqin, x: &[u8]| {
        log::info!("Processing request from client: {caller_fqin}");
        let response = x.to_vec();
        Box::pin(async move { Ok(response) })
    });

    let methods_map: HashMap<String, UnaryRpcMethod> =
        HashMap::from([("echo".to_string(), method)]);
    let server =
        Server::create(ctx, unit_registration_args, methods_map, &ServerOptions::default()).await?;
    Ok(server)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    sdv_log::init_logger("sdv_sample_rpc_server")?;

    // This will be obtained from Service Lifecycle functions.
    let fqin = ServiceFqin::from_str(SERVER_FQIN_STR).expect("Valid ServiceFqin");
    let ctx: ContextRef = ContextRef::create(fqin.clone());

    // Sets up the RPC Server.
    let _server = create_server(ctx).await?;

    println!("Press ENTER to exit...");
    std::io::stdin().read_line(&mut String::new()).unwrap();

    Ok(())
}
