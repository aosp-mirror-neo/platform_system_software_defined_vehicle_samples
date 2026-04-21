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

# SDV Update Manager Service Bundle Update Sample

1.  Open a terminal, build the original image, and start the VM.

    ```bash
    source build/envsetup.sh
    lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
    m
    cvd create
    adb wait-for-device && adb root
    ```

1.  The two service bundles will be started by orchestrator:

    *Note: orchestrator can take a few seconds to enforce the requested state
    for service bundles, so the following checks might be needed to be run
    multiple times until the expected output is found. To be sure that
    orchestrator finished enforcing states, please look for the following log:
    `sdv_orch::engine: Finished enforcing instances states`.*

    Verify that the Provider V1 was started:

    ```bash
    # Find service bundle in logcat
    adb logcat -d *:F lifecycle_manager:* | grep 'Service bundle.*com.android.sdv.sample.apex.provider.*Provider.*sample-provider-v1.* is started' || echo 'Bundle NOT FOUND'
    ```

    Verify that the Consumer V1 was started:

    ```bash
    # Find service bundle in logcat
    adb logcat -d *:F lifecycle_manager:* | grep 'Service bundle.*com.android.sdv.sample.apex.consumer.*Consumer.*sample-consumer-v1.* is started' || echo 'Bundle NOT FOUND'
    ```

    Verify that the RPC server is serving data as expected:

    ```bash
    # Expects one line containing 'Provider serving pressure value 992'.

    adb logcat -d | grep "Provider serving pressure value"
    ```

    Verify that the DT publisher is publishing data as expected:

    ```bash
    # Expects many lines containing 'Provider publishing pressure value 42'.

    adb logcat -d | grep "Provider publishing pressure value"
    ```

    Verify that the RPC client is receiving the expected data:

    ```bash
    # Expects one line containing 'Consumer consuming tire pressure data: 992'.

    adb logcat -d | grep "Consumer consuming tire pressure data"
    ```

    Verify that the DT subscriber is reading the expected data:

    ```bash
    # Expects many lines containing 'Consumer reading subscribed data: [TirePressure { pressure: 42'.

    adb logcat -d | grep "Consumer reading subscribed data"
    ```

1.  Next, obtain updated versions of these two service bundles.

    If you have access to the code:

    1.  Build the APEXes:

        ```bash
        m com.android.sdv.sample.apex.consumer.v2 com.android.sdv.sample.apex.provider.v2
        ```

    2.  Find the APEX files in the build directory:

        -   `out/target/product/aosp_cf_x86_64_sdv_core/product/apex/com.android.sdv.sample.apex.consumer.v2.apex`
        -   `out/target/product/aosp_cf_x86_64_sdv_core/product/apex/com.android.sdv.sample.apex.provider.v2.apex`

    If you don't have access to the code:

    1.  Find the ID of the last known good build (LKGB) in
        ab/git_main-swcar-dev.

    2.  Find "com.android.sdv.sample.apex.provider.v2.apex" and
        "com.android.sdv.sample.apex.consumer.v2.apex" in its artifacts list
        (replace [BUILD_ID] with real ID):
        "<https://android-build.corp.google.com/build_explorer/artifacts_list/[BUILD_ID]/aosp_cf_x86_64_sdv_core-next-userdebug/latest/>"
        and download it.

    3.  Copy the downloaded APEX files to the host machine of the VM via `scp`,
        e.g. `scp /path/to/downloaded/apex/file
        username@cloudtop_hostname:/path/to/host/destination`.

1.  Upload the updated service bundles to the device (replacing the apex paths
    with paths from the previous step).

    ```bash
    adb shell mkdir /data/mydir
    adb push <path/to/m com.android.sdv.sample.apex.consumer.v2.apex> <path/to/m com.android.sdv.sample.apex.provider.v2.apex> /data/mydir
    ```

1.  Run the following command to check the status of the SDV Update Manager:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client status
    ```

    You should see output similar to the following:

    ```
    GetStatusResponse {
        update_manager_status: MessageField(
            Some(
                UpdateManagerStatus {
                    update_state: READY,
                    failure_reason: MessageField(
                        None,
                    ),
                    special_fields: SpecialFields {
                        unknown_fields: UnknownFields {
                            fields: None,
                        },
                        cached_size: CachedSize {
                            size: 0,
                        },
                    },
                },
            ),
        ),
        payload: None,
        special_fields: SpecialFields {
            unknown_fields: UnknownFields {
                fields: None,
            },
            cached_size: CachedSize {
                size: 0,
            },
        },
    }
    ```

1.  Run the following command to prepare an update:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client \
        prepare service-bundle \
        --boot_attempts 2 \
        --apex_path /data/mydir/com.android.sdv.sample.apex.consumer.v2.apex \
        --apex_path /data/mydir/com.android.sdv.sample.apex.provider.v2.apex
    ```

    The prepare step has started when the following is printed:

    ```
    PrepareResponse received: PrepareResponse {
        special_fields: SpecialFields {
            unknown_fields: UnknownFields {
                fields: None,
            },
            cached_size: CachedSize {
                size: 0,
            },
        },
    }
    Waiting on callback...
    Prepare started
    ```

    The prepare step has completed when the client exits and the following is
    printed:

    ```
    Prepare completed
    ```

    Check the status of the agent and confirm that the `update_state` matches:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client status
    ```

    You should see output similar to the following:

    ```
    GetStatusResponse {
        update_manager_status: MessageField(
            Some(
                UpdateManagerStatus {
                    update_state: PREPARE_COMPLETE,
                    failure_reason: MessageField(
                        None,
                    ),
                    special_fields: SpecialFields {
                        unknown_fields: UnknownFields {
                            fields: None,
                        },
                        cached_size: CachedSize {
                            size: 0,
                        },
                    },
                },
            ),
        ),
        payload: Some(
            ServiceBundleUpdatePayload(
                ServiceBundleUpdatePayload {
                    apex_path: [
                        "/data/mydir/com.android.sdv.sample.apex.consumer.v2.apex",
                        "/data/mydir/com.android.sdv.sample.apex.provider.v2.apex",
                    ],
                    boot_attempts: 2,
                    special_fields: SpecialFields {
                        unknown_fields: UnknownFields {
                            fields: None,
                        },
                        cached_size: CachedSize {
                            size: 0,
                        },
                    },
                },
            ),
        ),
        special_fields: SpecialFields {
            unknown_fields: UnknownFields {
                fields: None,
            },
            cached_size: CachedSize {
                size: 0,
            },
        },
    }
    ```

1.  Run the following command to activate the update:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client activate
    ```

    The activate pre-reboot step has started when the following is printed:

    ```
    ActivateResponse received: ActivateResponse {
        special_fields: SpecialFields {
            unknown_fields: UnknownFields {
                fields: None,
            },
            cached_size: CachedSize {
                size: 0,
            },
        },
    }
    Waiting on callback...
    Activate pre-reboot started
    ```

    The activate pre-reboot step has completed when the client exits and the
    following is printed:

    ```
    Activate pre-reboot completed
    ```

    Check the status of the agent and confirm that the `update_state` matches:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client status
    ```

    You should see output similar to the following:

    ```
    GetStatusResponse {
        update_manager_status: MessageField(
            Some(
                UpdateManagerStatus {
                    update_state: ACTIVATE_PRE_REBOOT_COMPLETE,
                    failure_reason: MessageField(
                        None,
                    ),
                    special_fields: SpecialFields {
                        unknown_fields: UnknownFields {
                            fields: None,
                        },
                        cached_size: CachedSize {
                            size: 0,
                        },
                    },
                },
            ),
        ),
        payload: Some(
            ServiceBundleUpdatePayload(
                ServiceBundleUpdatePayload {
                    apex_path: [
                        "/data/mydir/com.android.sdv.sample.apex.consumer.v2.apex",
                        "/data/mydir/com.android.sdv.sample.apex.provider.v2.apex",
                    ],
                    boot_attempts: 2,
                    special_fields: SpecialFields {
                        unknown_fields: UnknownFields {
                            fields: None,
                        },
                        cached_size: CachedSize {
                            size: 0,
                        },
                    },
                },
            ),
        ),
        special_fields: SpecialFields {
            unknown_fields: UnknownFields {
                fields: None,
            },
            cached_size: CachedSize {
                size: 0,
            },
        },
    }
    ```

1.  Reboot the device to complete the update:

    ```bash
    adb reboot
    adb wait-for-device && adb root
    ```

    Finally, ensure that the service bundles have updated by checking their
    output.

    The two service bundles (V2) will be started by orchestrator:

    *Note: orchestrator can take a few seconds to enforce the requested state
    for service bundles, so the following checks might be needed to be run
    multiple times until the expected output is found. To be sure that
    orchestrator finished enforcing states, please look for the following log:
    `sdv_orch::engine: Finished enforcing instances states`.*

    Verify that the Provider V2 was started:

    ```bash
    # Find service bundle in logcat
    adb logcat -d *:F lifecycle_manager:* | grep 'Service bundle.*com.android.sdv.sample.apex.provider.*Provider.*sample-provider-v2.* is started' || echo 'Bundle NOT FOUND'
    ```

    Verify that the Consumer V2 was started:

    ```bash
    # Find service bundle in logcat
    adb logcat -d *:F lifecycle_manager:* | grep 'Service bundle.*com.android.sdv.sample.apex.consumer.*Consumer.*sample-consumer-v2.* is started' || echo 'Bundle NOT FOUND'
    ```

    [Optional] Verify that Provider V1 was not started:

    ```bash
    # Expect Bundle NOT FOUND as output
    adb logcat -d *:F lifecycle_manager:* | grep 'Service bundle.*com.android.sdv.sample.apex.provider.*Provider.*sample-provider-v1.* is started' || echo 'Bundle NOT FOUND'
    ```

    [Optional] Verify that Consumer V1 was not started:

    ```bash
    # Expect Bundle NOT FOUND as output
    adb logcat -d *:F lifecycle_manager:* | grep 'Service bundle.*com.android.sdv.sample.apex.consumer.*Consumer.*sample-consumer-v1.* is started' || echo 'Bundle NOT FOUND'
    ```

    Verify that the RPC server is serving the updated data:

    ```bash
    # Expects one line containing 'Provider serving pressure value 992 and new field value 1'.

    adb logcat -d | grep "Provider serving pressure value"
    ```

    Verify that the DT publisher is publishing the updated data:

    ```bash
    # Expects many lines containing 'Provider publishing pressure value 42 and new field value 1'.

    adb logcat -d | grep "Provider publishing pressure value"
    ```

    Verify that the RPC client is receiving the updated data:

    ```bash
    # Expects one line containing 'Consumer consuming tire pressure data: 992 and new response field data: 1'.

    adb logcat -d | grep "Consumer consuming tire pressure data"
    ```

    Verify that the DT subscriber is reading the updated data:

    ```bash
    # Expects many lines containing 'Consumer reading subscribed data: [TirePressureV2 { pressure: 42, new_topic_field: 1'.

    adb logcat -d | grep "Consumer reading subscribed data"
    ```

    This confirms that the service bundle update completed successfully.

1.  Run the following command to check the status of the SDV Update Manager:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client status
    ```

    You should see output similar to the following:

    ```
    GetStatusResponse {
        update_manager_status: MessageField(
            Some(
                UpdateManagerStatus {
                    update_state: ACTIVATE_POST_REBOOT_COMPLETE,
                    failure_reason: MessageField(
                        None,
                    ),
                    special_fields: SpecialFields {
                        unknown_fields: UnknownFields {
                            fields: None,
                        },
                        cached_size: CachedSize {
                            size: 0,
                        },
                    },
                },
            ),
        ),
        payload: Some(
            ServiceBundleUpdatePayload(
                ServiceBundleUpdatePayload {
                    apex_path: [
                        "/data/mydir/com.android.sdv.sample.apex.consumer.v2.apex",
                        "/data/mydir/com.android.sdv.sample.apex.provider.v2.apex",
                    ],
                    boot_attempts: 2,
                    special_fields: SpecialFields {
                        unknown_fields: UnknownFields {
                            fields: None,
                        },
                        cached_size: CachedSize {
                            size: 0,
                        },
                    },
                },
            ),
        ),
        special_fields: SpecialFields {
            unknown_fields: UnknownFields {
                fields: None,
            },
            cached_size: CachedSize {
                size: 0,
            },
        },
    }
    ```

1.  Commit the update with the following command:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client commit
    ```

    The commit step has started when the following is printed:

    ```
    CommitResponse received: CommitResponse {
        special_fields: SpecialFields {
            unknown_fields: UnknownFields {
                fields: None,
            },
            cached_size: CachedSize {
                size: 0,
            },
        },
    }
    Waiting on callback...
    Commit started
    ```

    The commit step has completed when the client exits and the following is
    printed:

    ```
    Commit completed
    ```

    Check the status of the agent and confirm that the `update_state` matches:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client status
    ```

    You should see output similar to the following:

    ```
    GetStatusResponse {
        update_manager_status: MessageField(
            Some(
                UpdateManagerStatus {
                    update_state: READY,
                    failure_reason: MessageField(
                        None,
                    ),
                    special_fields: SpecialFields {
                        unknown_fields: UnknownFields {
                            fields: None,
                        },
                        cached_size: CachedSize {
                            size: 0,
                        },
                    },
                },
            ),
        ),
        payload: None,
        special_fields: SpecialFields {
            unknown_fields: UnknownFields {
                fields: None,
            },
            cached_size: CachedSize {
                size: 0,
            },
        },
    }
    ```

    This confirms that the update completed successfully.
