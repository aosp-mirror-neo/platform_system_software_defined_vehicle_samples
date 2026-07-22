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

use async_trait::async_trait;
use com_android_sdv_update_manager_client_update_manager_listener_service_rpc::Interface as UpdateManagerListenerService;
use sdv::comms::id::ServiceFqin;
use sdv_status_rs::SdvResult;
use tokio::sync::mpsc::Sender;
use update_manager_api::update_manager_listener_service::on_status_update_request::Status_update as StatusUpdate;
use update_manager_api::update_manager_listener_service::{
    OnStatusUpdateRequest, OnStatusUpdateResponse,
};

pub struct UpdateManagerListenerServiceImpl {
    sender: Sender<StatusUpdate>,
}

impl UpdateManagerListenerServiceImpl {
    pub fn new(sender: Sender<StatusUpdate>) -> Self {
        UpdateManagerListenerServiceImpl { sender }
    }
}

#[async_trait]
impl UpdateManagerListenerService for UpdateManagerListenerServiceImpl {
    async fn OnStatusUpdate(
        &self,
        _: ServiceFqin,
        request: &OnStatusUpdateRequest,
    ) -> SdvResult<OnStatusUpdateResponse> {
        if let Some(status_update) = &request.status_update {
            if let Err(e) = self.sender.send(status_update.clone()).await {
                println!("Failed to send status update: {e:#?}");
            }
        } else {
            println!("ERROR: status_update not set in callback");
        }

        Ok(OnStatusUpdateResponse { ..Default::default() })
    }
}
