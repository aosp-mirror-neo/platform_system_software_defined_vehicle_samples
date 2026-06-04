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
//! Sample VM Health Monitor.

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
    sd::{
        ServiceDiscoveryManager, ServiceUnitChangeEvent, ServiceUnitDefinition,
        UnitChangeEventStream, UnitType,
    },
};
use sdv_lifecycle_client::register_service_bundle;
use sdv_mw_rs_comms::{
    ClientAttributes, ClientOptions, Communicate, RpcClient, SubscribeOptions, Subscriber,
    UnitName, UnitQuery,
};
use sdv_mw_rs_sdv_comms::SdvComms;
use sdv_status_rs::SdvResult;
use sdv_status_rs::SdvStatus;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

register_service_bundle!(VmHealthMonitoringServiceBundleRunner);

struct VmHealthMonitoringServiceBundleRunner {
    context: ContextRef,
    cancellation_token: Option<CancellationToken>,
    runtime: Option<tokio::runtime::Runtime>,
    thread_handle: Option<tokio::task::JoinHandle<anyhow::Result<()>>>,
}

struct HealthMonitorCommsChannel {
    pub client: HealthMonitorServiceClient,
    pub subscriber: Mutex<Box<Subscriber<VmHealth>>>,
}

impl VmHealthMonitoringServiceBundleRunner {
    async fn main(
        cancellation_token: CancellationToken,
        context: sdv_comms::ContextRef,
    ) -> anyhow::Result<()> {
        let mut health_monitor_instances: HashMap<ServiceFqin, Arc<HealthMonitorCommsChannel>> =
            HashMap::new();
        let sd = Arc::new(ServiceDiscoveryManager::new(context));
        let mut health_monitor_units_listeners: UnitChangeEventStream =
            Self::new_health_monitor_service_units_listener(sd.clone()).await?;

        loop {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(10)) => {
                    Self::check_vm_instances_health_status(&health_monitor_instances).await;
                },
                Some(event) = health_monitor_units_listeners.next() => {
                    match event {
                        ServiceUnitChangeEvent::Registered(sud) => {
                            info!("Service Unit Definition registered for {sud:?}");
                            let fqin = sud.get_service_bundle_identity().get_fqin().clone();

                            let channel =
                                Self::new_health_monitor_comms_channel(sd.clone(), context, &fqin)
                                    .await?;
                            health_monitor_instances.insert(fqin, Arc::new(channel));
                        }
                        ServiceUnitChangeEvent::Unregistered(sud) => {
                            info!("Service Unit Definition unregistered for {sud:?}");
                            let fqin = sud.get_service_bundle_identity().get_fqin().clone();

                            health_monitor_instances.remove(&fqin);
                        }
                        _ => {}
                    }
                },
                _ = cancellation_token.cancelled() => {
                    return Ok(());
                }
            }
        }
    }

    async fn check_vm_instances_health_status(
        health_monitor_instances: &HashMap<ServiceFqin, Arc<HealthMonitorCommsChannel>>,
    ) {
        for (fqin, comms) in health_monitor_instances {
            match comms
                .subscriber
                .lock()
                .unwrap_or_else(|poison_warn| poison_warn.into_inner())
                .read_next_messages(1)
            {
                Ok(message) => {
                    if !message.is_empty() {
                        if message[0].all_monitored_service_bundles_healthy {
                            info!("{fqin} reported: VM is HEALTHY");
                        } else {
                            info!("{fqin} reported: VM is UNHEALTHY");
                        }
                        if message[0].all_service_bundles_alive {
                            info!("{fqin} reported: All service bundles are ALIVE");
                        } else {
                            info!("{fqin} reported: Not all service bundles are ALIVE");
                        }
                    }
                }
                Err(err) => {
                    error!("Failed to read from DT: {err}")
                }
            };

            Self::report_unhealthy_monitored_bundles(fqin, comms).await;
            Self::report_all_bundles(fqin, comms).await;
            Self::report_crashing_bundles(fqin, comms).await;
            Self::report_recovering_bundles(fqin, comms).await;
        }
    }

    async fn report_unhealthy_monitored_bundles(
        fqin: &ServiceFqin,
        comms: &Arc<HealthMonitorCommsChannel>,
    ) {
        let unhealthy_services = comms
            .client
            .ListUnhealthyMonitoredServiceBundles(
                &ListUnhealthyMonitoredServiceBundlesRequest::new(),
            )
            .await;
        let Ok(unhealthy_services) = unhealthy_services else {
            error!("Failed to call health monitor agent");
            return;
        };
        info!(
            "List of unhealthy services in VM {}: {:?}",
            fqin.get_sdv_vm_name(),
            unhealthy_services.fqin
        );
    }

    async fn report_crashing_bundles(fqin: &ServiceFqin, comms: &Arc<HealthMonitorCommsChannel>) {
        let crashing_services = comms
            .client
            .ListCrashingServiceBundles(&ListCrashingServiceBundlesRequest::new())
            .await;
        let Ok(crashing_services) = crashing_services else {
            error!("Failed to call health monitor agent");
            return;
        };
        info!(
            "List of crashing services in VM {}: {:?}",
            fqin.get_sdv_vm_name(),
            crashing_services.fqin
        );
    }

    async fn report_recovering_bundles(fqin: &ServiceFqin, comms: &Arc<HealthMonitorCommsChannel>) {
        let recovering_services = comms
            .client
            .ListRecoveringServiceBundles(&ListRecoveringServiceBundlesRequest::new())
            .await;
        let Ok(recovering_services) = recovering_services else {
            error!("Failed to call health monitor agent");
            return;
        };
        info!(
            "List of recovering services in VM {}: {:?}",
            fqin.get_sdv_vm_name(),
            recovering_services.fqin
        );
    }

    async fn report_all_bundles(fqin: &ServiceFqin, comms: &Arc<HealthMonitorCommsChannel>) {
        let all_services =
            comms.client.ListAllServiceBundles(&ListAllServiceBundlesRequest::new()).await;
        let Ok(all_services) = all_services else {
            error!("Failed to call health monitor agent");
            return;
        };
        info!("List of all services in VM {}: {:?}", fqin.get_sdv_vm_name(), all_services.fqin);
    }

    async fn new_health_monitor_service_units_listener(
        sd: Arc<ServiceDiscoveryManager>,
    ) -> SdvResult<UnitChangeEventStream> {
        let unit_type = UnitType::builder()
            .set_sdv_package_name("com.android.sdv.health")
            .set_service_bundle_name("HealthMonitorServiceBundle")
            .set_unit_type_name("HealthMonitorService")
            .build()?;

        sd.subscribe_service_unit_change_by_type(&unit_type).await
    }

    async fn new_health_monitor_comms_channel(
        sd: Arc<ServiceDiscoveryManager>,
        context: sdv_comms::ContextRef,
        fqin: &ServiceFqin,
    ) -> anyhow::Result<HealthMonitorCommsChannel> {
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
        let transport = SdvComms { context }.create_client_transport(&client_attributes).await?;
        let client = HealthMonitorServiceClient::new(transport);

        Ok(HealthMonitorCommsChannel {
            client,
            subscriber: Mutex::new(Self::new_vm_health_subscriber(context, sd, fqin).await?),
        })
    }

    async fn new_vm_health_subscriber(
        context: sdv_comms::ContextRef,
        sd: Arc<ServiceDiscoveryManager>,
        fqin: &ServiceFqin,
    ) -> anyhow::Result<Box<Subscriber<VmHealth>>> {
        let service_unit_definition =
            Self::find_vm_health_service_unit_definition(sd.clone(), fqin).await?;

        let publication = SdvComms { context }
            .find_publication(&UnitQuery::Name(
                UnitName::builder()
                    .vm_name(fqin.get_sdv_vm_name())
                    .package_name(fqin.get_sdv_package_name())
                    .bundle_name(fqin.get_service_bundle_name())
                    .service_unit_name(
                        service_unit_definition.get_unit_identifier().get_unit_name(),
                    )
                    .build()?,
            ))
            .await?;

        Ok(Box::new(Subscriber::<VmHealth>::new(
            publication.subscribe(&SubscribeOptions::default()).await?,
        )))
    }

    async fn find_vm_health_service_unit_definition(
        sd: Arc<ServiceDiscoveryManager>,
        service_fqin: &ServiceFqin,
    ) -> SdvResult<ServiceUnitDefinition> {
        let unit_type = UnitType::builder()
            .set_sdv_package_name("com.android.sdv.health")
            .set_service_bundle_name("HealthMonitorServiceBundle")
            .set_unit_type_name("VmHealth")
            .build()?;

        let mut service_units_stream = sd.list_units_by_type(&unit_type);

        while let Some(service_unit) = service_units_stream.next().await {
            let service_identity = service_unit.get_service_bundle_identity();
            if service_identity.get_fqin() == service_fqin {
                return Ok(service_unit);
            }
        }

        Err(SdvStatus::with_message(
            sdv_status_rs::SdvStatusCode::NotFound,
            format!("Could not find any service units for {service_fqin}"),
        ))
    }
}

impl ServiceBundle for VmHealthMonitoringServiceBundleRunner {
    fn new(context: sdv_comms::ContextRef) -> Self {
        Self {
            context,
            thread_handle: None,
            cancellation_token: None,
            runtime: tokio::runtime::Builder::new_multi_thread().enable_all().build().ok(),
        }
    }

    fn on_start(&mut self) {
        info!("Service is starting");

        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());

        if let Some(runtime) = &self.runtime {
            self.thread_handle =
                Some(runtime.spawn(Self::main(cancellation_token.clone(), self.context)));
        } else {
            error!("Tokio runtime not created")
        }
        info!("Service is running");
    }

    fn on_stop(&mut self) {
        info!("Service is stopping");

        // Trigger cancellation token to exit Tokio runtime execution and drop it
        if let Some(cancellation_toke) = &self.cancellation_token.take() {
            cancellation_toke.cancel();
        } else {
            error!("Cancellation token not created")
        }

        let Some(handle) = self.thread_handle.take() else {
            error!("on_stop, thread_handle not created");
            return;
        };
        let Some(ref rt) = self.runtime else {
            error!("on_stop, runtime not created");
            return;
        };

        rt.block_on(async move {
            let result = handle.await;
            if result.is_err() {
                error!("Monitoring logic exited with error: {:?}", result.err());
            }
        });

        info!("Service stopped");
    }
}
