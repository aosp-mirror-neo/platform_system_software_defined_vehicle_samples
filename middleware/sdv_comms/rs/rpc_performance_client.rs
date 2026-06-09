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

//! SDV RPC client code for performance measurement
use futures::stream::StreamExt;
use sdv_comms::ContextRef;
use sdv_comms::id::ServiceFqin;
use sdv_comms::rpc::{Client, ClientOptions};
use sdv_comms::sd::ServiceDiscoveryManager;
use sdv_comms::sd::ServiceUnitDefinition;
use sdv_comms::sd::UnitNameDiscoveryArgs;
use sdv_status_rs::SdvResult;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use clap::{Parser, ValueEnum};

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
    for i in 0..5 {
        discovery_result =
            ServiceDiscoveryManager::new(ctx).list_units_by_name(&name_args).collect().await;
        if discovery_result.len() == 1 {
            break;
        }
        if i < 4 {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    assert_eq!(
        discovery_result.len(),
        1,
        "Unexpected service discovery result. Server must be started before client"
    );
    let server_identifier = discovery_result[0].get_unit_identifier();

    Client::create(ctx, server_identifier, &ClientOptions::default()).await
}

#[derive(Debug, Clone, ValueEnum)]
enum Task {
    Throughput,
    Latency,
}

#[derive(Parser, Debug)]
#[command(version = "0.1", about = "RPC Performance Test", long_about = None)]
struct Cli {
    /// The performance test type to run.
    task: Task,

    /// The size of the payload (in bytes) to use for RPC calls.
    #[arg(short, long, default_value_t = 0)]
    payload_size: usize,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    sdv_tracing::init_tracing();
    sdv_log::init_logger("rpc_performance_client")?;

    let args = Cli::parse();

    println!("{:?} test selected.", args.task);
    println!("Payload size set to {} bytes.", args.payload_size);

    let payload = vec![b'A'; args.payload_size];

    let client_fqin = ServiceFqin::from_str(CLIENT_FQIN_STR).expect("Valid ServiceFqin");
    let ctx: ContextRef = ContextRef::create(client_fqin);
    let server_fqin = ServiceFqin::from_str(SERVER_FQIN_STR).expect("Expect valid ServerFqin");

    match args.task {
        Task::Throughput => measure_throughput(ctx, &server_fqin, &payload).await?,
        Task::Latency => measure_latency(ctx, &server_fqin, &payload).await?,
    }

    Ok(())
}

// Measures the average round trip of a request/response without
// significant load of a server.
async fn measure_latency(
    ctx: ContextRef,
    server_fqin: &ServiceFqin,
    payload: &[u8],
) -> anyhow::Result<()> {
    println!("Measuring latency with payload size: {} bytes...", payload.len());

    let num_iterations: u32 = 1000;

    let client = create_client(ctx, server_fqin).await?;

    let start = Instant::now();
    for _ in 0..num_iterations {
        let _response = client.unary_call("echo", payload).await?;
    }
    let elapsed = start.elapsed();

    let avg_latency = elapsed / num_iterations;
    println!("Average latency over {} iterations: {:?}", num_iterations, avg_latency);

    let latency_in_micros: u128 = avg_latency.as_micros();
    println!("RPC performance test result: latency (microseconds) is {}", latency_in_micros);
    log::info!("RPC performance test result: latency (microseconds) is {}", latency_in_micros);

    Ok(())
}

// Measures maximal number of requests that can be processed per second.
async fn measure_throughput(
    ctx: ContextRef,
    server_fqin: &ServiceFqin,
    payload: &[u8],
) -> anyhow::Result<()> {
    println!("Measuring throughput with payload size: {} bytes...", payload.len());
    let num_threads: u32 = 100;
    let duration = Duration::from_secs(5);

    let start = Instant::now();
    let request_count = Arc::new(AtomicU32::new(0));
    let mut handles = vec![];

    let payload = Arc::new(payload.to_vec());

    for _ in 0..num_threads {
        let local_server_fqin = server_fqin.clone();
        let local_request_count = request_count.clone();
        let local_payload = payload.clone();

        let handle = tokio::spawn(async move {
            let local_client = create_client(ctx, &local_server_fqin).await.unwrap();
            while start.elapsed() < duration {
                let _response = local_client.unary_call("echo", &local_payload).await.unwrap();
                local_request_count.fetch_add(1, Ordering::Relaxed);
            }
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.await.unwrap();
    }

    let total_requests = request_count.load(Ordering::Relaxed);

    println!("Completed {} requests in {:?}.", total_requests, duration);
    log::info!("Completed {} requests in {:?}.", total_requests, duration);

    let throughput = (total_requests as f64 / duration.as_secs_f64()).round() as u32;
    println!("RPC performance test result: throughput (req/s) is {}", throughput);
    log::info!("RPC performance test result: throughput (req/s) is {}", throughput);

    Ok(())
}
