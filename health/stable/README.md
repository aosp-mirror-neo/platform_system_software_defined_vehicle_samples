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

# Health Monitor Sample

Shows how a service can register its health configuration at the VM Health
Monitor and report heartbeats and how the VM Health Reports can be subscribed to
by the sample health monitoring service.

NOTE: The health monitored service bundle in this sample uses explicit
registration, for heartbeat aliveness monitoring. As of SDV2.0, this
method should only be used for advanced usecases, when custom monitoring
intervals, not linked to the bundles lifecyle (on_start, on_stop) are needed.
For sample code on how to configure a bundle for implicit aliveness monitoring,
see qos_monitoring sample:
`//system/software_defined_vehicle/samples/health/qos_monitoring`
( which, in addition to showcasing quality of service monitoring,
also showcases implicit aliveness monitoring).

## Setup and execution

1.  Setup environment

    ```bash
    source build/envsetup.sh
    lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
    m
    ```

2.  Run the device

    ```bash
    cvd create
    ```

    The health monitor is started by `init.rc`. The logcat will show the
    following output:

    ```bash
    sdv_hm  : main: Started VM Health Monitor
    ```

3.  Launch the monitored sample service

    ```bash
    adb root

    adb shell sdv_service_bundle start instance1:com.android.sdv.sample.oem.health.monitored.SampleHMBundle/first-instance
    ```

    At start, the service bundle registers at Health Monitor and starts
    publishing service heartbeats. The logcat output includes

    ```bash
    sdv_health_monitor: Register an SDV service bundle for health monitoring
    ...
    Registered health configuration: HealthConfiguration ...
    ...
    Published a heartbeat ServiceHeartbeat
    ...
    ```

4.  Launch the VM Health Monitoring service to see the VM health report

    -   See
        [samples/some_ip/virtual_ecu/src/samples/vehicle_health_monitor/README.md](/core_services/samples/some_ip/virtual_ecu/src/samples/vehicle_health_monitor/README.md)
        for instructions on how to run the Vehicle Health Monitoring service

    -   The health reports are printed to standard output as

    ```bash
    [INFO] Received health report.
    All monitored service bundles healthy? True
    All service bundles alive? True
    ```

5.  Stop both monitored and monitoring service bundles

    Vehicle Health Monitoring service

    ```bash
    Ctrl-C
    ```

    Monitored sevice `bash adb shell sdv_service_bundle create
    instance1:com.android.sdv.sample.oem.health.monitored.SampleHMBundle/first-instance`

    > **Note:** executing *sdv_service_bundle create* will call onStop of the
    > service bundle if and only if the service was already started. If not,
    > bundle will be launched and onCreate will be called. Please make sure that
    > the sample was running before invoking create.
