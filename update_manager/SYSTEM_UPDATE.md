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

# SDV Update Manager System Update Sample

## Build and perform an update

Two images are required to perform a system update: the original image and the
update image.

1.  Open a terminal, build the original image, and start the VM.

    ```bash
    source build/envsetup.sh
    lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
    m
    sdv-cf create --instance_name=instance1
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

1.  In the second terminal, run the following command to check the status of the
    SDV Update Manager:

    ```bash
    adb root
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

1.  In the second terminal, run the following command to prepare an update:

    ```bash
    ./system/software_defined_vehicle/samples/update_manager/scripts/prepare.sh ota_update.zip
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
    Status: 3, Progress: 012%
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
            SystemUpdatePayload(
                SystemUpdatePayload {
                    payload: "/data/ota_package/ota_update.zip",
                    payload_offset: 4484,
                    payload_size: 206206266,
                    header_key_value_pairs: {
                        "METADATA_SIZE": "23920",
                        "FILE_SIZE": "206206266",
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

    Also ensure that the post-install script ran in the prepare step by checking
    the logcat (`adb logcat`) for the following messages:

    ```
    11-17 19:26:54.884   367   367 I update_engine_nostats: This /product partition post_install script of UpdateEngine.
    11-17 19:26:54.884   367   367 I update_engine_nostats: # Copyright 2024 Google LLC
    11-17 19:26:54.884   367   367 I update_engine_nostats: # Sample file that can be read at post-install in product partition.
    11-17 19:26:54.911   367   367 I update_engine_nostats: This is /system partition post_install script of UpdateEngine.
    11-17 19:26:54.911   367   367 I update_engine_nostats: # Copyright 2024 Google LLC
    11-17 19:26:54.911   367   367 I update_engine_nostats: # Sample file that can be read at post-install in product partition.
    ```

1.  In the second terminal, run the following command to activate the update:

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
    Status: 3, Progress: 048%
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
            SystemUpdatePayload(
                SystemUpdatePayload {
                    payload: "/data/ota_package/ota_update.zip",
                    payload_offset: 4484,
                    payload_size: 206206266,
                    header_key_value_pairs: {
                        "METADATA_HASH": "LwU3AIb1HO1k4o8HXNE6SKPrXdhUYDbHHcH8SLIvzOw=",
                        "METADATA_SIZE": "23920",
                        "FILE_HASH": "gJz94O1EmaAyTcakkqxJFsvDLFSka1CHqia9LEc1aT0=",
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

    Also ensure that the post-install script ran in the activate step by
    checking the logcat (`adb logcat`) for the following messages:

    ```
    11-21 12:46:03.598   377   377 I update_engine_nostats: This /product partition post_install script of UpdateEngine.
    11-21 12:46:03.598   377   377 I update_engine_nostats: # Copyright 2024 Google LLC
    11-21 12:46:03.598   377   377 I update_engine_nostats: # Sample file that can be read at post-install in product partition.
    09-19 11:48:35.880   328   328 I update_engine_nostats: This is /system partition post_install script of UpdateEngine.
    09-19 11:48:35.880   377   377 I update_engine_nostats: # Copyright 2024 Google LLC
    09-19 11:48:35.880   377   377 I update_engine_nostats: # Sample file that can be read at post-install in system partition.
    ```

1.  In the second terminal, reboot the device to complete the update:

    ```bash
    adb reboot
    ```

    Check the status of the agent and confirm that the `update_state` matches:

    ```bash
    adb root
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
            SystemUpdatePayload(
                SystemUpdatePayload {
                    payload: "/data/ota_package/ota_update.zip",
                    payload_offset: 4484,
                    payload_size: 206206266,
                    header_key_value_pairs: {
                        "FILE_HASH": "gJz94O1EmaAyTcakkqxJFsvDLFSka1CHqia9LEc1aT0=",
                        "METADATA_SIZE": "23920",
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
