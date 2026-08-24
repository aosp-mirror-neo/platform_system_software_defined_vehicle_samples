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

//! This is the crate which takes care of the communication between SDV side and NATS side.

mod cloud_demuxer;
mod sdv_connector;

use async_nats::ConnectOptions;
use cloud_demuxer::CloudDemuxer;
use cloud_demuxer::Sink;
use futures::StreamExt;
use log::{error, info};
use sdv::comms::ContextRef;
use sdv::comms::id::ServiceFqin;
use sdv::log::init_logger;
use sdv::mw::SdvComms;
use std::collections::HashMap;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::Mutex;

static LOG_TAG: &str = "cloud_agent";
const DEFAULT_NATS_ADDRESS: &str = "127.0.0.1:4223";

// ATTENTION: As the CloudAgent instantiates a publisher defined by VSIDL middleware,
// it's FQIN must match the Package and Service Bundle name exactly.
// This must not be changed unless the Service Bundle definition is changed accordingly.
static SERVICE_FQIN_STR: &str = "ignored:com.android.sdv.sample.cloud_agent.CloudAgent/default";

async fn connect_nats(nats_address: &str) -> Result<async_nats::Client, anyhow::Error> {
    let mut options = ConnectOptions::new();

    if let (Ok(user), Ok(pass)) = (std::env::var("NATS_USER"), std::env::var("NATS_PASSWORD")) {
        options = options.user_and_password(user, pass);
    } else if let Ok(token) = std::env::var("NATS_TOKEN") {
        options = options.token(token);
    }

    if let Ok(ca_path) = std::env::var("NATS_CA_CERT") {
        options = options.add_root_certificates(PathBuf::from(ca_path));
    }

    if let (Ok(cert), Ok(key)) =
        (std::env::var("NATS_CLIENT_CERT"), std::env::var("NATS_CLIENT_KEY"))
    {
        options = options.add_client_certificate(PathBuf::from(cert), PathBuf::from(key));
    }

    if nats_address.starts_with("tls://")
        || std::env::var("NATS_REQUIRE_TLS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    {
        options = options.require_tls(true);
    }

    info!("Connecting to NATS at {}", nats_address);
    let client = options.connect(nats_address).await?;
    Ok(client)
}

async fn setup_jetstream(client: &async_nats::Client, vin: &str) -> Result<(), anyhow::Error> {
    let jetstream = async_nats::jetstream::new(client.clone());

    let target_subject = "local.telemetry.".to_owned() + vin;

    let _stream = jetstream
        .get_or_create_stream(async_nats::jetstream::stream::Config {
            name: vin.to_string().to_uppercase(),
            max_messages: 10_000,
            subjects: vec![target_subject],
            ..Default::default()
        })
        .await?;

    Ok(())
}

#[tokio::main]
async fn main() {
    init_logger(LOG_TAG).unwrap();
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        panic!("Usage: sdv_cloud_agent <VIN> [NATS_URL]");
    }
    let vin = args[1].clone();
    let nats_address = if args.len() >= 3 {
        args[2].clone()
    } else {
        std::env::var("NATS_URL")
            .or_else(|_| std::env::var("NATS_ADDRESS"))
            .unwrap_or_else(|_| DEFAULT_NATS_ADDRESS.to_string())
    };

    let nats_client = connect_nats(&nats_address).await.expect("Could not connect to NATS");

    setup_jetstream(&nats_client, &vin).await.expect("Could not setup jetstream");

    let fqin = ServiceFqin::from_str(SERVICE_FQIN_STR).expect("Valid ServiceFqin");
    let ctx = ContextRef::create(fqin);
    let comms = SdvComms { context: ctx };

    let lock_command_publisher = sdv_connector::create_lock_command_publisher(&comms)
        .await
        .expect("Unable to create LockCommand publisher.");

    let recharge_command_publisher = sdv_connector::create_recharge_command_publisher(&comms)
        .await
        .expect("Unable to create RechargeCommand publisher.");

    let telemetry_command_client = match sdv_connector::create_rpc_client(&comms).await {
        Ok(client) => Some(Arc::new(client)),
        Err(err) => {
            error!("Unable to create RPC client for telemetry-client: {}", err);
            None
        }
    };

    let mut sinks = HashMap::from_iter([
        (
            String::from("remote-lock"),
            Sink::LockCommandPublisher { publisher: Arc::new(Mutex::new(lock_command_publisher)) },
        ),
        (
            String::from("charge"),
            Sink::RechargeCommandPublisher {
                publisher: Arc::new(Mutex::new(recharge_command_publisher)),
            },
        ),
    ]);

    if let Some(client) = telemetry_command_client {
        sinks.extend([
            (
                String::from("telemetry_add_metrics_config"),
                Sink::RpcClient {
                    client: Arc::clone(&client),
                    method: String::from("AddMetricsConfig"),
                },
            ),
            (
                String::from("telemetry_activate_metrics_config"),
                Sink::RpcClient {
                    client: Arc::clone(&client),
                    method: String::from("ActivateMetricsConfig"),
                },
            ),
            (
                String::from("telemetry_deactivate_metrics_config"),
                Sink::RpcClient {
                    client: Arc::clone(&client),
                    method: String::from("DeactivateMetricsConfig"),
                },
            ),
            (
                String::from("telemetry_remove_metrics_config"),
                Sink::RpcClient {
                    client: Arc::clone(&client),
                    method: String::from("RemoveMetricsConfig"),
                },
            ),
        ]);
    }

    // Demuxer will be created from a config.
    let cloud_demuxer = CloudDemuxer { sinks };

    let cloud_demuxer = Arc::new(cloud_demuxer);

    for subject in [
        format!("services.{}.remote-lock", &vin),
        format!("services.{}.charge", &vin),
        format!("services.{}.telemetry_add_metrics_config", &vin),
        format!("services.{}.telemetry_activate_metrics_config", &vin),
        format!("services.{}.telemetry_deactivate_metrics_config", &vin),
        format!("services.{}.telemetry_remove_metrics_config", &vin),
    ] {
        let client = nats_client.clone();
        let demuxer = Arc::clone(&cloud_demuxer);
        tokio::spawn(async move {
            info!("Subscribing to NATS subject: {}", subject);
            let mut subscription = client
                .subscribe(async_nats::Subject::from(subject))
                .await
                .expect("Failed to subscribe to subject");

            while let Some(message) = subscription.next().await {
                demuxer.dispatch(message.subject.as_str(), &message.payload).await;
                if let Some(reply_subject) = message.reply {
                    if let Err(e) = client.publish(reply_subject, "ok".into()).await {
                        error!("Could not publish reply: {}", e);
                    }
                }
            }
        });
    }

    // Keep the main function alive
    loop {
        tokio::time::sleep(tokio::time::Duration::from_secs(60)).await;
    }
}
