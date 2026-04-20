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

# Sample Vendor Client Application

This directory contains vendor client application which communicates with the
telemetry service using ABI stable C APIs.

## Telemetry Service

The telemetry service is written using Rust and uses Tokio Runtime to handle
asynchronous API calls. It implements the AIDL-generated trait defined in
`ITelemetryService.aidl`. The service is registered as an async Binder service
using the `sdv_telemetry_service_agent` executable.

## How to Use Sample Telemetry Client Application

1.  Lunch your preferred target.

    Core:

    ```bash
    lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
    ```

    IVI:

    ```bash
    lunch sdv_ivi_cf-trunk_staging-userdebug
    ```

2.  Create Cuttlefish VM.

    ```bash
    cvd create
    adb root
    ```

3.  Upload metrics configuration.

    Push **each** metrics configuration to the VM either in binary format or as
    textproto following legacy proto2 format. You can find sample metrics
    configuration in [sample_protos](sample_protos) directory.

    ```bash
    adb push [config-path-on-host] /data/local/tmp/[config-file-name]
    ```

4.  Start logcat.

    ```bash
    adb logcat | grep -i 'telemetry'
    ```

5.  Run sample telemetry client application.

    Open new terminal window and start sample telemetry client application with
    the paths to each config **on the VM** (e.g.
    `/data/local/tmp/metrics_config.textproto`):

    ```bash
    adb shell telemetry_rust_c_client <path_to_config> ... <path_to_config>
    ```

6.  Check the logs.

    For each passed metrics config you should see logs about the success/failure
    of adding and activating the config similar to the following logs.

    ```bash
    SdvTelemetryService: sdv_telemetry: addMetricsConfig: MetricsConfig { ... }

    SdvTelemetryService: sdv_telemetry: activateMetricsConfig: ...
    ```
