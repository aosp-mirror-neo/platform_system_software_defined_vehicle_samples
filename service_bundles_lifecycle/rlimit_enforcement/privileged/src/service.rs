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

use log::{debug, error, info, warn};
use sdv_comms::ContextRef;
use sdv_lifecycle_client::service_bundle::ServiceBundle;
use tokio_util::sync::CancellationToken;

// Constants for tested priorities
const TARGET_RT_PRIO: i32 = 50;
const TARGET_NICE_VALUE: i32 = -15;

pub struct RlimitPrivilegedBundle {
    _context: ContextRef,
    cancellation_token: Option<CancellationToken>,
}

impl ServiceBundle for RlimitPrivilegedBundle {
    fn new(context: ContextRef) -> Self {
        info!("RlimitPrivilegedBundle::new() called");
        Self { _context: context, cancellation_token: None }
    }

    fn on_start(&mut self) {
        info!("RlimitPrivilegedBundle::on_start() called");

        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());

        let Ok(runtime) =
            tokio::runtime::Builder::new_current_thread().enable_time().enable_io().build()
        else {
            error!("RlimitPrivilegedBundle: failed to build tokio runtime!");
            return;
        };

        info!("RlimitPrivilegedBundle: spawning execution thread...");
        let _ = std::thread::spawn(move || {
            runtime.block_on(async move {
                if let Err(e) = rlimit_privileged_main() {
                    error!("RlimitPrivilegedBundle verification failed: {e:?}");
                    return;
                }
                debug!("RlimitPrivilegedBundle verification complete, waiting for cancellation token...");
                cancellation_token.cancelled().await;
                info!("RlimitPrivilegedBundle cancellation token triggered, shutting down event loop.");
            });
            drop(runtime);
        });
    }

    fn on_stop(&mut self) {
        info!("RlimitPrivilegedBundle::on_stop() called");
        if let Some(cancellation_token) = self.cancellation_token.as_mut() {
            cancellation_token.cancel();
            self.cancellation_token = None;
        } else {
            warn!("RlimitPrivilegedBundle: cancellation token was missing on_stop");
        }
    }
}

fn rlimit_privileged_main() -> anyhow::Result<()> {
    info!("RlimitPrivilegedBundle: executing verification checks...");

    // Verify that the newly spawned thread has scheduling attributes reset to default
    // (nice=0, policy=SCHED_OTHER) by the Linux kernel because SBR applied
    // SCHED_FLAG_RESET_ON_FORK at bundle startup, even though the parent process
    // started at nice=-5.
    const SCHED_OTHER: i32 = 0;

    // In POSIX/Linux, `getpriority` legitimately returns -1 for a nice value of -1 as well as
    // on error. To disambiguate between a valid nice value of -1 and a syscall failure, we reset
    // `errno` to 0 prior to calling `getpriority` (per `man 2 getpriority`).
    // SAFETY: `__errno` returns a valid pointer to the thread-local `errno` variable on Android/Linux.
    unsafe { *libc::__errno() = 0 };
    // SAFETY: Valid system call querying calling thread's nice value.
    let initial_nice = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
    if initial_nice == -1 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() != Some(0) {
            error!("RlimitPrivilegedBundle: failed to get nice value: {err}");
        }
    }

    // Unlike `getpriority`, `sched_getscheduler` returns non-negative policy values on success
    // (SCHED_OTHER = 0, SCHED_FIFO = 1, etc.), so any negative return value (`< 0`) unambiguously
    // indicates a syscall failure without needing to pre-clear `errno`.
    // SAFETY: Valid system call querying calling thread's scheduler policy.
    let initial_policy = unsafe { libc::sched_getscheduler(0) };
    if initial_policy < 0 {
        let err = std::io::Error::last_os_error();
        error!("RlimitPrivilegedBundle: failed to get scheduler policy: {err}");
    }
    info!("RlimitPrivilegedBundle: initial_policy={initial_policy}, initial_nice={initial_nice}");
    if initial_policy == SCHED_OTHER && initial_nice == 0 {
        info!(
            "RlimitPrivilegedBundle: verified reset_on_fork reset thread priority (policy=SCHED_OTHER, nice=0)."
        );
    } else {
        warn!(
            "RlimitPrivilegedBundle: initial thread scheduling mismatch: policy={initial_policy}, thread_nice={initial_nice}"
        );
    }

    // Attempt to set real-time priority (above RLIMIT_RTPRIO ceiling of 10)
    debug!(
        "RlimitPrivilegedBundle: attempting sched_setscheduler(SCHED_FIFO, priority={TARGET_RT_PRIO})"
    );
    let param = libc::sched_param { sched_priority: TARGET_RT_PRIO };
    // SAFETY: Valid system call passing 0 for calling process and a valid reference to sched_param.
    let res_rt = unsafe { libc::sched_setscheduler(0, libc::SCHED_FIFO, &param) };
    debug!("RlimitPrivilegedBundle: sched_setscheduler result={res_rt}");
    if res_rt != 0 {
        let err = std::io::Error::last_os_error();
        error!("RlimitPrivilegedBundle: failed to set RT priority {TARGET_RT_PRIO}: {err}");
        anyhow::bail!("failed to set RT priority {TARGET_RT_PRIO}");
    }

    // Attempt to set nice value (below RLIMIT_NICE ceiling of 25 / min -5)
    debug!("RlimitPrivilegedBundle: attempting setpriority({TARGET_NICE_VALUE})");
    // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
    let res_nice = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, TARGET_NICE_VALUE) };
    debug!("RlimitPrivilegedBundle: setpriority result={res_nice}");
    if res_nice != 0 {
        let err = std::io::Error::last_os_error();
        error!("RlimitPrivilegedBundle: failed to set nice value {TARGET_NICE_VALUE}: {err}");
        anyhow::bail!("failed to set nice value {TARGET_NICE_VALUE}");
    }

    info!(
        "RlimitPrivilegedBundle: successfully applied RT priority {TARGET_RT_PRIO} and nice {TARGET_NICE_VALUE} despite rlimits (CAP_SYS_NICE override verified)."
    );

    Ok(())
}
