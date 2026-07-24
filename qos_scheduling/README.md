# QoS Scheduling Sample

This sample demonstrates the use of Quality of Service (QoS) scheduling profiles in a Software Defined Vehicle (SDV) environment. It measures the performance of a CPU-intensive task when executed under different scheduling profiles.

## Overview

The sample consists of five service bundles:

1. **PerformanceTesterNormal**: Executes a CPU benchmark under the default *NORMAL* preset (`nice 0`).
2. **PerformanceTesterElevated**: Executes a CPU benchmark under the *ELEVATED* preset (`nice -10`).
3. **PerformanceTesterRealtime**: Executes a CPU benchmark under the *CUSTOM* preset (`is_privileged: true`). Demonstrates privilege override (`CAP_SYS_NICE`) by successfully applying real-time priority (`SCHED_FIFO`, priority 50) and verifies `SCHED_FLAG_RESET_ON_FORK` behavior via a child process fork.
4. **PolicyOffender**: Executes under the *NORMAL* preset (`rlimit_nice: 20` / min nice `0`, `rlimit_rtprio: 0`) and demonstrates boundary enforcement by showing that attempts to set real-time priority (`SCHED_FIFO`) or raise nice below the ceiling (`nice -5`) fail with `Operation not permitted (os error 1)` / `EPERM`.
5. **PerformanceTester**: A client service that invokes the benchmarks across all four profiles and reports comparative speedups.

Each CPU benchmark runs with 10 threads for 10 seconds, reporting total iterations and comparative performance ratios.

## How to use

1. Set the orchestrator configuration path to the sample's orchestration config:

    ```bash
    adb root
    adb shell setprop persist.sdv.orchestrator_config_path /etc/orch/vm_qos_scheduling_orch_config.textproto
    ```

2. Reboot the device:

    ```bash
    adb reboot
    ```

3. Observe the logs:

    ```bash
    adb logcat | grep qos
    ```

## Example output

You should see logs indicating the start and result of each test, as well as a comparison:

```bash
sdv_sample_qos_common: Starting scheduling performance test with 10 threads for 10s
sdv_sample_qos_common: Total scheduling performance test result: 101139298 units
sdv_sample_qos_common: Total scheduling performance test result: 11494645 units
sdv_lm_performance_tester: Normal: 11.5M, Elevated: 101.1M (Elevated is 8.80x faster)
```
