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

//! Shared library for VM health monitoring.
//!
//! This library provides the core logic for discovering VM health reporters,
//! subscribing to their health reports, and logging their health status.

use com_android_sdv_health_health_monitor_service_rpc::Client as HealthMonitorServiceClient;
use futures::StreamExt;
use health_api::health_monitor_service::{
    ListAllServiceBundlesRequest, ListCrashingServiceBundlesRequest,
    ListRecoveringServiceBundlesRequest, ListUnhealthyMonitoredServiceBundlesRequest,
};
use health_api::health_topic::VmHealth;
use log::{error, info};
use sdv_comms::{
    id::ServiceFqin,
    sd::{ServiceDiscoveryManager, ServiceUnitChangeEvent, UnitChangeEventStream, UnitType},
};
use sdv_mw_rs_comms::{
    ClientAttributes, ClientOptions, Communicate, RpcClient, SubscribeOptions, UnitName, UnitQuery,
};
use sdv_mw_rs_sdv_comms::SdvComms as SdvCommsImpl;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinSet;
use tracing::{Level, event};

/// RAII wrapper for subscription tasks that aborts them when dropped.
pub struct SubscriptionManager {
    /// Active subscription task handles.
    pub handles: HashMap<ServiceFqin, tokio::task::JoinHandle<()>>,
}

impl Drop for SubscriptionManager {
    fn drop(&mut self) {
        for handle in self.handles.values() {
            handle.abort();
        }
    }
}

/// Monitors VM health by discovering `VmHealth` publications and subscribing to them.
/// Also polls discovered HealthMonitor services via RPC for detailed status.
/// Spawns three coordinator tasks and returns a `JoinSet` managing them.
pub fn monitor_vm_health(
    context: sdv_comms::ContextRef,
) -> anyhow::Result<JoinSet<anyhow::Result<()>>> {
    info!("monitor_vm_health called.");
    let mut tasks = JoinSet::new();

    // Create the watch channel for sharing the active RPC clients map
    let (rpc_clients_tx, rpc_clients_rx) = tokio::sync::watch::channel(HashMap::new());

    // Task A: RPC Discovery Task
    tasks.spawn(async move { run_rpc_discovery(context, rpc_clients_tx).await });

    // Task B: RPC Polling Task
    tasks.spawn(async move { run_rpc_polling(rpc_clients_rx).await });

    // Task C: Subscription Discovery Task
    tasks.spawn(async move { run_subscription_discovery(context).await });

    Ok(tasks)
}

async fn run_rpc_discovery(
    context: sdv_comms::ContextRef,
    rpc_clients_tx: tokio::sync::watch::Sender<
        HashMap<ServiceFqin, Arc<HealthMonitorServiceClient>>,
    >,
) -> anyhow::Result<()> {
    info!("run_rpc_discovery started.");
    let sd = Arc::new(ServiceDiscoveryManager::new(context));
    let mut health_monitor_units_listeners = new_health_monitor_service_units_listener(sd).await?;

    while let Some(event) = health_monitor_units_listeners.next().await {
        match event {
            ServiceUnitChangeEvent::Registered(sud) => {
                let fqin = sud.get_service_bundle_identity().get_fqin().clone();
                info!("Service Unit Definition registered for RPC: {fqin}");
                match new_health_monitor_client(context, &fqin).await {
                    Ok(client) => {
                        rpc_clients_tx.send_modify(|map| {
                            map.insert(fqin, Arc::new(client));
                        });
                    }
                    Err(e) => {
                        error!("Failed to create health monitor client for {}: {:?}", fqin, e);
                    }
                }
            }
            ServiceUnitChangeEvent::Unregistered(sud) => {
                let fqin = sud.get_service_bundle_identity().get_fqin().clone();
                info!("Service Unit Definition unregistered for RPC: {fqin}");
                rpc_clients_tx.send_modify(|map| {
                    map.remove(&fqin);
                });
            }
            _ => {}
        }
    }
    info!("run_rpc_discovery stopped.");
    Ok(())
}

async fn run_rpc_polling(
    rpc_clients_rx: tokio::sync::watch::Receiver<
        HashMap<ServiceFqin, Arc<HealthMonitorServiceClient>>,
    >,
) -> anyhow::Result<()> {
    info!("run_rpc_polling started.");
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let clients = rpc_clients_rx.borrow().clone();
        check_vm_instances_health_status(&clients).await;
    }
}

async fn run_subscription_discovery(context: sdv_comms::ContextRef) -> anyhow::Result<()> {
    info!("run_subscription_discovery started.");
    let sd = Arc::new(ServiceDiscoveryManager::new(context));
    let mut pub_events_stream = sd
        .subscribe_service_unit_change_by_type(
            &UnitType::builder()
                .set_sdv_package_name("com.android.sdv.health")
                .set_unit_type_name("VmHealth")
                .build()?,
        )
        .await?;
    info!("Subscribed to VmHealth changes stream successfully.");

    let mut manager = SubscriptionManager { handles: HashMap::new() };

    while let Some(event) = pub_events_stream.next().await {
        match event {
            ServiceUnitChangeEvent::Registered(sud) => {
                let fqin = sud.get_service_bundle_identity().get_fqin().clone();
                let source_vm = fqin.get_sdv_vm_name().to_string();
                let unit_name = sud.get_unit_identifier().get_unit_name().to_string();

                if manager.handles.contains_key(&fqin) {
                    info!("Already monitoring VM health for {}, skipping registration", fqin);
                    continue;
                }

                info!("Registered VM health reporter: {} (unit: {})", fqin, &unit_name);

                let monitor_ctx = context;
                let fqin_clone = fqin.clone();
                let source_vm_clone = source_vm.clone();

                // Spawn the logging subscriber task globally
                let handle = tokio::spawn(async move {
                    let _ = subscribe_and_log(monitor_ctx, fqin_clone, unit_name, source_vm_clone)
                        .await;
                });

                manager.handles.insert(fqin, handle);
            }
            ServiceUnitChangeEvent::Unregistered(sud) => {
                let fqin = sud.get_service_bundle_identity().get_fqin().clone();
                info!("Unregistered VM health reporter: {}", fqin);
                if let Some(handle) = manager.handles.remove(&fqin) {
                    handle.abort();
                }
            }
            _ => {}
        }
    }
    info!("run_subscription_discovery stopped.");
    Ok(())
}

async fn subscribe_and_log(
    context: sdv_comms::ContextRef,
    fqin: ServiceFqin,
    unit_name: String,
    source_vm: String,
) -> anyhow::Result<()> {
    let comms = SdvCommsImpl { context };
    let publication = comms
        .find_publication(&UnitQuery::Name(
            UnitName::builder()
                .vm_name(fqin.get_sdv_vm_name())
                .package_name(fqin.get_sdv_package_name())
                .bundle_name(fqin.get_service_bundle_name())
                .service_unit_name(&unit_name)
                .build()?,
        ))
        .await?;

    #[allow(deprecated)]
    let byte_buffer_stream = publication.observe(&SubscribeOptions::default()).await?;
    let mut typed_stream = sdv_mw_rs_comms::observe::<VmHealth>(byte_buffer_stream);

    while let Some(messages_result) = typed_stream.next().await {
        match messages_result {
            Ok(reports) => {
                if reports.is_empty() {
                    continue;
                }
                // Log Perfetto event expected by E2E tests
                event!(
                    Level::INFO,
                    "{}:HM_PERF_TEST, DT_SUBSCRIBER: Received health report",
                    &source_vm
                );

                let display_status = if reports
                    .iter()
                    .all(|r| r.all_monitored_service_bundles_healthy && r.all_service_bundles_alive)
                {
                    "HEALTHY"
                } else {
                    "UNHEALTHY"
                };
                info!(
                    "Received VM health report of vm: {}, report = {:?}, (E2E_TEST_RELEVANT_LOG) VM is {}",
                    &source_vm, reports, display_status
                );
            }
            Err(e) => {
                error!("Error reading messages for VM {}: {:?}", &source_vm, e);
                break;
            }
        }
    }
    info!("Stopped monitoring VM health for {}", fqin);
    Ok(())
}

async fn new_health_monitor_service_units_listener(
    sd: Arc<ServiceDiscoveryManager>,
) -> anyhow::Result<UnitChangeEventStream> {
    let unit_type = UnitType::builder()
        .set_sdv_package_name("com.android.sdv.health")
        .set_service_bundle_name("HealthMonitorServiceBundle")
        .set_unit_type_name("VmHealth")
        .build()?;

    Ok(sd.subscribe_service_unit_change_by_type(&unit_type).await?)
}

async fn new_health_monitor_client(
    context: sdv_comms::ContextRef,
    fqin: &ServiceFqin,
) -> anyhow::Result<HealthMonitorServiceClient> {
    let unit_name = UnitName::builder()
        .package_name("com.android.sdv.health")
        .service_unit_name("health-monitor-service")
        .bundle_name("HealthMonitorServiceBundle")
        .vm_name(fqin.get_sdv_vm_name())
        .build()?;
    let client_attributes = ClientAttributes::builder()
        .server_name(unit_name)
        .client_options(ClientOptions::default())
        .build()?;

    let transport = SdvCommsImpl { context }.create_client_transport(&client_attributes).await?;
    Ok(HealthMonitorServiceClient::new(transport))
}

async fn check_vm_instances_health_status(
    health_monitor_instances: &HashMap<ServiceFqin, Arc<HealthMonitorServiceClient>>,
) {
    for (fqin, client) in health_monitor_instances {
        report_unhealthy_monitored_bundles(fqin, client).await;
        report_all_bundles(fqin, client).await;
        report_crashing_bundles(fqin, client).await;
        report_recovering_bundles(fqin, client).await;
    }
}

async fn report_unhealthy_monitored_bundles(
    fqin: &ServiceFqin,
    client: &HealthMonitorServiceClient,
) {
    let unhealthy_services = client
        .ListUnhealthyMonitoredServiceBundles(&ListUnhealthyMonitoredServiceBundlesRequest::new())
        .await;
    match unhealthy_services {
        Ok(services) => {
            let services_list = services.fqin;
            info!(
                "(E2E_TEST_RELEVANT_LOG) List of unhealthy services in VM {}: {:?}",
                fqin.get_sdv_vm_name(),
                services_list
            );
        }
        Err(e) => {
            error!("Failed to query unhealthy services for {}: {:?}", fqin, e);
        }
    }
}

async fn report_all_bundles(fqin: &ServiceFqin, client: &HealthMonitorServiceClient) {
    let all_services = client.ListAllServiceBundles(&ListAllServiceBundlesRequest::new()).await;
    match all_services {
        Ok(services) => {
            let services_list = services.fqin;
            info!(
                "(E2E_TEST_RELEVANT_LOG) List of all services in VM {}: {:?}",
                fqin.get_sdv_vm_name(),
                services_list
            );
        }
        Err(e) => {
            error!("Failed to query monitored services for {}: {:?}", fqin, e);
        }
    }
}

async fn report_crashing_bundles(fqin: &ServiceFqin, client: &HealthMonitorServiceClient) {
    let crashing_services =
        client.ListCrashingServiceBundles(&ListCrashingServiceBundlesRequest::new()).await;
    match crashing_services {
        Ok(services) => {
            let services_list = services.fqin;
            info!(
                "(E2E_TEST_RELEVANT_LOG) List of crashing services in VM {}: {:?}",
                fqin.get_sdv_vm_name(),
                services_list
            );
        }
        Err(e) => {
            error!("Failed to query crashing services for {}: {:?}", fqin, e);
        }
    }
}

async fn report_recovering_bundles(fqin: &ServiceFqin, client: &HealthMonitorServiceClient) {
    let recovering_services =
        client.ListRecoveringServiceBundles(&ListRecoveringServiceBundlesRequest::new()).await;
    match recovering_services {
        Ok(services) => {
            let services_list = services.fqin;
            info!(
                "(E2E_TEST_RELEVANT_LOG) List of recovering services in VM {}: {:?}",
                fqin.get_sdv_vm_name(),
                services_list
            );
        }
        Err(e) => {
            error!("Failed to query recovering services for {}: {:?}", fqin, e);
        }
    }
}
