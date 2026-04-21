<!--
  Copyright (C) 2024 The Android Open Source Project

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

# Service Bundles Registry sample(s)

The main focus of the sample(s) to showcase SDV Service Bundles
binaries/libraries definition and related metadata in the OEM APEXes.

## Apexes and service bundles overview

This sample folder contains several service bundles packed in different apexes:

-   `service bundle C++`: with the minimum amount of data and no SOA
    dependencies,
-   `service bundle Rust`: with the minimum amount of data and no SOA
    dependencies,
-   `apex_with_one_service_bundle_cpp`: contains C++ service bundle with proto
    manifest,
-   `apex_with_one_service_bundle_rust`: contains Rust service bundle with proto
    manifest,
-   `apex_with_two_service_bundles_cpp_rust`: contains two service bundles: Rust
    and C++.

## Folders overview

-   `apex_with_one_service_bundle_cpp`: apex with one C++ service bundle and
    protobuf manifest,
-   `apex_with_one_service_bundle_rust`: apex with one Rust service bundle and
    protobuf manifest,
-   `apex_with_two_service_bundles_cpp_rust`: apex with Rust and C++ service
    bundles with custom metadata,
-   `common`: common files for all this sample(s) service bundles,
    -   `common/apex_key`: keys generated for apexes packaging,
    -   `common/apex_linker_config`: linker configuration to enable loading
        library from apex,
    -   `common/service_bundle_library_cpp`: C++ bundle library(-ies),
    -   `common/service_bundle_library_rust`: Rust bundle library(-ies).

## Build

Warning: all the apexes above are part of the system Core image and available on
VM startup.

```bash
source build/envsetup.sh
lunch aosp_cf_x86_64_sdv_core-userdebug
m
```

## Test

Warning: We may move/add the test instruction to each package when we have more
complex examples.

1.  Launch SDV device.

    ```bash
    cvd create
    # Expect tons of logs finishing by "Virtual device booted successfully"
    ```

2.  Start the shell as root on the virtual device.

    ```bash
    adb root
    # Expected "restarting adbd as root"
    ```

3.  Check that apexes are mounted.

    ```bash
    adb shell ls /apex/com.android.sdv.sample.service_bundles_registry.apex_with_one_service_bundle_cpp/lib64 | grep service_bundle_cpp || echo 'Bundle NOT FOUND'
    # Expected "libservice_bundle_cpp_for_service_bundles_registry.so"

    adb shell ls /apex/com.android.sdv.sample.service_bundles_registry.apex_with_one_service_bundle_rust/lib64 | grep service_bundle_rust || echo 'Bundle NOT FOUND'
    # Expected "libservice_bundle_rust_for_service_bundles_registry.so"
    ```

4.  Check that the Service Bundles Registry Agent is registered as a Binder
    service.

    ```bash
    # Checks that IRegistry is available in the system.
    adb shell service list | grep IRegistry || echo 'Binder is not registered'
    # Expected "google.sdv.service_bundles_registry.IRegistry/default: [google.sdv.service_bundles_registry.IRegistry]"
    ```

5.  Check that Service Bundles are loaded and available for Agents.

    ```bash
    # Emulates IRegistry::getServiceBundles()
    adb shell service call google.sdv.service_bundles_registry.IRegistry/default 1  | grep -A 10 "Result: Parcel" || echo 'NO metadata FOUND'
    # Expected "Result: Parcel("
    ```

6.  Trigger the C++ sample service bundle binary (protobuf manifest).

    ```bash
    # Start SampleCppForServiceBundlesRegistry
    adb shell sdv_service_bundle start local-vm:com.android.sdv.sample.service_bundles_registry.apex_with_one_service_bundle_cpp.SampleCppForServiceBundlesRegistry/instance-1
    # Expected "Service bundle successfully created"
    adb logcat -d | grep lifecycle_manager: | grep SampleCppForServiceBundlesRegistry
    # Expected "Executing 'SampleCppForServiceBundlesRegistry' [with ServiceFqin { sdvVmName: "local-vm", sdvPackageName: "com.android.sdv.sample.service_bundles_registry.apex_with_one_service_bundle_cpp", serviceBundleName: "SampleCppForServiceBundlesRegistry", serviceInstanceName: "instance-1" }] as library from /apex/com.android.sdv.sample.service_bundles_registry.apex_with_one_service_bundle_cpp/lib64/libservice_bundle_cpp_for_service_bundles_registry.so"
    ```

7.  Trigger the Rust sample service bundle binary (protobuf manifest).

    ```bash
    # Start SampleRustForServiceBundlesRegistry
    adb shell sdv_service_bundle start local-vm:com.android.sdv.sample.service_bundles_registry.apex_with_one_service_bundle_rust.SampleRustForServiceBundlesRegistry/instance-1
    # Expected "Service bundle successfully created"
    adb logcat -d | grep lifecycle_manager: | grep SampleRustForServiceBundlesRegistry
    # Expected "Executing 'SampleRustForServiceBundlesRegistry' [with ServiceFqin { sdvVmName: "local-vm", sdvPackageName: "com.android.sdv.sample.service_bundles_registry.apex_with_one_service_bundle_rust", serviceBundleName: "SampleRustForServiceBundlesRegistry", serviceInstanceName: "instance-1" }] as library from /apex/com.android.sdv.sample.service_bundles_registry.apex_with_one_service_bundle_rust/lib64/libservice_bundle_rust_for_service_bundles_registry.so"
    ```
