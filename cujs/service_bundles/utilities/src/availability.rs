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

use futures::StreamExt;
use log::debug;
use protobuf::Message;
use sdv::mw::{clientlib, Communicate};
use sdv::status::SdvResult;

/// Wait for the `descriptor` to become available on this or cross-VM.
pub async fn wait_for_topic_availability<Proto: Message + std::fmt::Debug>(
    comms: &dyn Communicate,
    descriptor: &clientlib::SubscriberDescriptor<Proto>,
) -> SdvResult<()> {
    let mut registration_event_stream =
        clientlib::create_registration_event_stream(comms, descriptor).await?;
    debug!("Waiting for publisher {descriptor:#?}");
    loop {
        match registration_event_stream.next().await {
            Some(sdv::mw::Availability::Available) => break, // Subscription topic registered.
            Some(sdv::mw::Availability::Unavailable) => {}   // Topic unregistered (ignore for now).
            None => {}                                       // Stream termination (ignore for now).
        }
    }
    debug!("Publisher found for descriptor: {descriptor:#?}");
    Ok(())
}
