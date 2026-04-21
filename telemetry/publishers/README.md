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

# Publisher Samples

This directory contains reference data source (publisher) implementations. The
references include Data Tunnel (Pub/Sub) based sources, RPC-based sources
(including sources generated via [SDV Middleware](../../middleware)), and data
sources which connect to the Telemetry service using the Telemetry Configurable
Publisher Registry API.

## How to use sample publishers

Skip steps 1 and 2 if you already have Cuttlefish VM running.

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

3.  Run the data source application.

    Choose sample data source and execute its binary on the device, for example:

    ```bash
    adb shell telemetry_sample_publisher
    ```

4.  Start logcat and see logs procuded by the publisher.

    ```bash
    adb logcat -s TelemetrySamplConfigPub
    ```

    `TelemetrySamplConfigPub` is the log tag used by the
    `telemetry_sample_publisher` binary.
