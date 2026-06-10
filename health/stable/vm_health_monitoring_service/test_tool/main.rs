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
//! Lightweight vm health report subscriber. Used for performance testing

use sdv_comms::ContextRef;
use sdv_comms::id::ServiceFqin;
use vm_health_monitoring::monitor_vm_health;

const LOG_TAG: &str = "vm_health_sub";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    println!("[HM TEST TOOL] Starting main...");
    binder::ProcessState::start_thread_pool();
    sdv_comms::wait_for_agents()?;
    sdv_tracing::init_tracing();
    sdv_log::init_logger(LOG_TAG)?;

    let fqin = ServiceFqin::builder()
        .sdv_vm_name("ignored")
        .sdv_package_name("com.android.sdv.sample.oem.health.monitoring")
        .service_bundle_name("VmHMBundle")
        .service_instance_name("test-tool")
        .build()
        .unwrap();
    let ctx = ContextRef::create(fqin);

    println!("[HM TEST TOOL] Calling monitor_vm_health...");
    let mut tasks = monitor_vm_health(ctx)?;

    // We use JoinSet::join_next() in a loop instead of JoinSet::join_all() to enable fail-fast behavior.
    // If any task returns an error or panics, we want to immediately print the error,
    // shutdown the remaining tasks, and exit.
    while let Some(res) = tasks.join_next().await {
        match res {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                eprintln!("[HM TEST TOOL] Coordinator task failed with error: {:?}", e);
                tasks.shutdown().await;
                return Err(e);
            }
            Err(e) => {
                eprintln!("[HM TEST TOOL] Coordinator task panicked: {:?}", e);
                tasks.shutdown().await;
                return Err(anyhow::anyhow!(e));
            }
        }
    }
    Ok(())
}
