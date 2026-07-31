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

// Constants for tested priorities and rlimit ceilings
const TARGET_NICE_RAISE_WITHIN: i32 = -5;
const TARGET_NICE_LOWER: i32 = 5;
const TARGET_NICE_RAISE_AGAIN: i32 = -2;
const TARGET_RT_PRIO_WITHIN: i32 = 5;

pub struct RlimitUnprivilegedBundle {
    _context: ContextRef,
    cancellation_token: Option<CancellationToken>,
}

impl ServiceBundle for RlimitUnprivilegedBundle {
    fn new(context: ContextRef) -> Self {
        info!("RlimitUnprivilegedBundle::new() called");
        Self { _context: context, cancellation_token: None }
    }

    fn on_start(&mut self) {
        info!("RlimitUnprivilegedBundle::on_start() called");

        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());

        let Ok(runtime) =
            tokio::runtime::Builder::new_current_thread().enable_time().enable_io().build()
        else {
            error!("RlimitUnprivilegedBundle: failed to build tokio runtime!");
            return;
        };

        info!("RlimitUnprivilegedBundle: spawning execution thread...");
        let _ = std::thread::spawn(move || {
            runtime.block_on(async move {
                if let Err(e) = rlimit_unprivileged_main() {
                    error!("RlimitUnprivilegedBundle verification failed: {e:?}");
                    return;
                }
                debug!("RlimitUnprivilegedBundle verification complete, waiting for cancellation token...");
                cancellation_token.cancelled().await;
                info!("RlimitUnprivilegedBundle cancellation token triggered, shutting down event loop.");
            });
            drop(runtime);
        });
    }

    fn on_stop(&mut self) {
        info!("RlimitUnprivilegedBundle::on_stop() called");
        if let Some(cancellation_token) = self.cancellation_token.as_mut() {
            cancellation_token.cancel();
            self.cancellation_token = None;
        } else {
            warn!("RlimitUnprivilegedBundle: cancellation token was missing on_stop");
        }
    }
}

fn rlimit_unprivileged_main() -> anyhow::Result<()> {
    info!("RlimitUnprivilegedBundle: executing verification checks...");

    // 1. Verify raising nice value within rlimit_nice = 25 (ceiling -5).
    debug!("RlimitUnprivilegedBundle: attempting setpriority({TARGET_NICE_RAISE_WITHIN})");
    // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
    let res_nice_within =
        unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, TARGET_NICE_RAISE_WITHIN) };
    // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
    let cur_nice_within = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
    debug!(
        "RlimitUnprivilegedBundle: setpriority({TARGET_NICE_RAISE_WITHIN}) result={res_nice_within}, cur_nice={cur_nice_within}"
    );
    if res_nice_within != 0 || cur_nice_within != TARGET_NICE_RAISE_WITHIN {
        let err = std::io::Error::last_os_error();
        error!(
            "RlimitUnprivilegedBundle: failed to raise nice value to {TARGET_NICE_RAISE_WITHIN} within rlimit ceiling! res={res_nice_within}, cur={cur_nice_within}, err={err}"
        );
        anyhow::bail!("failed to raise nice value to {TARGET_NICE_RAISE_WITHIN}");
    }

    // 2. Verify lowering nice value to 5.
    debug!("RlimitUnprivilegedBundle: attempting setpriority({TARGET_NICE_LOWER})");
    // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
    let res_nice_lower = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, TARGET_NICE_LOWER) };
    // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
    let cur_nice_lower = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
    debug!(
        "RlimitUnprivilegedBundle: setpriority({TARGET_NICE_LOWER}) result={res_nice_lower}, cur_nice={cur_nice_lower}"
    );
    if res_nice_lower != 0 || cur_nice_lower != TARGET_NICE_LOWER {
        let err = std::io::Error::last_os_error();
        error!(
            "RlimitUnprivilegedBundle: failed to lower nice value to {TARGET_NICE_LOWER}! res={res_nice_lower}, cur={cur_nice_lower}, err={err}"
        );
        anyhow::bail!("failed to lower nice value to {TARGET_NICE_LOWER}");
    }

    // 3. Verify raising nice value back up to -2.
    debug!("RlimitUnprivilegedBundle: attempting setpriority({TARGET_NICE_RAISE_AGAIN})");
    // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
    let res_nice_raise_again =
        unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, TARGET_NICE_RAISE_AGAIN) };
    // SAFETY: Valid system call passing PRIO_PROCESS and 0 for calling process.
    let cur_nice_raise_again = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
    debug!(
        "RlimitUnprivilegedBundle: setpriority({TARGET_NICE_RAISE_AGAIN}) result={res_nice_raise_again}, cur_nice={cur_nice_raise_again}"
    );
    if res_nice_raise_again != 0 || cur_nice_raise_again != TARGET_NICE_RAISE_AGAIN {
        let err = std::io::Error::last_os_error();
        error!(
            "RlimitUnprivilegedBundle: failed to raise nice value from {TARGET_NICE_LOWER} back up to {TARGET_NICE_RAISE_AGAIN} within rlimit ceiling! res={res_nice_raise_again}, cur={cur_nice_raise_again}, err={err}"
        );
        anyhow::bail!("failed to raise nice value back up to {TARGET_NICE_RAISE_AGAIN}");
    }

    // 4. Verify setting RT priority 5 within rlimit_rtprio = 10.
    debug!(
        "RlimitUnprivilegedBundle: attempting sched_setscheduler(SCHED_FIFO, priority={TARGET_RT_PRIO_WITHIN})"
    );
    let param_within = libc::sched_param { sched_priority: TARGET_RT_PRIO_WITHIN };
    // SAFETY: Valid system call passing 0 for calling process and valid reference to sched_param.
    let res_rt_within = unsafe { libc::sched_setscheduler(0, libc::SCHED_FIFO, &param_within) };
    // SAFETY: Valid system call passing 0 for calling process.
    let cur_rt_within = unsafe { libc::sched_getscheduler(0) };
    debug!(
        "RlimitUnprivilegedBundle: sched_setscheduler(SCHED_FIFO, {TARGET_RT_PRIO_WITHIN}) result={res_rt_within}, cur_policy={cur_rt_within}"
    );
    if res_rt_within != 0 || cur_rt_within != libc::SCHED_FIFO {
        let err = std::io::Error::last_os_error();
        error!(
            "RlimitUnprivilegedBundle: failed to set RT priority {TARGET_RT_PRIO_WITHIN} within rlimit ceiling! res={res_rt_within}, cur_policy={cur_rt_within}, err={err}"
        );
        anyhow::bail!("failed to set RT priority {TARGET_RT_PRIO_WITHIN}");
    }

    // 5. Verify dropping RT priority back to SCHED_OTHER.
    debug!("RlimitUnprivilegedBundle: attempting sched_setscheduler(SCHED_OTHER, priority=0)");
    let param_other = libc::sched_param { sched_priority: 0 };
    // SAFETY: Valid system call dropping back to SCHED_OTHER (0).
    let res_rt_drop = unsafe { libc::sched_setscheduler(0, 0, &param_other) };
    // SAFETY: Valid system call passing 0 for calling process.
    let cur_rt_drop = unsafe { libc::sched_getscheduler(0) };
    debug!(
        "RlimitUnprivilegedBundle: sched_setscheduler(SCHED_OTHER, 0) result={res_rt_drop}, cur_policy={cur_rt_drop}"
    );
    if res_rt_drop != 0 || cur_rt_drop != 0 {
        let err = std::io::Error::last_os_error();
        error!(
            "RlimitUnprivilegedBundle: failed to drop RT priority back to SCHED_OTHER! res={res_rt_drop}, cur_policy={cur_rt_drop}, err={err}"
        );
        anyhow::bail!("failed to drop RT priority back to SCHED_OTHER");
    }

    info!(
        "RlimitUnprivilegedBundle: successfully dynamically adjusted priorities within rlimits as expected (two-way adjustment verified)."
    );

    Ok(())
}
