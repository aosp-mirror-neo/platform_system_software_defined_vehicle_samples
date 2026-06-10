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
//! Sample service monitored by the VM Health Monitor.

use anyhow::anyhow;
use log::{error, info, warn};
use protobuf::text_format;
use protobuf::well_known_types::timestamp::Timestamp;
use sdv_comms::id::ServiceFqin;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

use com_android_sdv_health_health_monitor_registration_service_rpc::Client;
use com_android_sdv_health_health_monitor_registration_service_rpc::Client as HealthMonitorRegistrationServiceClient;
use health_api::health_topic::ServiceHeartbeat;
use health_api::{
    health_config::HealthConfiguration,
    health_monitor_registration_service::{
        RegisterConfigurationRequest, UnregisterConfigurationRequest,
    },
};
use sdv_lifecycle_client::register_service_bundle;
use sdv_mw_clientlib::PublisherDescriptor;
use sdv_mw_clientlib::create_publisher;
use sdv_mw_rs_com_android_sdv_sample_oem_health_monitored_sample_hm_bundle::PublisherDescriptors;
use sdv_mw_rs_comms::{
    ClientAttributes, ClientOptions, Communicate, Publisher, RpcClient, UnitName,
};
use sdv_mw_rs_sdv_comms::SdvComms;

register_service_bundle!(MonitoredServiceBundleRunner);
struct MonitoredServiceBundleRunner {
    context: ContextRef,
    // Used to shutdown a runtime after on_stop request
    cancellation_token: Option<CancellationToken>,
    background_thread: Option<std::thread::JoinHandle<anyhow::Result<()>>>,
}

impl MonitoredServiceBundleRunner {
    async fn new_client(
        comms: &SdvComms,
    ) -> anyhow::Result<HealthMonitorRegistrationServiceClient> {
        let server_name = match UnitName::builder()
            .vm_name(comms.context.get_self_fqin().get_sdv_vm_name())
            .package_name("com.android.sdv.health")
            .bundle_name("HealthMonitorServiceBundle")
            .service_unit_name("health-monitor-registration-service")
            .build()
        {
            Err(_) => return Err(anyhow!("invalid server UnitName")),
            Ok(server_name) => server_name,
        };

        let attributes = match ClientAttributes::builder()
            .server_name(server_name)
            .client_options(ClientOptions::default())
            .build()
        {
            Err(_) => return Err(anyhow!("invalid ClientAttributes")),
            Ok(attributes) => attributes,
        };

        let result = comms.create_client_transport(&attributes).await?;
        let client = Client::new(result);
        Ok(client)
    }
}

impl ServiceBundle for MonitoredServiceBundleRunner {
    fn new(context: ContextRef) -> MonitoredServiceBundleRunner {
        Self { context, cancellation_token: None, background_thread: None }
    }

    fn on_start(&mut self) {
        info!("Service is starting");

        // Create a cancellation token and pass it down the thread to a runtime
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());
        let context = self.context;

        self.background_thread = Some(thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
            rt.block_on(async {
                let comms = SdvComms { context };
                let publisher = create_publisher::<PublisherDescriptor<ServiceHeartbeat>>(
                    &comms,
                    PublisherDescriptors::<ServiceHeartbeat>::SAMPLE_BUNDLE_HEARTBEATS,
                )
                .await?;
                let rpc_client = Self::new_client(&comms).await?;
                Self::main_loop(context, rpc_client, publisher, cancellation_token.clone()).await
            })
        }));

        info!("Service is running");
    }

    fn on_stop(&mut self) {
        info!("Service is stopping, unregistering from monitoring");

        // Trigger cancellation token to exit Tokio runtime execution and drop it
        if let Some(token) = self.cancellation_token.take() {
            token.cancel();
        } else {
            error!("Must have been created on_start");
        }

        match self.background_thread.take().map(|thread| thread.join()) {
            None => error!("Must have been created on_start"),
            Some(Err(err)) => error!("Background thread finished early with err:{err:?}"),
            Some(Ok(_)) => {}
        }

        self.cancellation_token = None;

        info!("Service stopped");
    }
}

impl MonitoredServiceBundleRunner {
    async fn main_loop(
        ctx: ContextRef,
        rpc_client: HealthMonitorRegistrationServiceClient,
        publisher: Publisher<ServiceHeartbeat>,
        cancellation_token: CancellationToken,
    ) -> anyhow::Result<()> {
        let health_config = Self::read_health_configuration(&ctx.get_self_fqin())?;
        Self::register_health_config(&rpc_client, health_config.clone()).await?;
        info!("(E2E_TEST_RELEVANT_LOG) Registered health configuration: {health_config:?}");

        while !cancellation_token.is_cancelled() {
            let mut shb = ServiceHeartbeat::new();
            let shb_ts = Timestamp::now();
            shb.timestamp = Some(shb_ts).into();
            let msg = shb.clone();
            publisher.publish(&msg)?;
            info!("(E2E_TEST_RELEVANT_LOG) Published a heartbeat {shb:?}");
            thread::sleep(Duration::from_millis(health_config.period_ms));
        }

        Self::deregister_health_config(rpc_client).await
    }

    async fn register_health_config(
        rpc_client: &HealthMonitorRegistrationServiceClient,
        health_configuration: HealthConfiguration,
    ) -> anyhow::Result<()> {
        rpc_client
            .RegisterConfiguration(&RegisterConfigurationRequest {
                config: Some(health_configuration).into(),
                ..Default::default()
            })
            .await
            .map(|_| ())?;
        Ok(())
    }

    async fn deregister_health_config(
        rpc_client: HealthMonitorRegistrationServiceClient,
    ) -> anyhow::Result<()> {
        rpc_client
            .UnregisterConfiguration(&UnregisterConfigurationRequest { ..Default::default() })
            .await
            .map(|_| ())?;
        Ok(())
    }

    fn read_health_configuration(fqin: &ServiceFqin) -> anyhow::Result<HealthConfiguration> {
        let health_config_metadata =
            sdv_service_bundle_metadata::get_current_apex_service_bundles_metadata(fqin)?;
        let health_config_path = health_config_metadata
            .health_config_path
            .ok_or(anyhow!("Health Configuration path must be set"))?;

        let absolute_path =
            PathBuf::from_iter(["/apex", fqin.get_sdv_package_name(), &health_config_path])
                .to_str()
                .ok_or(anyhow!("Health config absolute path not utf-8 encoded"))?
                .to_owned();

        let hc = Self::proto_from_file(&absolute_path)
            .ok_or(anyhow!("Unable to parse health config file: {}", absolute_path))?;

        info!("Health configuration: {hc:?}");

        Ok(hc)
    }

    fn proto_from_file(path: &str) -> Option<HealthConfiguration> {
        let path_contents = Option::Some(path).and_then(|path| std::fs::read_to_string(path).ok());

        if path_contents.is_none() {
            warn!("Failed to read health configuration file: {path}");
        }

        let proto = path_contents
            .and_then(|content| text_format::parse_from_str::<HealthConfiguration>(&content).ok());

        if proto.is_none() {
            warn!("Failed to parse health configuration file: {path}");
        } else {
            info!("Successfully parsed health configuration file: {path}");
        }

        proto
    }
}
