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

# SDV UPDATES: Critical User Journey 10

This sample demonstrates how the SDV Update Manager Agent can suspend an update
when the system is being suspended or shutdown. It can then be resumed when the
VM is powered on.

## Prepare the images

Two images are required to perform a system update: the original image and the
updated image.

1.  Open a terminal, build the original image, and start the VM (or download a
    build from the build server).

    ```
    source build/envsetup.sh
    lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
    m
    cvd create
    ```

1.  Now obtain the update image. It can be built or downloaded from the build
    server.

    To build the update image, run:

    ```
    m dist DIST_DIR=dist
    ```

    When this is complete it will be located at
    `dist/aosp_cf_x86_64_sdv_core-ota-$USER.zip`.

    Alternatively, if you have access to build artifacts, the similarly named
    file may be downloaded.

1.  The update now needs to be prepared using varying commands depending on the
    suspend scenario. Please see [SUSPEND_TRIGGERS.md](./SUSPEND_TRIGGERS.md)
    for more details. When the steps in that document have compelted, return to
    this document and continue.

1.  Check the status of the SDV Update Manager. The output should have the line
    `update_state: PREPARE_SUSPEND_COMPLETE` near the top.

    ```
    $ adb root
    $ adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client status
    ```

1.  Resume the update:

    ```
    $ adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client resume
    ResumeResponse received: ResumeResponse {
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
    Update resumed
    Status: 5, Progress: 100%
    Prepare completed
    ```

1.  Activate it:

    ```
    $ adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client activate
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
    Status: 5, Progress: 100%
    Activate pre-reboot completed
    ```

1.  Reboot with `adb reboot`

1.  Once it boots, check the status of the SDV Update Manager. The output should
    have the line `update_state: ACTIVATE_POST_REBOOT_COMPLETE` near the top.

    ```
    $ adb root
    $ adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client status
    ```

1.  Commit the update:

    ```
    $ adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client commit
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
    Commit completed
    ```

1.  The update has completed successfully after being suspended and resumed.
