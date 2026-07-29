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

//! Shared library implementing 'Monitor' service bundle logic.

#![allow(unused_imports)]
use futures::Stream;
use futures_util::stream::StreamExt;
use health_api::health_topic::ServiceHeartbeat;
use log::{debug, error, info, warn};
use protobuf::well_known_types::empty::Empty;
use protobuf::well_known_types::timestamp::Timestamp;
use sdv::mw::RpcClient;
use sdv::mw::SdvComms;
use sdv::mw::{Availability, Communicate, SubscribeOptions, clientlib};
use sdv::status::SdvResult;
use std::fmt::Debug;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use system_graph_sample_tire_proto::tire::TireInfoResponse;
use system_graph_sample_tire_proto::tire::TirePressure;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;
sdv::lifecycle::register_service_bundle!(MonitorServiceBundle);
struct MonitorServiceBundle {
    cancellation_token: Option<CancellationToken>,
    context: ContextRef,
}
impl ServiceBundle for MonitorServiceBundle {
    fn new(context: ContextRef) -> Self {
        if let Err(err) = sdv::tracing::try_init_tracing() {
            warn!("Failed to init service bundles tracing: {err}");
        }
        Self { cancellation_token: None, context }
    }
    fn on_start(&mut self) {
        debug!("on_start called for service bundle...");
        let context = self.context;
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());
        let Ok(runtime) =
            tokio::runtime::Builder::new_current_thread().enable_time().enable_io().build()
        else {
            panic!("Failed to start the runtime!");
        };
        debug!("spawning thread for service bundle...");
        let _ = std::thread::spawn(move || {
            runtime.block_on(async move {
                let comms = Arc::new(SdvComms { context });
                debug!("Calling sdv_main...");
                let res = tokio::select! {
                    res = sdv_main(comms) => res, () = cancellation_token.cancelled()
                    =>
                    Err(sdv::status::SdvStatus::new(sdv::status::SdvStatusCode::Cancelled)),
                };
                error!("Service bundle loop stopped: {res:?}.");
            });
            drop(runtime);
        });
    }
    fn on_stop(&mut self) {
        self.cancellation_token.as_mut().expect("Must have been created on_start").cancel();
        self.cancellation_token = None;
    }
}
async fn sdv_main(comms: Arc<dyn Communicate>) -> sdv::status::SdvResult<()> {
    info!("Starting service bundle 'Monitor'");
    debug!("Creating service bundle...");
    let mut _service_bundle =
        match sdv_mw_rs_com_android_sdv_sample_system_graph_monitor::Monitor::builder()
            .set_comms(comms.clone())
            .build()
            .await
        {
            Ok(service) => service,
            Err(e) => {
                error!("Failed to build service bundle: {e}");
                return Err(sdv::status::SdvStatus::with_message(
                    sdv::status::SdvStatusCode::Internal,
                    e.to_string(),
                ));
            }
        };
    let mut futures_join_set = tokio::task::JoinSet::new();
    if let Ok(publisher) = clientlib::create_publisher(
        comms.as_ref(),
        sdv_mw_rs_com_android_sdv_sample_system_graph_monitor::PublisherDescriptors::<
            ServiceHeartbeat,
        >::HEARTBEAT,
    )
    .await
    {
        futures_join_set.spawn(handle_service_heartbeat_heartbeat_publisher(publisher));
    } else {
        error!("Failed to create publisher ServiceHeartbeat#heartbeat");
    }
    let variant = sdv_mw_rs_com_android_sdv_sample_system_graph_monitor::SubscriberDescriptors::<
        TirePressure,
    >::PRESSURE;

    if let Ok(observer) =
        clientlib::create_observer(comms.as_ref(), variant, &sdv::mw::SubscribeOptions::default())
            .await
    {
        futures_join_set.spawn(handle_tire_pressure_pressure_observer(observer));
    } else {
        error!("Failed to create observer TirePressure#PRESSURE");
    }
    if let Some(client) =
        create_tire_service_tire_service_rpc_client_with_retry(comms.as_ref()).await
    {
        futures_join_set.spawn(handle_tire_service_tire_service_client(client));
    }
    while let Some(e) = futures_join_set.join_next().await {
        error!("Future joined with result: {e:?}");
    }
    Ok(())
}
async fn handle_service_heartbeat_heartbeat_publisher(
    publisher: sdv::mw::Publisher<ServiceHeartbeat>,
) {
    loop {
        let mut shb = ServiceHeartbeat::new();
        let shb_ts = Timestamp::now();
        shb.timestamp = Some(shb_ts).into();
        info!("Publishing on ServiceHeartbeat#HEARTBEAT");
        if let Err(e) = publisher.publish(&shb) {
            error!("Failed to publish on ServiceHeartbeat#HEARTBEAT: {e:?}");
        }
        sleep(Duration::from_secs(1)).await;
    }
}
async fn handle_tire_pressure_pressure_observer(
    mut observer: Pin<Box<dyn Stream<Item = SdvResult<Vec<TirePressure>>> + Send>>,
) {
    while let Some(message) = observer.next().await {
        match message {
            Ok(msg) => info!("Received message on TirePressure#PRESSURE: {:?}", msg),
            Err(e) => error!("Error receiving message on TirePressure#PRESSURE: {e:?}"),
        }
    }
}
async fn create_tire_service_tire_service_rpc_client_with_retry(
    comms: &dyn sdv::mw::Communicate,
) -> Option<com_android_sdv_sample_system_graph_tire_service_rpc::Client> {
    let descriptor = sdv_mw_rs_com_android_sdv_sample_system_graph_monitor::ClientDescriptors::<
        com_android_sdv_sample_system_graph_tire_service_rpc::Client,
    >::TIRE_SERVICE;
    info!("Waiting for tire-service to be available...");
    let Ok(mut event_stream) =
        clientlib::create_server_registration_event_stream(comms, descriptor).await
    else {
        error!("Failed to create registration event stream for tire-service");
        return None;
    };
    while let Some(event) = event_stream.next().await {
        if event == Availability::Available {
            info!("tire-service is available.");
            break;
        }
    }
    info!("Creating client for tire-service");
    match clientlib::create_rpc_client(comms, descriptor, sdv::mw::ClientOptions::default()).await {
        Ok(client) => Some(client),
        Err(e) => {
            error!("Failed to create client for tire-service: {e:?}");
            None
        }
    }
}
async fn handle_tire_service_tire_service_client(
    client: com_android_sdv_sample_system_graph_tire_service_rpc::Client,
) {
    loop {
        sleep(Duration::from_secs(1)).await;
        let request = Empty::default();
        info!("Sending request on Monitor/TireService");
        match client.GetTireInfo(&request).await {
            Ok(response) => {
                info!("Received response on Monitor/TireService: {:?}", response)
            }
            Err(e) => error!("Failed to send request on Monitor/TireService: {e:?}"),
        }
    }
}
