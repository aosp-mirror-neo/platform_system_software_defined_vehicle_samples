<!--
  Copyright (C) 2026 The Android Open Source Project

  Licensed under the Apache License, Version 2.0 (the "License");
  you may not use this file except in compliance with the License.
  You may obtain a copy of the License at

      http://www.apache.org/licenses/LICENSE-2.0

  Unless required by applicable law or agreed to in writing, software
  distributed under the License is distributed on an "AS IS" BASIS,
  WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
  See the License for the specific language governing permissions and
  limitations under the License.
-->

# Rlimit Enforcement and Privilege Override Sample in Rust

This sample demonstrates how the SDV Lifecycle Manager enforces resource limits (`RLIMIT_NICE` and `RLIMIT_RTPRIO`) on unprivileged service bundles while allowing privileged service bundles (`is_privileged: true`) to override rlimit ceilings via `CAP_SYS_NICE`.

Warning: This sample and its associated `lifecycle_test_presets.textproto` configuration are intended strictly for testing and demonstrating various rlimit edge cases and Linux kernel capability overrides. They are **not intended for production deployment**. For production builds, OEMs should define domain-specific resource ceilings tailored to their vehicle architecture and safety requirements.

## Sample Architecture

The sample consists of two service bundles:

1. `RlimitPrivilegedTestBundle`: Configured with the `PRIVILEGED_RLIMIT_TEST` preset (`is_privileged: true`). It verifies that `CAP_SYS_NICE` allows setting real-time priority (`SCHED_FIFO` priority 50) and negative nice values (`-15`) even when restrictive rlimits are configured.
2. `RlimitUnprivilegedTestBundle`: Configured with the `UNPRIVILEGED_RLIMIT_TEST` preset (`is_privileged: false`, `rlimit_nice: 25` / min nice `-5`, `rlimit_rtprio: 10`). It verifies that unprivileged threads can dynamically raise and lower their priority both ways at runtime (`setpriority` up and down between `-5`, `+5`, and `-2`, plus `sched_setscheduler` between `SCHED_FIFO` `5` and `SCHED_OTHER` `0`) across those boundaries.

## Running Automated E2E Test

An automated end-to-end test is provided in `platform_testing/tests/sdv/e2e_tests/service_bundles_lifecycle/rlimits_scheduling/sdv_e2e_service_bundle_rlimits_scheduling_test.py`.

In CI or local testing, launch the emulator with the extra kernel command line parameter setting the boot property to point to the test presets file:

```bash
# When launching cuttlefish:
cvd create --extra_kernel_cmdline="androidboot.sdv.lifecycle.config_path=/system/etc/scheduling/lifecycle_test_presets.textproto"

# Run the test:
atest SdvE2EServiceBundleRlimitsSchedulingTest
```
