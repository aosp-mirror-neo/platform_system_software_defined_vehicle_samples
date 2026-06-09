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
//! Sample for sending custom mode updates with an RPC client.
//! Should be executed with root privileges.

use com_android_sdv_orchestrator_custom_state_service_rpc::Client;
use protobuf::MessageField;
use protobuf::well_known_types::timestamp::Timestamp;
use sdv_comms::ContextRef;
use sdv_comms::id::ServiceFqin;
use sdv_mw_rs_com_android_sdv_sample_lifecycle_lifecycle_cpp_sample_service_bundle::LifecycleCppSampleServiceBundle;
use sdv_mw_rs_comms::ClientOptions;
use sdv_mw_rs_comms::RpcClient;
use sdv_mw_rs_comms::UnitName;
use sdv_mw_rs_sdv_comms::SdvComms;
use sdv_orch_api_stable::local_custom_modes::SetCustomStateRequest;
use sdv_status_rs::SdvResult;
use std::env;
use std::sync::Arc;

fn create_context() -> SdvResult<ContextRef> {
    // We randomize the instance with a timestamp to prevent the tests being run in CI/CD
    // more than one time and getting a ContextRef already exists error.
    let random_instance = format!("i-{}", Timestamp::now().nanos);
    let fqin = ServiceFqin::builder()
        .sdv_vm_name("vm")
        .sdv_package_name("com.android.sdv.sample.lifecycle")
        .service_bundle_name("LifecycleCppSampleServiceBundle")
        .service_instance_name(random_instance)
        .build()?;

    Ok(ContextRef::create(fqin))
}

async fn create_client(comms: SdvComms) -> SdvResult<Client> {
    let client = LifecycleCppSampleServiceBundle::new(Arc::new(comms.clone())).await?;
    client
        .create_rpc_client::<Client>(
            UnitName::builder()
                .vm_name(comms.context.get_self_fqin().get_sdv_vm_name())
                .package_name("com.android.sdv.orchestrator")
                .bundle_name("OrchestratorServiceBundle")
                .service_unit_name(Client::DEFAULT_UNIT_NAME)
                .build()?,
            ClientOptions::default(),
        )
        .await
}

/// Sample can be run by either providing the arguments for the custom mode and its value from command line or
/// it can also be set afterwards. It supports setting multiple custom mode values, not only one.
///
/// # Examples
///
/// Use case 1:
/// ```
/// adb root && adb shell
/// # orch_custom_mode_sample CHARGING ON
/// ```
///
/// Use case 2:
/// ```
/// adb root && adb shell
/// # orch_custom_mode_sample
/// CHARGING ON
/// ```
///
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    println!("Creating RPC client...");

    let context_ref = create_context()?;
    let comms = SdvComms { context: context_ref };
    let rpc_client = create_client(comms).await?;
    let client = Arc::new(rpc_client);
    if let Some((mode, value)) = parse_cli_input() {
        send_custom_update(mode, value, client.clone()).await;
    }
    loop {
        if let Some((mode, value)) = parse_user_input() {
            send_custom_update(mode, value, client.clone()).await;
        }
    }
}

async fn send_custom_update(mode: String, value: String, client: Arc<Client>) {
    println!("Sending custom state request to server...");
    let request = SetCustomStateRequest {
        mode,
        value,
        timestamp: MessageField::some(Timestamp::now()),
        ..Default::default()
    };
    let res = client.SetCustomState(&request).await;
    println!("Set custom mode result was: {res:?}");
}

fn parse_cli_input() -> Option<(String, String)> {
    let args: Vec<String> = env::args().collect::<Vec<String>>().split_off(1);
    if args.len() == 2 {
        return Some((args[0].trim().to_string(), args[1].trim().to_string()));
    } else if !args.is_empty() {
        println!("Error parsing custom mode name and value: invalid number of arguments provided.");
    }
    None
}

fn parse_user_input() -> Option<(String, String)> {
    println!("Enter custom mode and its value separated by a whitespace");
    let mut input = String::new();
    let res = std::io::stdin().read_line(&mut input);
    if let Err(err) = res {
        println!("Error reading from command line: {err:?}");
        return None;
    }
    let args: Vec<&str> = input.split_whitespace().collect();
    if args.len() == 2 {
        Some((args[0].trim().to_string(), args[1].trim().to_string()))
    } else {
        println!("Error parsing custom mode name and value: invalid number of arguments provided.");
        None
    }
}
