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

use log::{debug, error, info};
use sdv_comms::ContextRef;
use sdv_lifecycle_client::service_bundle::ServiceBundle;
use std::thread;

pub struct RlimitUnprivilegedBundle {
    _context: ContextRef,
}

impl ServiceBundle for RlimitUnprivilegedBundle {
    fn new(context: ContextRef) -> Self {
        debug!("RlimitUnprivilegedBundle::new() called");
        Self { _context: context }
    }

    fn on_start(&mut self) {
        debug!("RlimitUnprivilegedBundle::on_start() called");
        thread::spawn(|| {
            // Verify two-way dynamic nice value adjustment within rlimit_nice = 25 (ceiling -5).
            // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
            let res_nice_within = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, -5) };
            // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
            let cur_nice_within = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
            if res_nice_within != 0 || cur_nice_within != -5 {
                error!(
                    "RlimitUnprivilegedBundle: failed to raise nice value to -5 within rlimit ceiling!"
                );
                return;
            }

            // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
            let res_nice_lower = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 5) };
            // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
            let cur_nice_lower = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
            if res_nice_lower != 0 || cur_nice_lower != 5 {
                error!("RlimitUnprivilegedBundle: failed to lower nice value to 5!");
                return;
            }

            // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
            let res_nice_raise_again = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, -2) };
            // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
            let cur_nice_raise_again = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
            if res_nice_raise_again != 0 || cur_nice_raise_again != -2 {
                error!(
                    "RlimitUnprivilegedBundle: failed to raise nice value from 5 back up to -2 within rlimit ceiling!"
                );
                return;
            }

            // Verify two-way dynamic real-time priority adjustment within rlimit_rtprio = 10.
            let param_within = libc::sched_param { sched_priority: 5 };
            // SAFETY: Valid system call passing 0 for calling process and valid reference to sched_param.
            let res_rt_within =
                unsafe { libc::sched_setscheduler(0, libc::SCHED_FIFO, &param_within) };
            // SAFETY: Valid system call passing 0 for calling process.
            let cur_rt_within = unsafe { libc::sched_getscheduler(0) };
            if res_rt_within != 0 || cur_rt_within != libc::SCHED_FIFO {
                error!(
                    "RlimitUnprivilegedBundle: failed to set RT priority 5 within rlimit ceiling!"
                );
                return;
            }

            let param_other = libc::sched_param { sched_priority: 0 };
            // SAFETY: Valid system call dropping back to SCHED_OTHER (0).
            let res_rt_drop = unsafe { libc::sched_setscheduler(0, 0, &param_other) };
            // SAFETY: Valid system call passing 0 for calling process.
            let cur_rt_drop = unsafe { libc::sched_getscheduler(0) };
            if res_rt_drop != 0 || cur_rt_drop != 0 {
                error!("RlimitUnprivilegedBundle: failed to drop RT priority back to SCHED_OTHER!");
                return;
            }

            info!(
                "RlimitUnprivilegedBundle: successfully dynamically adjusted priorities within rlimits as expected (two-way adjustment verified)."
            );

            // Park the thread to keep the service bundle process alive.
            thread::park();
        });
    }

    fn on_stop(&mut self) {
        debug!("RlimitUnprivilegedBundle::on_stop() called");
    }
}
