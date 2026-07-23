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

//! SDV RPC server for SD sample

use anyhow::{Context, Result};
use futures::stream::Stream;
use lazy_static::lazy_static;
use rand::prelude::*;
use rand::SeedableRng;
use rochambeau::{Rochambeau, SINGLE_ACTION_METHOD_ID, STREAMING_ACTIONS_METHOD_ID};
use sdv_comms::id::ServiceFqin;
use sdv_comms::rpc::{RpcMethod, Server, ServerOptions};
use sdv_comms::sd::{ServerUnitMetadata, UnitMetadata, UnitRegistrationArgs, UnitType};
use sdv_comms::ContextRef;
use sdv_status_rs::{SdvStatus, SdvStatusCode};
use std::collections::HashMap;
use std::pin::Pin;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

static UNIT_NAME: &str = "rochambeau-player";
static UNIT_TYPE_STR: &str = "com.android.sdv.samples.RochambeauPlayer#Player";
static SERVICE_FQIN_STR: &str = "vm-cdc:com.android.sdv.samples.RochambeauPlayer/default";

lazy_static! {
    static ref UNIT_TYPE: UnitType = UnitType::from_str(UNIT_TYPE_STR).expect("Valid UnitType");
}

fn make_unit_registration_args() -> UnitRegistrationArgs {
    let mut server_unit_metadata = ServerUnitMetadata::new();
    server_unit_metadata.set_version(1);
    let mut unit_registration_args = UnitRegistrationArgs::new();
    unit_registration_args.set_unit_metadata(&UnitMetadata::Server(server_unit_metadata));
    unit_registration_args.set_unit_name(UNIT_NAME);
    unit_registration_args.set_unit_type(&UNIT_TYPE);
    unit_registration_args
}

async fn start_server() -> Result<Server> {
    println!("Rochambeau Rust server starting...");
    let fqin = ServiceFqin::from_str(SERVICE_FQIN_STR).context("Parsing FQIN")?;
    let ctx = ContextRef::create(fqin);
    let orig_rng = Arc::new(Mutex::new(rand::rngs::SmallRng::seed_from_u64(0)));

    let rng = orig_rng.clone();
    let get_player_action = RpcMethod::Unary(Arc::new(move |_, _| {
        let response: Vec<u8> = rng.lock().unwrap().random::<Rochambeau>().into();
        Box::pin(async move { Ok(response) })
    }));

    let rng = orig_rng.clone();
    let get_player_actions = RpcMethod::ServerStreaming(Arc::new(move |_, req| {
        Box::pin({
            let rng = rng.clone();
            let req = req.to_owned();
            async move {
                if req.len() != 1 {
                    return Err(SdvStatus::new(SdvStatusCode::InvalidArgument));
                }
                let num_actions = req[0];
                let actions = std::iter::repeat_with(move || {
                    let action: Vec<u8> = rng.lock().unwrap().random::<Rochambeau>().into();
                    Ok(action)
                });
                let response = tokio_stream::iter(actions.take(num_actions as usize));
                Ok(Box::pin(response)
                    as Pin<Box<dyn Stream<Item = Result<Vec<u8>, SdvStatus>> + Send>>)
            }
        })
    }));

    let methods_map = HashMap::from([
        (SINGLE_ACTION_METHOD_ID.to_string(), get_player_action),
        (STREAMING_ACTIONS_METHOD_ID.to_string(), get_player_actions),
    ]);
    let server = Server::create_with_generic_handlers(
        ctx,
        make_unit_registration_args(),
        methods_map,
        &ServerOptions::default(),
    )
    .await?;
    Ok(server)
}

async fn wait_for_enter_key() -> anyhow::Result<()> {
    tokio::task::spawn_blocking(|| {
        let mut buffer = String::new();
        std::io::stdin().read_line(&mut buffer).context("Failed to read line from stdin")
    })
    .await? // Propagates JoinError if the blocking task panics
    .context("Blocking read_line task failed")?; // Propagates error from read_line itself
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _server = start_server().await.context("Failed to start server")?;
    println!("Server started. Press Enter to exit...");
    wait_for_enter_key().await.context("Failed while waiting for user input")?;
    println!("Exiting.");
    Ok(())
}
