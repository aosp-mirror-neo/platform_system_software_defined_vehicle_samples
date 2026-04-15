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

//! Shared library implementing 'Provider' service bundle logic.

use apex_sample_tire_proto_v2::dt::TirePressure;
use apex_sample_tire_proto_v2::rpc::{GetTirePressureResponse, GetTireStatusRequest, TireLocation};
use log::debug;
use protobuf::well_known_types::any::Any;
use protobuf::{EnumOrUnknown, MessageFull};
use sdv_comms::id::ServiceFqin;
use sdv_mw_rs_com_android_sdv_sample_apex_provider_provider::Provider;
use sdv_mw_rs_sdv_comms::SdvComms;
use sdv_status_rs::SdvResult;
use std::borrow::Cow;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

sdv_lifecycle_client::register_service_bundle!(ProviderServiceBundle);

struct ProviderServiceBundle {
    // Used to shutdown a runtime after on_stop request
    cancellation_token: Option<CancellationToken>,
    // Entry point for comm stack APIs
    context: sdv_comms::ContextRef,
}

impl ServiceBundle for ProviderServiceBundle {
    // Called once with the process creation
    fn new(context: sdv_comms::ContextRef) -> ProviderServiceBundle {
        ProviderServiceBundle { cancellation_token: None, context }
    }

    // Called on request to start a service bundle
    fn on_start(&mut self) {
        let context = self.context;
        debug!("Starting {}.", context.get_self_fqin());
        // Create a cancellation token and pass it down the thread to a runtime
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());
        let Ok(runtime) =
            tokio::runtime::Builder::new_current_thread().enable_time().enable_io().build()
        else {
            panic!("Failed to start the runtime!");
        };
        // Since we must not block the current thread - we spawn our own and detach it
        let _ = std::thread::spawn(move || {
            // Due to async nature of MW/Comms APIs we have to execute a service bundle inside
            // a runtime (Tokio)
            runtime.block_on(async move {
                // Create a middleware generated service bundle object
                let service_bundle =
                    match Provider::new(Arc::new(SdvComms{context}), (Arc::new(TireStatusImpl {}),)).await {
                        Ok(service) => service,
                        Err(e) => panic!("{e}"),
                    };
                // Call `sdv_main` which contains a business logic. The function is not supposed to
                // return. The execution must be halted only by on_stop request coming from the
                // lifecycle manager.
                // At this point the service bundle units can be already discovered through SD.
                let res = tokio::select! {
                    res = sdv_main(service_bundle) => res,
                    () = cancellation_token.cancelled() => Err(sdv_status_rs::SdvStatus::new(sdv_status_rs::SdvStatusCode::Cancelled)),
                };
                debug!("Service bundle loop stopped: {res:?}.");
            });
            // Manually drop the runtime for transparency reason. It will immediately stop all the
            // execution of a business logic and gracefully free all the allocated resources.
            // Discovering of service units offered by this service bundle are no longer possible.
            // NOTE: It will NOT stop any thread created by users themselves. For example by
            // calling `tokio::spawn_blocking` or `std::thread::spawn`. Developers should handle
            // such cases on their own.
            drop(runtime);
        });
    }

    // Called on request to stop a service bundle
    fn on_stop(&mut self) {
        // Trigger cancellation token to exit Tokio runtime execution and drop it
        self.cancellation_token.as_mut().expect("Must have been created on_start").cancel();
        self.cancellation_token = None;
    }
}

// 'sdv_main' is supposed to serve as an entry point for all the business logic of a service.
// The code above might be replace by a single macro which should be used to annotated this
// function.
async fn sdv_main(mut service_bundle: Provider) -> sdv_status_rs::SdvResult<()> {
    // Take ownership of two publications from service bundle and put them in an array.
    let tp_publishers: Vec<sdv_mw_rs_comms::Publisher<TirePressure>> =
        sdv_mw_rs_com_android_sdv_sample_apex_provider_provider::publisher::Variant::<
            TirePressure,
        >::ALL_VARIANTS
            .iter()
            .map(|v| service_bundle.take_publisher(*v).expect("Must not be taken"))
            .collect();

    let mut interval = tokio::time::interval(tokio::time::Duration::from_millis(1000));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        // Go though publications and publish a message each second
        for publisher in &tp_publishers {
            let message = TirePressure { pressure: 42, new_topic_field: 1, ..Default::default() };
            publisher.publish(&message)?;
            debug!("Provider publishing pressure value 42 and new field value 1.");
        }
    }
}

struct TireStatusImpl {}

#[async_trait::async_trait]
impl com_android_sdv_sample_apex_provider_tire_status_rpc::Interface for TireStatusImpl {
    async fn GetTirePressure(
        &self,
        caller_id: ServiceFqin,
        request: &GetTireStatusRequest,
    ) -> SdvResult<GetTirePressureResponse> {
        debug!("GetTirePressure called.");

        Ok(Self::respond(caller_id, request.tire))
    }

    /// This method is used by the Telemetry Service to receive data from RPC publishers.
    async fn GetLatestMessage(
        &self,
        caller_id: sdv::comms::id::ServiceFqin,
        request: &Any,
    ) -> sdv::status::SdvResult<apex_sample_tire_proto_v2::rpc::GetTirePressureResponse> {
        debug!("GetLatestMessage called.");

        // To remain compatible with the V1 request format, we have two options:
        // 1. We can depend on `GetTireStatusRequest`, and try to
        //    `request.unpack::<GetTireStatusRequest>()`. This is the cleaner approach, but requires
        //    the V1 request proto to still be available. While this is the case in this sample, it
        //    may not always be the case in the real world.
        // 2. Alternatively, and assuming that the V2 request protobuf does not break compatibility
        //    with the V1 request protobuf, we can just rewrite the `type_url` field in the `Any`
        //    message from the old message full name (see `Self::V1_REQUEST_FULL_NAME`) to the new
        //    message full name (`GetTireStatusRequest::descriptor().full_name()`), and then parse
        //    the bytes representing V1 `GetTireStatusRequest` into a V2 `GetTireStatusRequest` proto.
        //
        // Given that option 2 is a bit mor difficult to implement, this sample showcases how it can
        // be done, even though, technically, we could just import `GetTireStatusRequest` and use
        // option 1.
        let request = Self::maybe_convert_from_v1_request_to_v2_request(request);

        let request = request.unpack::<GetTireStatusRequest>().map_err(|err| {
            sdv::status::SdvStatus::with_cause(sdv::status::SdvStatusCode::InvalidArgument, err)
        })?;
        if let Some(request) = request {
            return Ok(Self::respond(caller_id, request.tire));
        }

        Err(sdv::status::SdvStatus::with_message(
            sdv::status::SdvStatusCode::InvalidArgument,
            format!(
                "Received unexpected request message type (expected {} or {}): {request:?}",
                Self::V1_REQUEST_FULL_NAME,
                GetTireStatusRequest::descriptor().full_name()
            ),
        ))
    }
}

impl TireStatusImpl {
    const V1_REQUEST_FULL_NAME: &str = "com.android.sdv.sample.apex.provider.GetTireStatusRequest";

    fn respond(
        caller_id: sdv::comms::id::ServiceFqin,
        tire: EnumOrUnknown<TireLocation>,
    ) -> GetTirePressureResponse {
        debug!("Provider serving pressure value 992 and new field value 1.");
        GetTirePressureResponse {
            pressure: 992,
            new_res_field: 1,
            tire,
            caller: caller_id.to_string(),
            ..Default::default()
        }
    }

    /// Converts the request into `GetTireStatusRequest` if its message full name is
    /// `Self::V1_REQUEST_FULL_NAME`.
    fn maybe_convert_from_v1_request_to_v2_request(request: &Any) -> Cow<'_, Any> {
        request
            .type_url
            .rsplit_once("/")
            .and_then(|(type_url_prefix, message_full_name)| {
                if message_full_name == Self::V1_REQUEST_FULL_NAME {
                    Some(Cow::Owned(Any {
                        type_url: format!(
                            "{type_url_prefix}/{}",
                            GetTireStatusRequest::descriptor().full_name()
                        ),
                        ..request.clone()
                    }))
                } else {
                    None
                }
            })
            .unwrap_or(Cow::Borrowed(request))
    }
}
