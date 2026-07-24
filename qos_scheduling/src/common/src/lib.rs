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

//! Common logic for QoS scheduling performance testing.

use log::info;
use sdv_service_bundles_scheduling_proto::sdv_service_bundles_scheduling::ThreadSchedulingConfiguration;
use std::hint::black_box;
use std::thread;
use std::time::{Duration, Instant};

/// A structure representing the scheduling attributes.
#[allow(non_camel_case_types)]
#[repr(C)]
pub struct sched_attr {
    /// Size of this structure.
    pub size: u32,
    /// Scheduling policy.
    pub sched_policy: u32,
    /// Scheduling flags.
    pub sched_flags: u64,
    /// Nice value for SCHED_OTHER and SCHED_BATCH.
    pub sched_nice: i32,
    /// Priority for real-time policies.
    pub sched_priority: u32,
    /// Runtime for SCHED_DEADLINE.
    pub sched_runtime: u64,
    /// Deadline for SCHED_DEADLINE.
    pub sched_deadline: u64,
    /// Period for SCHED_DEADLINE.
    pub sched_period: u64,
}

/// Flag indicating that child processes created by fork() should not inherit real-time scheduling policy.
pub const SCHED_FLAG_RESET_ON_FORK: u64 = 0x01;

/// Sets the scheduling policy for the current thread.
pub fn set_scheduling_policy(config: &ThreadSchedulingConfiguration) -> std::io::Result<()> {
    let sched_flags = config.flags.unwrap_or(0);

    let mut attr = sched_attr {
        size: std::mem::size_of::<sched_attr>() as u32,
        sched_policy: config.policy.unwrap_or(0),
        sched_flags,
        sched_nice: config.nice_value.unwrap_or(0),
        sched_priority: config.priority.unwrap_or(0),
        sched_runtime: config.runtime.unwrap_or(0),
        sched_deadline: config.deadline.unwrap_or(0),
        sched_period: config.period.unwrap_or(0),
    };

    // SAFETY: gettid() is always safe.
    let tid = unsafe { libc::gettid() };
    // SAFETY: sched_attr is valid for duration of the call
    let ret = unsafe {
        libc::syscall(
            libc::SYS_sched_setattr,
            tid,
            &mut attr as *mut sched_attr,
            0, /* flags */
        )
    };
    if ret != 0 {
        let err = std::io::Error::last_os_error();
        log::error!("Failed to set scheduling policy for thread {}: {}", tid, err);
        Err(err)
    } else {
        info!("Successfully set scheduling policy for thread {}", tid);
        Ok(())
    }
}

/// Runs a scheduling performance test.
/// Spawns 10 threads, each increments a counter for 10 seconds.
/// Returns the total number of thousands of iterations performed across all threads.
pub fn run_scheduling_performance_test(config: Option<ThreadSchedulingConfiguration>) -> i32 {
    let num_threads = 10;
    let duration = Duration::from_secs(10);
    let mut handles = Vec::with_capacity(num_threads);

    info!("Starting scheduling performance test with {} threads for {:?}", num_threads, duration);

    for _i in 0..num_threads {
        let config_clone = config.clone();
        handles.push(thread::spawn(move || {
            if let Some(config) = config_clone {
                let _ = set_scheduling_policy(&config);
            }

            let start = Instant::now();
            let mut thousands_count = 0;
            loop {
                // Inner loop of 1000 iterations to minimize deadline check overhead
                for _ in 0..1000 {
                    black_box(thousands_count); // Dummy work
                }
                thousands_count += 1;

                if start.elapsed() >= duration {
                    break;
                }
            }
            thousands_count
        }));
    }

    let mut total_thousands = 0;
    for handle in handles {
        match handle.join() {
            Ok(count) => total_thousands += count,
            Err(e) => {
                log::error!("Thread panicked: {:?}", e);
            }
        }
    }

    info!("Total scheduling performance test result: {} units", total_thousands);
    total_thousands
}
