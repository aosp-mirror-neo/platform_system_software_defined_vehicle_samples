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

# VSIDL+Middleware based samples for com.android.sdv.sample.stresstest

This output directory contains the following APEX packages:

*   **com.android.sdv.sample.stresstest**
    *   Service Bundle: `Source` (version 0.1 Alpha)
    *   Service Bundle: `Sink` (version 0.1 Alpha)

## Folder structure

*   `rust/` - Generated Rust middleware code.
*   `apex/` - APEX package configurations and service bundle-specific
    configurations.
*   `vm/` - Global VM-level orchestration configurations.

## Generating middleware

To regenerate the middleware, run:

```bash
vsidlc -c catalog -o generated  --apex
```

## Build

1.  Set up your build environment:

```bash
source build/envsetup.sh
lunch sdv_core_cf-trunk_staging-userdebug
```

1.  To include your service bundles in the system image, add the generated APEX
    module name to your product makefile.

Open your product makefile (for example,
`/device/google/sdv/sdv_core_base/sdv_samples_core_services.mk`).

Add the module to PRODUCT_PACKAGES by adding:

```make
PRODUCT_PACKAGES += \
    com.android.sdv.sample.stresstest \
    vm_stresstest_orchestration_configurations \
    vm_stresstest_vsidl_config
```

1.  Build the project:

```bash
m
```

## Start Cuttlefish device

To start a Cuttlefish device, run:

```bash
cvd create --report_anonymous_usage_stats=y --config=sdv_core_instance1
adb wait-for-device
```

## Running service bundles

Ensure you have root privileges:

```bash
adb root
```

### Manual Execution

Service bundles can be started manually on a device with the following commands:

```bash
adb shell sdv_service_bundle start local-vm:com.android.sdv.sample.stresstest.Sink/instance
adb shell sdv_service_bundle start local-vm:com.android.sdv.sample.stresstest.Source/instance
```

### Orchestration

Alternatively, to use the generated VM-level orchestrator configuration to start
service bundles, set the following system property and reboot:

```bash
adb shell setprop persist.sdv.orchestrator_config_path "etc/orch/vm_stresstest_orch_config.textproto"
adb reboot
```

Note: The generated VM-level orchestrator configs work for one sample at a time.
Starting multiple samples simultaneously via orchestration may require manually
merging the configs.

## Verification

You can observe the logs using `adb logcat`:

```bash
adb logcat *:F com_android_sdv_sample_stresstest_Sink_instance:* com_android_sdv_sample_stresstest_Source_instance:*
```
