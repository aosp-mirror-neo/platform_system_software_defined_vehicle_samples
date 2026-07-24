/*
 * Copyright (C) 2024 The Android Open Source Project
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

use log::debug;
use nix::sched::{CpuSet, sched_setaffinity};
use nix::unistd::Pid;
use sdv_comms::ContextRef;
use std::thread;
use std::time::Duration;

use sdv_lifecycle_client::service_bundle::ServiceBundle;
// A protobuf representation of the scheduling configuration file.
use sdv_service_bundles_scheduling_proto::sdv_service_bundles_scheduling::{
    DeadlineSchedulingConfiguration, ThreadSchedulingConfiguration,
};

const THREAD_NAME: &str = "execution-thread";

/// Sample implementation of the [sdv_lifecycle_client::service_bundle::ServiceBundle] interface
/// that creates a new thread and sets deadline scheduling and CPU affinity parameters for it.
/// Sample uses unsafe native API for setting deadline scheduling parameters and *nix crate that provides
/// safe wrappers for setting CPU affinity parameters.
pub struct DeadlineSchedulingBundle {
    context: ContextRef,
}

impl ServiceBundle for DeadlineSchedulingBundle {
    /// Creates new instance of the service bundle.
    fn new(context: ContextRef) -> DeadlineSchedulingBundle {
        debug!("DeadlineSchedulingServiceBundle::new() called");
        DeadlineSchedulingBundle { context }
    }

    fn on_start(&mut self) {
        debug!("DeadlineSchedulingServiceBundle::on_start() called");

        let config = self.get_scheduling_config();
        let _ = thread::Builder::new().name("sched_thread".to_string()).spawn(move || {
            Self::set_deadline_scheduling_parameters_if_set(&config);
            Self::set_cpu_affinity_parameters_if_set(&config);

            // we keep the thread running to allow thread to be inspected
            // by command line tools like taskset or chrt
            thread::sleep(Duration::from_secs(60 * 60));
        });
    }

    fn on_stop(&mut self) {
        debug!("DeadlineSchedulingServiceBundle::on_stop() called");
    }
}

impl DeadlineSchedulingBundle {
    fn set_deadline_scheduling_parameters_if_set(config: &ThreadSchedulingConfiguration) {
        if config.policy.is_none() {
            return;
        }

        debug!("Setting thread scheduling parameters with config {config:?}");

        let mut attr = sched_attr::default();
        attr.set_config(config);
        debug!("New scheduling policy with attributes: {attr:#?}");
        // SAFETY: we pass a valid non null pointer to the sched_attr which is only used for the duration of the call
        let result = unsafe {
            // system call to set scheduling policy and attributes, see https://man7.org/linux/man-pages/man2/sched_setattr.2.html
            // passing 0 as thread pid means the call is applied to the calling thread
            libc::syscall(libc::SYS_sched_setattr, 0, &mut attr as *mut sched_attr, 0)
        };
        debug!(
            "Setting thread scheduling parameters result: {result}, errno: {}",
            std::io::Error::last_os_error()
        );
    }

    /// Setting CPU affinity parameters if they are defined in configuration
    /// Please note that affinity parameters can't be set together with SCHED_DEADLINE
    /// scheduling policy.
    fn set_cpu_affinity_parameters_if_set(config: &ThreadSchedulingConfiguration) {
        if config.cpu_affinity_ids.is_empty() {
            return;
        }

        debug!("Setting CPU affinity parameters with config {config:?}");

        let mut new_affinity = CpuSet::new();
        for cpu in &config.cpu_affinity_ids {
            debug!("Set CPU # {cpu}");
            let _result = new_affinity.set(*cpu as usize);
        }
        debug!("New affinity: {new_affinity:#?}");
        // *nix crate provides safe wrappers for sched_setaffinity function, see https://man7.org/linux/man-pages/man2/sched_setaffinity.2.html
        // passing 0 as thread pid means the call is applied to the calling thread
        let result = sched_setaffinity(Pid::from_raw(0), &new_affinity);
        debug!("Setting CPU affinity result: {result:?}");
    }

    fn get_scheduling_config(&self) -> ThreadSchedulingConfiguration {
        // Panicking is not the best way to manage errors, but we assume here, that
        // if the exact thread configuration is missing, we can not proceed at all.
        self.get_all_scheduling_configs()
            .thread_scheduling_configuration
            .iter()
            .find(|value| value.0 == THREAD_NAME)
            .map(|value| value.1)
            .unwrap_or_else(|| panic!("No metadata found for thread: {THREAD_NAME}"))
            .clone()
    }

    fn get_all_scheduling_configs(&self) -> DeadlineSchedulingConfiguration {
        // Unwrapping and panicking is not the best way to manage errors,
        // but we assume here, that the scheduling configuration is mandatory for execution.
        sdv_service_bundles_scheduling::get_scheduling_configuration(&self.context.get_self_fqin())
            .unwrap_or_else(|e| panic!("No scheduling configuration found in metadata: {e:?}"))
    }
}

impl Drop for DeadlineSchedulingBundle {
    fn drop(&mut self) {
        debug!("DeadlineSchedulingServiceBundle::drop() called");
    }
}

// Native scheduling attributes, see https://man7.org/linux/man-pages/man2/sched_setattr.2.html
#[repr(C)]
#[derive(Debug)]
pub struct sched_attr {
    pub size: u32,

    pub sched_policy: u32,
    pub sched_flags: u64,
    pub sched_nice: i32,

    pub sched_priority: u32,

    pub sched_runtime: u64,
    pub sched_deadline: u64,
    pub sched_period: u64,

    pub sched_util_min: u32,
    pub sched_util_max: u32,
}

impl sched_attr {
    pub fn default() -> Self {
        Self {
            size: std::mem::size_of::<sched_attr>() as u32,
            sched_policy: 0,
            sched_flags: 0,
            sched_nice: 0,
            sched_priority: 0,
            sched_runtime: 0,
            sched_deadline: 0,
            sched_period: 0,
            sched_util_min: 0,
            sched_util_max: 0,
        }
    }

    pub fn set_config(&mut self, config: &ThreadSchedulingConfiguration) {
        if let Some(value) = config.policy {
            self.sched_policy = value;
        }
        if let Some(value) = config.flags {
            self.sched_flags = value;
        }
        if let Some(value) = config.nice_value {
            self.sched_nice = value;
        }
        if let Some(value) = config.priority {
            self.sched_priority = value;
        }
        if let Some(value) = config.runtime {
            self.sched_runtime = value;
        }
        if let Some(value) = config.deadline {
            self.sched_deadline = value;
        }
        if let Some(value) = config.period {
            self.sched_period = value;
        }
    }
}
