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

//! Sample client for the SDV Update Manager agent

mod update_manager_listener_service_impl;

use clap::{Parser, Subcommand, ValueEnum};
use com_android_sdv_update_manager_update_manager_service_rpc::Client as UpdateManagerServiceClient;
use sdv::comms::ContextRef;
use sdv::comms::id::ServiceFqin;
use sdv::mw::{ClientOptions, Communicate, RpcClient, SdvComms};
use sdv_mw_rs_com_android_sdv_sample_update_manager_client_update_manager_client::UpdateManagerClient;
use sdv_status_rs::{SdvResult, SdvStatus, SdvStatusCode, derive};
use std::collections::HashMap;
use std::io::Write;
use std::sync::Arc;
use tokio::sync::mpsc::{Receiver, channel};
use update_manager_api::failure_reason::FailureReason;
use update_manager_api::payload::{ServiceBundleUpdatePayload, SystemUpdatePayload};
use update_manager_api::update_manager_listener_service::UpdateProgress as UpdateProgressProto;
use update_manager_api::update_manager_listener_service::on_status_update_request::Status_update as StatusUpdate;
use update_manager_api::update_manager_service::prepare_request::Payload as PrepareRequestPayload;
use update_manager_api::update_manager_service::{
    ActivateRequest, CommitRequest, GetStatusRequest, PrepareRequest, ResumeRequest,
    RollbackRequest, SubscribeToStatusUpdatesRequest, SuspendRequest, UninstallApexRequest,
    UnsubscribeFromStatusUpdatesRequest, uninstall_apex_request::ApexInfo,
};
use update_manager_api::update_state::UpdateState;
use update_manager_listener_service_impl::UpdateManagerListenerServiceImpl;

struct UpdateProgress {
    status_code: i32,
    percentage: f32,
}

impl TryFrom<&str> for UpdateProgress {
    type Error = SdvStatus;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let vals: Vec<&str> = value.split(",").collect();

        if vals.len() != 2 {
            return Err(SdvStatus::with_message(
                SdvStatusCode::InvalidArgument,
                "Malformed string, expected <status_code: i32>,<percentage: f32 (0-1)>",
            ));
        }

        let status_code: i32 = vals[0]
            .parse()
            .map_err(derive!(SdvStatusCode::InvalidArgument, "Failed to parse status code"))?;

        let percentage: f32 = vals[1]
            .parse()
            .map_err(derive!(SdvStatusCode::InvalidArgument, "Failed to parse percentage"))?;

        if !(0.0..=1.0).contains(&percentage) {
            return Err(SdvStatus::with_message(
                SdvStatusCode::InvalidArgument,
                "Percentage must be between 0.0 and 1.0 (inclusive)",
            ));
        }

        Ok(UpdateProgress { status_code, percentage })
    }
}

impl From<UpdateProgressProto> for UpdateProgress {
    fn from(value: UpdateProgressProto) -> Self {
        Self { status_code: value.status_code, percentage: value.percentage }
    }
}

/// A sample client for the SDV Update Manager
#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    #[arg(long)]
    skip_unsubscribe: bool,
}

#[derive(PartialEq)]
enum StatusUpdateResult {
    Wait,
    Complete,
}

#[derive(Subcommand)]
enum Commands {
    /// Get the status
    Status {},

    /// Prepare an update
    Prepare {
        #[command(subcommand)]
        command: PrepareCommands,
    },

    /// Activate an update
    Activate {},

    /// [NON-FUNCTIONAL] Commit to an update
    Commit {},

    /// [NON-FUNCTIONAL] Rollback an update
    Rollback {},

    /// Uninstall an active APEX
    UninstallApex {
        /// The name and version of the APEXes that are to be uninstalled, in the format of "name@version", e.g. "apex.name@1"
        #[arg(short, long, num_args(1..), value_delimiter = ',', required = true)]
        apex: Vec<String>,
    },

    /// Suspend an update
    Suspend {},

    /// Resume an update
    Resume {},
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
enum InterruptAction {
    /// Rollback the update
    Rollback,
    /// Suspend the update
    Suspend,
}

#[derive(Subcommand, Debug)]
enum PrepareCommands {
    /// Prepare a system update
    System {
        /// Path to the payload
        payload: String,

        /// Offset into "payload" where the payload binary starts
        #[arg(short = 'o', long)]
        payload_offset: Option<i64>,

        /// Length after "payload_offset" to read from "payload". If 0, it will be auto detected.
        #[arg(short = 's', long)]
        payload_size: Option<i64>,

        /// Additional header key value pairs, in the format of "key=value"
        #[arg(short = 'k', long = "header")]
        header_key_value_pairs: Vec<String>,

        /// Optionally stop waiting for callbacks once the prepare step is passed the given progress
        /// value. The progress value is given in the form "<status code (eg. 3)>,<progress (0.0 - 1.0)>".
        #[arg(long)]
        interrupt_threshold: Option<String>,

        /// After the prepare step has been interrupted, optionally perform an action.
        #[arg(short = 'a', long, value_enum, requires = "interrupt_threshold")]
        interrupt_action: Option<InterruptAction>,
    },

    /// Prepare a service bundle update
    ServiceBundle {
        /// Path to an APEX file to include in the update. This may be repeated to include multiple
        /// APEXes in a single update.
        #[arg(short = 's', long = "apex_path", required = true)]
        apex_path: Vec<String>,

        /// The number of boot attempts to allow when applying the update
        #[arg(short = 'r', long = "boot_attempts")]
        boot_attempts: i32,
    },
}

fn string_pairs_to_map(header_key_value_pairs: Vec<String>) -> SdvResult<HashMap<String, String>> {
    let mut map: HashMap<String, String> = HashMap::new();

    // Parse the key value pairs in the form of "key=value" into a HashMap.
    for header_key_value_pair_string in header_key_value_pairs {
        let key_value_items: Vec<&str> = header_key_value_pair_string.splitn(2, '=').collect();

        if key_value_items.len() != 2 {
            return Err(SdvStatus::with_message(
                SdvStatusCode::InvalidArgument,
                format!("Malformed header key value pair: {header_key_value_pair_string}"),
            ));
        } else if map
            .insert(key_value_items[0].to_string(), key_value_items[1].to_string())
            .is_some()
        {
            return Err(SdvStatus::with_message(
                SdvStatusCode::InvalidArgument,
                format!("Header with key {} was repeated", key_value_items[0]),
            ));
        }
    }

    Ok(map)
}

trait CommandHandler {
    async fn handle_command(
        &mut self,
        rpc_client: Arc<UpdateManagerServiceClient>,
    ) -> SdvResult<()>;
    fn handle_update_state(
        &self,
        update_state: UpdateState,
        failure_reason: Option<FailureReason>,
    ) -> Option<SdvResult<StatusUpdateResult>>;
    fn handle_update_progress(
        &self,
        _update_progress: UpdateProgress,
    ) -> SdvResult<StatusUpdateResult> {
        Ok(StatusUpdateResult::Wait)
    }
    fn should_ignore_update_state(&self, _update_state: UpdateState) -> bool {
        false
    }
}

struct PrepareCommandHandler {
    command: PrepareCommands,
    interrupt_threshold: Option<UpdateProgress>,
}

impl PrepareCommandHandler {
    fn new(command: PrepareCommands) -> Self {
        Self { command, interrupt_threshold: None }
    }
}

impl CommandHandler for PrepareCommandHandler {
    async fn handle_command(
        &mut self,
        rpc_client: Arc<UpdateManagerServiceClient>,
    ) -> SdvResult<()> {
        let result = match &self.command {
            PrepareCommands::System {
                payload,
                payload_offset,
                payload_size,
                header_key_value_pairs,
                interrupt_threshold,
                ..
            } => {
                let header_key_value_pairs = string_pairs_to_map(header_key_value_pairs.clone())?;

                if let Some(interrupt_threshold_string) = interrupt_threshold {
                    self.interrupt_threshold =
                        Some(UpdateProgress::try_from(interrupt_threshold_string.as_str())?);
                }
                rpc_client
                    .Prepare(&PrepareRequest {
                        payload: Some(PrepareRequestPayload::SystemUpdatePayload(
                            SystemUpdatePayload {
                                payload: payload.clone(),
                                payload_offset: *payload_offset,
                                payload_size: *payload_size,
                                header_key_value_pairs,
                                ..Default::default()
                            },
                        )),
                        ..Default::default()
                    })
                    .await
            }
            PrepareCommands::ServiceBundle { apex_path, boot_attempts } => {
                rpc_client
                    .Prepare(&PrepareRequest {
                        payload: Some(PrepareRequestPayload::ServiceBundleUpdatePayload(
                            ServiceBundleUpdatePayload {
                                apex_path: apex_path.clone(),
                                boot_attempts: *boot_attempts,
                                ..Default::default()
                            },
                        )),
                        ..Default::default()
                    })
                    .await
            }
        };

        println!("PrepareResponse received: {:#?}", result?);

        Ok(())
    }

    fn handle_update_state(
        &self,
        update_state: UpdateState,
        failure_reason: Option<FailureReason>,
    ) -> Option<SdvResult<StatusUpdateResult>> {
        match update_state {
            UpdateState::PREPARE => {
                println!("Prepare started");

                Some(Ok(StatusUpdateResult::Wait))
            }
            UpdateState::PREPARE_COMPLETE => {
                println!();
                println!("Prepare completed");

                Some(Ok(StatusUpdateResult::Complete))
            }
            UpdateState::PREPARE_FAILURE => {
                println!();

                let mut message = String::from("Prepare failure");
                if let Some(failure_reason) = failure_reason {
                    message += &format!(", failure reason: {failure_reason:?}");
                }

                println!("{message}");

                Some(Err(SdvStatus::with_message(SdvStatusCode::Internal, message)))
            }
            _ => None,
        }
    }

    fn handle_update_progress(
        &self,
        update_progress: UpdateProgress,
    ) -> SdvResult<StatusUpdateResult> {
        if let Some(interrupt_threshold) = &self.interrupt_threshold {
            if update_progress.status_code >= interrupt_threshold.status_code
                && update_progress.percentage >= interrupt_threshold.percentage
            {
                println!();
                println!("Interrupt threshold met");
                return Ok(StatusUpdateResult::Complete);
            }
        }

        Ok(StatusUpdateResult::Wait)
    }

    fn should_ignore_update_state(&self, update_state: UpdateState) -> bool {
        update_state == UpdateState::READY
    }
}

struct ActivateCommandHandler {}

impl ActivateCommandHandler {
    fn new() -> Self {
        Self {}
    }
}

impl CommandHandler for ActivateCommandHandler {
    async fn handle_command(
        &mut self,
        rpc_client: Arc<UpdateManagerServiceClient>,
    ) -> SdvResult<()> {
        let result = rpc_client.Activate(&ActivateRequest { ..Default::default() }).await;

        println!("ActivateResponse received: {:#?}", result?);

        Ok(())
    }

    fn handle_update_state(
        &self,
        update_state: UpdateState,
        failure_reason: Option<FailureReason>,
    ) -> Option<SdvResult<StatusUpdateResult>> {
        match update_state {
            UpdateState::ACTIVATE_PRE_REBOOT => {
                println!("Activate pre-reboot started");

                Some(Ok(StatusUpdateResult::Wait))
            }
            UpdateState::ACTIVATE_PRE_REBOOT_COMPLETE => {
                println!();
                println!("Activate pre-reboot completed");

                Some(Ok(StatusUpdateResult::Complete))
            }
            UpdateState::ACTIVATE_PRE_REBOOT_FAILURE => {
                println!();

                let mut message = String::from("Activate pre-reboot failure");
                if let Some(failure_reason) = failure_reason {
                    message += &format!(", failure reason: {failure_reason:?}");
                }

                println!("{message}");

                Some(Err(SdvStatus::with_message(SdvStatusCode::Internal, message)))
            }
            _ => None,
        }
    }

    fn should_ignore_update_state(&self, update_state: UpdateState) -> bool {
        update_state == UpdateState::PREPARE_COMPLETE
    }
}

struct CommitCommandHandler {}

impl CommitCommandHandler {
    fn new() -> Self {
        Self {}
    }
}

impl CommandHandler for CommitCommandHandler {
    async fn handle_command(
        &mut self,
        rpc_client: Arc<UpdateManagerServiceClient>,
    ) -> SdvResult<()> {
        let result = rpc_client.Commit(&CommitRequest { ..Default::default() }).await;

        println!("CommitResponse received: {:#?}", result?);

        Ok(())
    }

    fn handle_update_state(
        &self,
        update_state: UpdateState,
        _failure_reason: Option<FailureReason>,
    ) -> Option<SdvResult<StatusUpdateResult>> {
        match update_state {
            UpdateState::COMMIT => {
                println!("Commit started");

                Some(Ok(StatusUpdateResult::Wait))
            }
            UpdateState::READY => {
                println!("Commit completed");

                Some(Ok(StatusUpdateResult::Complete))
            }
            _ => None,
        }
    }

    fn should_ignore_update_state(&self, update_state: UpdateState) -> bool {
        update_state == UpdateState::ACTIVATE_POST_REBOOT_COMPLETE
    }
}

struct ResumeCommandHandler {}

impl ResumeCommandHandler {
    fn new() -> Self {
        Self {}
    }
}

impl CommandHandler for ResumeCommandHandler {
    async fn handle_command(
        &mut self,
        rpc_client: Arc<UpdateManagerServiceClient>,
    ) -> SdvResult<()> {
        let result = rpc_client.Resume(&ResumeRequest { ..Default::default() }).await;

        println!("ResumeResponse received: {:#?}", result?);

        Ok(())
    }

    fn handle_update_state(
        &self,
        update_state: UpdateState,
        failure_reason: Option<FailureReason>,
    ) -> Option<SdvResult<StatusUpdateResult>> {
        match update_state {
            UpdateState::PREPARE => {
                println!("Update resumed");

                Some(Ok(StatusUpdateResult::Wait))
            }
            UpdateState::PREPARE_COMPLETE => {
                println!();
                println!("Prepare completed");

                Some(Ok(StatusUpdateResult::Complete))
            }
            UpdateState::PREPARE_FAILURE => {
                println!();

                let mut message = String::from("Prepare failure");
                if let Some(failure_reason) = failure_reason {
                    message += &format!(", failure reason: {failure_reason:?}");
                }

                println!("{message}");

                Some(Err(SdvStatus::with_message(SdvStatusCode::Internal, message)))
            }
            _ => None,
        }
    }

    fn should_ignore_update_state(&self, update_state: UpdateState) -> bool {
        update_state == UpdateState::PREPARE_SUSPEND_COMPLETE
    }
}

struct RollbackCommandHandler {}

impl RollbackCommandHandler {
    fn new() -> Self {
        Self {}
    }
}

impl CommandHandler for RollbackCommandHandler {
    async fn handle_command(
        &mut self,
        rpc_client: Arc<UpdateManagerServiceClient>,
    ) -> SdvResult<()> {
        let result = rpc_client.Rollback(&RollbackRequest { ..Default::default() }).await;

        println!("RollbackResponse received: {:#?}", result?);

        Ok(())
    }

    fn handle_update_state(
        &self,
        update_state: UpdateState,
        _failure_reason: Option<FailureReason>,
    ) -> Option<SdvResult<StatusUpdateResult>> {
        match update_state {
            UpdateState::PREPARE_ROLLBACK
            | UpdateState::ACTIVATE_PRE_REBOOT_ROLLBACK
            | UpdateState::ACTIVATE_POST_REBOOT_ROLLBACK => {
                println!("Rollback started");

                Some(Ok(StatusUpdateResult::Wait))
            }
            UpdateState::READY | UpdateState::ACTIVATE_POST_REBOOT_ROLLBACK_COMPLETE => {
                println!("Rollback completed");

                Some(Ok(StatusUpdateResult::Complete))
            }
            UpdateState::PREPARE_CANCEL => {
                println!("Cancelling prepare request");

                Some(Ok(StatusUpdateResult::Wait))
            }
            _ => None,
        }
    }

    fn should_ignore_update_state(&self, update_state: UpdateState) -> bool {
        [
            UpdateState::PREPARE,
            UpdateState::PREPARE_COMPLETE,
            UpdateState::PREPARE_FAILURE,
            UpdateState::PREPARE_SUSPEND_COMPLETE,
            UpdateState::ACTIVATE_PRE_REBOOT_COMPLETE,
            UpdateState::ACTIVATE_PRE_REBOOT_FAILURE,
            UpdateState::ACTIVATE_POST_REBOOT_ROLLBACK_COMPLETE,
        ]
        .contains(&update_state)
    }
}

struct SuspendCommandHandler {}

impl SuspendCommandHandler {
    fn new() -> Self {
        Self {}
    }
}

impl CommandHandler for SuspendCommandHandler {
    async fn handle_command(
        &mut self,
        rpc_client: Arc<UpdateManagerServiceClient>,
    ) -> SdvResult<()> {
        let result = rpc_client.Suspend(&SuspendRequest { ..Default::default() }).await;

        println!("SuspendResponse received: {:#?}", result?);

        Ok(())
    }

    fn handle_update_state(
        &self,
        update_state: UpdateState,
        _failure_reason: Option<FailureReason>,
    ) -> Option<SdvResult<StatusUpdateResult>> {
        match update_state {
            UpdateState::PREPARE_SUSPEND => {
                println!("Update suspending");

                Some(Ok(StatusUpdateResult::Wait))
            }
            UpdateState::PREPARE_SUSPEND_COMPLETE => {
                println!("Update suspended");

                Some(Ok(StatusUpdateResult::Complete))
            }
            _ => None,
        }
    }

    fn should_ignore_update_state(&self, update_state: UpdateState) -> bool {
        update_state == UpdateState::PREPARE
    }
}

struct Executor {
    receiver: Receiver<StatusUpdate>,
    rpc_client: Arc<UpdateManagerServiceClient>,
}

impl Executor {
    fn new(receiver: Receiver<StatusUpdate>, rpc_client: Arc<UpdateManagerServiceClient>) -> Self {
        Self { receiver, rpc_client }
    }

    async fn execute<T: CommandHandler>(
        &mut self,
        mut handler: T,
        skip_unsubscribe: bool,
    ) -> SdvResult<()> {
        self.rpc_client
            .SubscribeToStatusUpdates(&SubscribeToStatusUpdatesRequest::default())
            .await?;

        let command_result = handler.handle_command(self.rpc_client.clone()).await;

        if command_result.is_ok() {
            println!("Waiting on callback...");

            while let Some(status_update) = self.receiver.recv().await {
                let status_update_result = match status_update {
                    StatusUpdate::UpdateManagerStatus(update_manager_status) => {
                        match update_manager_status.update_state.enum_value() {
                            Ok(update_state) => {
                                if handler.should_ignore_update_state(update_state) {
                                    continue;
                                }

                                handler
                                    .handle_update_state(
                                        update_state,
                                        update_manager_status.failure_reason.into_option(),
                                    )
                                    .unwrap_or_else(|| {
                                        let message =
                                            format!("Unexpected update state: {update_state:?}");
                                        println!("\n{message}");

                                        Err(SdvStatus::with_message(
                                            SdvStatusCode::Internal,
                                            message,
                                        ))
                                    })
                            }
                            Err(val) => Err(SdvStatus::with_message(
                                SdvStatusCode::Internal,
                                format!("Unknown value for update state: {val}"),
                            )),
                        }
                    }
                    StatusUpdate::UpdateProgress(update_progress) => {
                        print!(
                            // Include a few extra spaces on the end to ensure the line gets
                            // cleared completely.
                            "\rStatus: {}, Progress: {:03.0}%  ",
                            update_progress.status_code,
                            update_progress.percentage * 100.0
                        );

                        let _ = std::io::stdout().flush();

                        handler.handle_update_progress(update_progress.into())
                    }
                    _ => Err(SdvStatus::with_message(
                        SdvStatusCode::Internal,
                        "Unexpected StatusUpdate",
                    )),
                };

                match status_update_result {
                    Ok(status_update_result) => {
                        if status_update_result == StatusUpdateResult::Complete {
                            break;
                        }
                    }
                    Err(_) => {
                        break;
                    }
                };
            }
        }

        if skip_unsubscribe {
            println!("Skipping unsubscribe");
        } else {
            let unsubscribe_result = self
                .rpc_client
                .UnsubscribeFromStatusUpdates(&UnsubscribeFromStatusUpdatesRequest::default())
                .await;

            if let Err(e) = unsubscribe_result {
                println!("Failed to unsusbcribe from status updates: {e:?}");
            }
        }

        command_result
    }
}

#[tokio::main]
async fn main() -> SdvResult<()> {
    let cli = Cli::parse();

    let fqin = ServiceFqin::builder()
        .sdv_vm_name("vm")
        .sdv_package_name("com.android.sdv.sample.update_manager.client")
        .service_bundle_name("UpdateManagerClient")
        .service_instance_name("instance1")
        .build()
        .map_err(derive!(SdvStatusCode::Internal, "Failed to create ServiceFqin"))?;

    let context_ref = ContextRef::create(fqin);
    let comms = Arc::new(SdvComms { context: context_ref });

    // Arbitrary limit, may be increased if needed
    const MAX_MESSAGES: usize = 10;
    let (sender, receiver) = channel(MAX_MESSAGES);
    let service_impl = Arc::new(UpdateManagerListenerServiceImpl::new(sender));

    let _update_manager_client: Arc<UpdateManagerClient> = Arc::new(
        UpdateManagerClient::builder()
            .set_comms(comms.clone())
            .set_server_com_android_sdv_update_manager_client_update_manager_listener_service(
                service_impl.clone(),
            )
            .build()
            .await
            .map_err(derive!(SdvStatusCode::Internal, "Failed to create UpdateManagerClient"))?,
    );

    let server_name = sdv::mw::UnitName::builder()
        .vm_name(comms.context.get_self_fqin().get_sdv_vm_name())
        .package_name("com.android.sdv.update_manager")
        .bundle_name("UpdateManagerAgent")
        .service_unit_name(UpdateManagerServiceClient::DEFAULT_UNIT_NAME)
        .build()
        .map_err(derive!(SdvStatusCode::Internal, "invalid server UnitName"))?;

    let attributes = sdv::mw::ClientAttributes::builder()
        .server_name(server_name)
        .client_options(ClientOptions::default())
        .build()
        .map_err(derive!(SdvStatusCode::Internal, "failed to build client attributes"))?;

    let transport = comms
        .create_client_transport(&attributes)
        .await
        .map_err(derive!(SdvStatusCode::Internal, "failed to create client transport"))?;

    let rpc_client: Arc<UpdateManagerServiceClient> =
        Arc::new(UpdateManagerServiceClient::new(transport));

    let mut executor = Executor::new(receiver, rpc_client.clone());
    let skip_unsubscribe = cli.skip_unsubscribe;

    match cli.command {
        Some(Commands::Status {}) => {
            let result = rpc_client.GetStatus(&GetStatusRequest::default()).await;

            println!("{:#?}", result?);
            Ok(())
        }
        Some(Commands::Prepare { command }) => {
            let pending_interrupt_action = match command {
                PrepareCommands::System { interrupt_action, .. } => interrupt_action,
                PrepareCommands::ServiceBundle { apex_path: _, boot_attempts: _ } => None,
            };
            let prepare_command_handler = PrepareCommandHandler::new(command);

            let prepare_result = executor.execute(prepare_command_handler, skip_unsubscribe).await;

            match pending_interrupt_action {
                Some(interrupt_action) => {
                    if prepare_result.is_err() {
                        prepare_result
                    } else {
                        println!("Requesting {interrupt_action:?}");
                        match interrupt_action {
                            InterruptAction::Rollback => {
                                executor
                                    .execute(RollbackCommandHandler::new(), skip_unsubscribe)
                                    .await
                            }
                            InterruptAction::Suspend => {
                                executor
                                    .execute(SuspendCommandHandler::new(), skip_unsubscribe)
                                    .await
                            }
                        }
                    }
                }
                None => prepare_result,
            }
        }
        Some(Commands::Activate {}) => {
            executor.execute(ActivateCommandHandler::new(), skip_unsubscribe).await
        }
        Some(Commands::Commit {}) => {
            executor.execute(CommitCommandHandler::new(), skip_unsubscribe).await
        }
        Some(Commands::Rollback {}) => {
            executor.execute(RollbackCommandHandler::new(), skip_unsubscribe).await
        }
        Some(Commands::UninstallApex { apex }) => {
            let mut apex_info_list = vec![];
            for name_at_version in &apex {
                let Some((name, version)) = name_at_version.rsplit_once('@') else {
                    return Err(SdvStatus::with_message(
                        SdvStatusCode::Internal,
                        format!(
                            "Invalid UninstallApex argument {name_at_version}, apex name and version must be divided by '@'"
                        ),
                    ));
                };

                match version.parse::<i64>() {
                    Ok(version_code) => apex_info_list.push(ApexInfo {
                        module_name: name.to_string(),
                        version_code,
                        ..Default::default()
                    }),
                    Err(e) => {
                        return Err(SdvStatus::with_message(
                            SdvStatusCode::Internal,
                            format!("Invalid version number in UninstallApex argument: {e}"),
                        ));
                    }
                }
            }
            let result = rpc_client
                .UninstallApex(&UninstallApexRequest {
                    apexes: apex_info_list,
                    ..Default::default()
                })
                .await;

            println!("UninstallApexResponse received: {:#?}", result?);
            Ok(())
        }
        Some(Commands::Suspend {}) => {
            executor.execute(SuspendCommandHandler::new(), skip_unsubscribe).await
        }
        Some(Commands::Resume {}) => {
            executor.execute(ResumeCommandHandler::new(), skip_unsubscribe).await
        }
        None => Ok(()),
    }
}
