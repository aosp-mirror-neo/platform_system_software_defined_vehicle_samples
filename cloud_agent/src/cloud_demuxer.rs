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

use log::error;
use log::info;
use std::collections::HashMap;

use std::sync::Arc;
use std::sync::Mutex;

pub enum Sink {
    LockCommandPublisher {
        publisher:
            Arc<Mutex<sdv::mw::Publisher<someip_messages_catalog::lock_command::LockCommand>>>,
    },
    RechargeCommandPublisher {
        publisher: Arc<Mutex<sdv::mw::Publisher<protobuf::well_known_types::wrappers::BytesValue>>>,
    },

    RpcClient {
        client: Arc<crate::sdv_connector::GenericRpcClient>,
        method: String,
    },
}

pub struct CloudDemuxer {
    pub sinks: HashMap<String, Sink>,
}

impl CloudDemuxer {
    pub async fn dispatch(&self, nats_topic: &str, data: &[u8]) {
        info!("Received message on NATS topic: {}", nats_topic);
        let cleaned_topic = remove_vin_prefix(nats_topic);
        match self.sinks.get(&cleaned_topic) {
            None => error!("Unknown NATS topic: {}", nats_topic),
            Some(Sink::LockCommandPublisher { publisher }) => {
                match protobuf::Message::parse_from_bytes(data) {
                    Ok(message) => {
                        let mut publisher = publisher.lock().unwrap();
                        match publisher.publish_buffered(&message) {
                            Ok(()) => info!("Message written to the publication"),
                            Err(err) => error!("{}", err),
                        }
                    }
                    Err(err) => error!("Failed to parse LockCommand: {}", err),
                }
            }
            Some(Sink::RechargeCommandPublisher { publisher }) => {
                let mut bytes_value = protobuf::well_known_types::wrappers::BytesValue::new();
                bytes_value.value = data.to_vec();
                let mut publisher = publisher.lock().unwrap();
                match publisher.publish_buffered(&bytes_value) {
                    Ok(()) => info!("Message written to the publication"),
                    Err(err) => error!("{}", err),
                }
            }

            Some(Sink::RpcClient { client, method }) => {
                match client.call_method(method, data).await {
                    Ok(res) => info!("RPC call succeeded, response: {res:?}"),
                    Err(err) => error!("{}", err),
                }
            }
        }
    }
}

fn remove_vin_prefix(subject: &str) -> String {
    subject.chars().skip_while(|&c| c != '.').skip(1).skip_while(|&c| c != '.').skip(1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdv_connector;
    use protobuf::Message;
    use sdv::comms::{ContextRef, id::ServiceFqin};
    use sdv::mw::SdvComms;
    use sdv::mw::clientlib;
    use sdv::mw::clientlib::{SubscriberDescriptor, SubscriberDescriptorFull};
    use someip_messages_catalog::lock_command::{LockAction, LockCommand};
    use std::str::FromStr;
    use std::sync::Arc;
    use std::sync::Mutex;

    #[tokio::test]
    async fn test_demuxer_dispatch() {
        // Start binder thread pool for receiving callbacks.
        binder::ProcessState::start_thread_pool();

        let fqin =
            ServiceFqin::from_str("ignored:com.android.sdv.sample.CloudAgent/default").unwrap();
        let ctx = ContextRef::create(fqin);
        let comms = SdvComms { context: ctx };

        // Create publishers using sdv_connector helpers
        let lock_pub = sdv_connector::create_lock_command_publisher(&comms).await.unwrap();
        let recharge_pub = sdv_connector::create_recharge_command_publisher(&comms).await.unwrap();

        // Create subscribers to verify receipt
        let lock_sub_desc = SubscriberDescriptorFull::<LockCommand>::new("cloud-lock-command");
        let mut lock_sub =
            clientlib::create_subscriber(&comms, &lock_sub_desc, &Default::default())
                .await
                .unwrap();

        let recharge_sub_desc = SubscriberDescriptor::<
            protobuf::well_known_types::wrappers::BytesValue,
        >::new("recharge-command")
        .with_message("com.android.sdv.sample.RechargeCommand");
        let mut recharge_sub =
            clientlib::create_subscriber(&comms, &recharge_sub_desc, &Default::default())
                .await
                .unwrap();

        // Give some time for publishers/subscribers to match
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;

        let demuxer = CloudDemuxer {
            sinks: HashMap::from_iter([
                (
                    String::from("remote-lock"),
                    Sink::LockCommandPublisher { publisher: Arc::new(Mutex::new(lock_pub)) },
                ),
                (
                    String::from("charge"),
                    Sink::RechargeCommandPublisher {
                        publisher: Arc::new(Mutex::new(recharge_pub)),
                    },
                ),
            ]),
        };

        // Test LockCommand forwarding
        let mut lock_cmd = LockCommand::new();
        lock_cmd.action = protobuf::EnumOrUnknown::new(LockAction::LOCK);
        let lock_payload = lock_cmd.write_to_bytes().unwrap();

        demuxer.dispatch("services.sample-vin.remote-lock", &lock_payload).await;

        // Verify receipt
        let received_lock = lock_sub.read_next_messages_buffered(1).unwrap();
        assert_eq!(received_lock.len(), 1);
        assert_eq!(received_lock[0].action.enum_value_or_default(), LockAction::LOCK);

        // Test RechargeCommand (BytesValue) forwarding
        let charge_payload = b"charge_data";
        demuxer.dispatch("services.sample-vin.charge", charge_payload).await;

        // Verify receipt
        let received_charge = recharge_sub.read_next_messages_buffered(1).unwrap();
        assert_eq!(received_charge.len(), 1);
        assert_eq!(received_charge[0].value, charge_payload);
    }
}
