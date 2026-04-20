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

# SDV UPDATES: Critical User Journey 5

This sample demonstrates how the SDV Update Manager Agent can detect a failed
system update after the bootloader reverts to the original (non-updated) slot.

## Build and perform a failing update

Two images are required to perform a system update: the original image and the
failing update image.

1.  Open a terminal, build the original image, and start the VM.

    ```bash
    source build/envsetup.sh
    lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
    m
    cvd create
    ```

1.  Open a second terminal and build the update image. NOTE: the `export
    OUT_DIR=out_update` is required to not corrupt the original image.

    ```bash
    export OUT_DIR=out_update
    source build/envsetup.sh
    lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
    m ota_from_target_files
    m dist DIST_DIR=dist_output
    ota_from_target_files dist_output/aosp_cf_x86_64_sdv_core-target_files-$USER.zip ota_update.zip
    ```

    There is now an `ota_update.zip` in your current directory which contains
    the update image.

1.  In the second terminal, run the following command to prepare an update:

    ```bash
    ./system/software_defined_vehicle/samples/update_manager/scripts/prepare.sh ota_update.zip
    ```

    The prepare step has completed when the client exits and the following is
    printed:

    ```
    Prepare completed
    ```

1.  In the second terminal, run the following command to activate the update:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client activate
    ```

    The activate pre-reboot step has completed when the client exits and the
    following is printed:

    ```
    Activate pre-reboot completed
    ```

1.  To simulate a boot failure, we will reboot the VM multiple times without
    committing the update.

    ```
    adb reboot
    adb wait-for-device
    adb root
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client status
    ```

    When the update is still trying to be applied, you should see the following
    status:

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
            SystemUpdatePayload(
                SystemUpdatePayload {
                    payload: "/data/ota_package/ota_update.zip",
                    payload_offset: 4484,
                    payload_size: 206206266,
                    header_key_value_pairs: {
                        "FILE_SIZE": "206206266",
                        "METADATA_SIZE": "23920",
                        "FILE_HASH": "gJz94O1EmaAyTcakkqxJFsvDLFSka1CHqia9LEc1aT0=",
                        "METADATA_HASH": "LwU3AIb1HO1k4o8HXNE6SKPrXdhUYDbHHcH8SLIvzOw=",
                    },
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

    However, after seven total reboots, you should see the following status:

    ```
    GetStatusResponse {
        update_manager_status: MessageField(
            Some(
                UpdateManagerStatus {
                    update_state: ACTIVATE_PRE_REBOOT_FAILURE,
                    failure_reason: MessageField(
                        Some(
                            FailureReason {
                                error_code: UpdateEngineError,
                                error_message: "Booted from the same slot after restart",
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
                },
            ),
        ),
        payload: Some(
            SystemUpdatePayload(
                SystemUpdatePayload {
                    payload: "/data/ota_package/ota_update.zip",
                    payload_offset: 4484,
                    payload_size: 206206266,
                    header_key_value_pairs: {
                        "METADATA_SIZE": "23920",
                        "FILE_HASH": "gJz94O1EmaAyTcakkqxJFsvDLFSka1CHqia9LEc1aT0=",
                        "METADATA_HASH": "LwU3AIb1HO1k4o8HXNE6SKPrXdhUYDbHHcH8SLIvzOw=",
                        "FILE_SIZE": "206206266",
                    },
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

    This confirms that the update failed as expected.

    To reset the Update Manager, run:

    ```
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client rollback
    ```
