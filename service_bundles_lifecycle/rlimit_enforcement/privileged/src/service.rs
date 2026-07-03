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

pub struct RlimitPrivilegedBundle {
    _context: ContextRef,
}

impl ServiceBundle for RlimitPrivilegedBundle {
    fn new(context: ContextRef) -> Self {
        debug!("RlimitPrivilegedBundle::new() called");
        Self { _context: context }
    }

    fn on_start(&mut self) {
        debug!("RlimitPrivilegedBundle::on_start() called");
        thread::spawn(|| {
            // Attempt to set real-time priority 50 (above RLIMIT_RTPRIO ceiling of 10)
            let param = libc::sched_param { sched_priority: 50 };
            // SAFETY: Valid system call passing 0 for calling process and a valid reference to sched_param.
            let res_rt = unsafe { libc::sched_setscheduler(0, libc::SCHED_FIFO, &param) };
            if res_rt != 0 {
                let err = std::io::Error::last_os_error();
                error!("RlimitPrivilegedBundle: failed to set RT priority 50: {err}");
                return;
            }

            // Attempt to set nice value -15 (below RLIMIT_NICE ceiling of 25 / min -5)
            // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
            let res_nice = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, -15) };
            if res_nice != 0 {
                let err = std::io::Error::last_os_error();
                error!("RlimitPrivilegedBundle: failed to set nice value -15: {err}");
                return;
            }

            info!(
                "RlimitPrivilegedBundle: successfully applied RT priority 50 and nice -15 despite rlimits (CAP_SYS_NICE override verified)."
            );

            // Park the thread to keep the service bundle process alive.
            thread::park();
        });
    }

    fn on_stop(&mut self) {
        debug!("RlimitPrivilegedBundle::on_stop() called");
    }
}
