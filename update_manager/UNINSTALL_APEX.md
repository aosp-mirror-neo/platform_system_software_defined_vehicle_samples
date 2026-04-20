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

# SDV Update Manager Uninstall APEX Sample

1.  Open a terminal, build the original image, and start the VM.

    ```bash
    source build/envsetup.sh
    lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
    m
    cvd create
    adb wait-for-device && adb root
    ```

2.  Verify that the Provider V1 was started:

    *Note: orchestrator can take a few seconds to enforce the requested state
    for service bundles, so the following checks might be needed to be run
    multiple times until the expected output is found. To be sure that
    orchestrator finished enforcing states, please look for the following log:
    `sdv_orch::engine: Finished enforcing instances states`.*

    ```bash
    # Find housing service bundle in logcat
    adb logcat -d | grep "Service bundle 'com.android.sdv.sample.apex.provider/Provider/sample-provider-v1' is already started" || echo 'Service Bundle Not FOUND'
    ```

3.  Next, obtain updated version of the APEX.

    If you have access to the code:

    1.  Build the APEX:

        ```bash
        m com.android.sdv.sample.apex.provider.v2
        ```

    2.  Find the APEX file in the build directory:

        -   `$OUT/product/apex/com.android.sdv.sample.apex.provider.v2.apex`

    If you don't have access to the code:

    1.  Find the ID of the last known good build (LKGB) in
        ab/git_main-swcar-dev.

    2.  Find "com.android.sdv.sample.apex.provider.v2.apex" in its artifacts
        list (replace [BUILD_ID] with real ID):
        "<https://android-build.corp.google.com/build_explorer/artifacts_list/[BUILD_ID]/aosp_cf_x86_64_sdv_core-next-userdebug/latest/>"
        and download it.

    3.  Copy the downloaded APEX file to the host machine of the VM via `scp`,
        e.g. `scp /path/to/downloaded/apex/file
        username@cloudtop_hostname:/path/to/host/destination`.

4.  Upload the updated APEX to the device (replacing the apex paths with paths
    from the previous step).

    ```bash
    adb shell mkdir /data/mydir
    adb push <path/to/m com.android.sdv.sample.apex.provider.v2.apex> /data/mydir
    ```

5.  Run the following command to prepare an update:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client \
        prepare service-bundle \
        --boot_attempts 2 \
        --apex_path /data/mydir/com.android.sdv.sample.apex.provider.v2.apex
    ```

    The prepare step has started when the following is printed:

    ```
    Waiting on callback...
    Prepare started

    Prepare completed
    ```

6.  Run the following command to activate the update:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client activate
    ```

    The activate pre-reboot step has started when the following is printed:

    ```
    Waiting on callback...
    Activate pre-reboot started

    Activate pre-reboot completed
    ```

7.  Reboot the device to complete the update:

    ```bash
    adb reboot
    adb wait-for-device && adb root
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client commit
    ```

    Finally, ensure that the Provider V2 was started:

    *Note: orchestrator can take a few seconds to enforce the requested state
    for service bundles, so the following checks might be needed to be run
    multiple times until the expected output is found. To be sure that
    orchestrator finished enforcing states, please look for the following log:
    `sdv_orch::engine: Finished enforcing instances states`.*

    ```bash
    # Find housing service bundle in logcat
    adb logcat -d | grep "Service bundle 'com.android.sdv.sample.apex.provider/Provider/sample-provider-v2' is already started" || echo 'Service Bundle Not FOUND'
    ```

8.  Uninstall the active APEX in /data:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client \
        uninstall-apex \
        --apex com.android.sdv.sample.apex.provider@2
    ```

9.  Reboot the device to complete the uninstall:

    ```bash
    adb reboot
    adb wait-for-device && adb root
    ```

    Ensure that the data version (V2) of the APEX has been uninstalled and the
    APEX has fallen back to the pre-installed version (V1) by checking the
    output of the housing service bundles:

    ```bash
    # Find housing service bundle in logcat
    adb logcat -d | grep "Service bundle 'com.android.sdv.sample.apex.provider/Provider/sample-provider-v1' is already started" || echo 'Service Bundle Not FOUND'
    ```
