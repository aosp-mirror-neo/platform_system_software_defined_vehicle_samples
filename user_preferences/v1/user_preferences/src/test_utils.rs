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

//! Sample user preferences implementation
use com_android_sdv_user_preferences_user_preferences_admin_service_rpc::Interface as AdminService;
use googletest::prelude::*;
use protobuf::MessageField;
use sdv_comms::id::ServiceFqin;
use std::sync::Arc;
use user_preferences_api::setting::SettingKind;
use user_preferences_api::user::User as UserProto;
use user_preferences_api::user_preferences_admin_service::*;

use crate::admin_service_impl::AdminServiceImpl;
use crate::persistence::constraint::Int32Constraint;
use crate::persistence::setting_definition::SettingDefinition;
use crate::persistence::settings_group_repository::SettingsGroup;
use crate::persistence::{Persistence, initialize_persistence};
use crate::rpc_client_factory::MockRpcClientFactory;
use crate::settings_change_propagator_impl::MockSettingsChangePropagator;
use crate::subscriptions_manager_impl::MockSubscriptionsManager;

pub struct TestSetup {
    pub rpc_client_factory: Arc<MockRpcClientFactory>,
    pub settings_change_propagator: Arc<MockSettingsChangePropagator>,
    pub subscriptions_manager: Arc<MockSubscriptionsManager>,
    pub persistence: Arc<Persistence>,
}

impl TestSetup {
    pub fn new() -> Self {
        let rpc_client_factory = Arc::new(MockRpcClientFactory::new());
        let settings_change_propagator = Arc::new(MockSettingsChangePropagator::new());
        let subscriptions_manager = Arc::new(MockSubscriptionsManager::new());
        let persistence = Arc::new(
            initialize_persistence(rusqlite::Connection::open_in_memory().unwrap()).unwrap(),
        );

        Self { rpc_client_factory, settings_change_propagator, subscriptions_manager, persistence }
    }

    pub fn mut_rpc_client_factory(&mut self) -> &mut MockRpcClientFactory {
        Arc::get_mut(&mut self.rpc_client_factory)
            .expect("Unable to get mutable ref to rpc client factory")
    }

    pub fn mut_settings_change_propagator(&mut self) -> &mut MockSettingsChangePropagator {
        Arc::get_mut(&mut self.settings_change_propagator)
            .expect("Unable to get mutable ref to MockSettingsChangePropagator")
    }

    pub fn mut_subscriptions_manager(&mut self) -> &mut MockSubscriptionsManager {
        Arc::get_mut(&mut self.subscriptions_manager)
            .expect("Unable to get mutable ref to MockSubscriptionsManager")
    }

    pub fn populate_persistence_with_settings_definitions(
        &self,
    ) -> (SettingsGroup, Vec<SettingDefinition>) {
        let mut group = SettingsGroup {
            name: "display".to_string(),
            service_fqin: get_user_controllable_service_fqin().to_string(),
            version: "1.0".to_string(),
            id: 0,
        };

        let definitions = vec![
            SettingDefinition {
                kind: SettingKind::PER_USER as i32,
                name: "brightness".to_string(),
                default_value: crate::persistence::setting::Value::Int32(50),
                constraint: Some(crate::persistence::constraint::Constraint::Int32(
                    Int32Constraint { min_value: Some(0), max_value: Some(100), step: None },
                )),
            },
            SettingDefinition {
                kind: SettingKind::PER_USER as i32,
                name: "contrast".to_string(),
                default_value: crate::persistence::setting::Value::Int32(50),
                constraint: None,
            },
        ];

        group.id = self
            .persistence
            .setting_definitions
            .register_settings_group(&group.name, &group.service_fqin, &group.version, &definitions)
            .expect("Failed to register settings group");

        (group, definitions)
    }
}

pub async fn create_user_and_assert_success(service: &AdminServiceImpl, id: i32, flags: i32) {
    let user_proto = UserProto { id, flags, ..Default::default() };
    let create_user_request =
        CreateUserRequest { user: MessageField::some(user_proto), ..Default::default() };
    let response = service.CreateUser(get_client_fqin(), &create_user_request).await;

    assert_that!(response, ok(anything()));
}

pub async fn select_user_and_assert_success(service: &AdminServiceImpl, user_id: i32) {
    let request = SelectUserRequest { user_id, ..Default::default() };
    let response = service.SelectUser(get_client_fqin(), &request).await;
    assert_that!(response, ok(anything()));
}

pub fn get_user_controllable_service_fqin() -> ServiceFqin {
    ServiceFqin::builder()
        .sdv_vm_name("vm")
        .sdv_package_name("com.android.sdv.sample.user_preferences")
        .service_bundle_name("UserControllableService")
        .service_instance_name("default")
        .build()
        .unwrap()
}

pub fn get_client_fqin() -> ServiceFqin {
    ServiceFqin::builder()
        .sdv_vm_name("vm")
        .sdv_package_name("com.android.sdv.sample.user_preferences")
        .service_bundle_name("UserPreferencesClient")
        .service_instance_name("default")
        .build()
        .unwrap()
}
