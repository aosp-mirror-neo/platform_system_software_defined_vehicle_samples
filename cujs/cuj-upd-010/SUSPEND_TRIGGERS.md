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

# SDV Update Manager Suspend Triggers

A few different triggers can suspend an update:

1.  A Suspend() request sent by the client
1.  A notification from VPM stating the VM is being suspended (to RAM or to
    disk)
1.  A notification from VPM stating the VM is being shut down

The following sections describe how to test these triggers. This should be used
with the instructions in [README.md](./README.md) to test suspending and
resuming updates.

## Using a Suspend() request

The `--interrupt-threshold x,y.z` argument can be combined with the
`--interrupt-action suspend` argument when calling the `prepare` command in the
sample client. This will send a Suspend() request when the UpdateProgress hits a
status and progress equal to or greater than the value given. For example:

```
$ ./system/software_defined_vehicle/samples/update_manager/scripts/prepare.sh <path/to/aosp_cf_x86_64_sdv_core-ota-xxxxxxxx.zip> --interrupt-threshold 3,0.1 --interrupt-action suspend
```

Will send a Suspend() request once the UpdateProgress indicates a value of
status >= 3 and a progress value >= 0.1 (10%).

## Suspending on VM suspend

1.  Open a shell to prepare the VM for suspend. **NOTE:** The text you must
    enter is prefixed with a `#`, however it will not appear as a prompt in the
    terminal once you launch `vepsm`. Please enter the command on the blank line
    following the last line of text printed to the screen.

    ```
    $ adb root
    $ adb shell
    # vepsm
    Enter VePSM command, press enter for help or cntl + c to exit!
    # vepsm power-state power-on
    Enter VePSM command, press enter for help or cntl + c to exit!
    Received power-state-report from VPM ON , reason HOST_REQUESTED
    # vepsm power-state prepare ram
    Enter VePSM command, press enter for help or cntl + c to exit!
    Received power-state-report from VPM SUSPEND_TO_RAM_ENTER , reason HOST_REQUESTED
    Received power-state-report from VPM WAIT_FOR_FINISH , reason HOST_REQUESTED
    ```

1.  In the same shell, enter the following text **BUT DO NOT PRESS ENTER**. Only
    leave the text entered:

    ```
    # vepsm power-state finish ram
    ```

1.  In another host terminal in the android source tree run:

    ```
    $ ./system/software_defined_vehicle/samples/update_manager/scripts/prepare.sh <path/to/downloaded/aosp_cf_x86_64_sdv_core-ota-xxxxxxxx.zip> --interrupt-threshold 3,0.1
    /mnt/android/main-swcar-dev-2/dist/care_map.pb: 1 file pushed, 0 skipped. 5.8 MB/s (649 bytes in 0.000s)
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
    Status: 3, Progress: 010%
    Interrupt threshold met
    ```

1.  When this command exits, immediately switch back to the other terminal and
    press ENTER. Your `adb shell` will be frozen, indicating the VM has
    suspended.

1.  Resume the VM in the non-frozen terminal:

    ```
    $ cvd powerbtn
    03-21 15:06:52.264 3474442 3474442 I powerbtn_cvd: powerbtn_cvd.cc:45 Pressing power button
    ```

1.  Exit from the `vepsm` terminal by pressing `Ctrl + c`.

## Suspending on VM shut down

1.  Open a shell to prepare the VM for suspend. **NOTE:** The text you must
    enter is prefixed with a `#`, however it will not appear as a prompt in the
    terminal once you launch `vepsm`. Please enter the command on the blank line
    following the last line of text printed to the screen.

    ```
    $ adb root
    $ adb shell
    # vepsm
    Enter VePSM command, press enter for help or cntl + c to exit!
    # vepsm power-state power-on
    Enter VePSM command, press enter for help or cntl + c to exit!
    Received power-state-report from VPM ON , reason HOST_REQUESTED
    # vepsm power-state prepare shut-down
    Enter VePSM command, press enter for help or cntl + c to exit!
    Received power-state-report from VPM POWER_OFF_ENTER , reason HOST_REQUESTED
    Received power-state-report from VPM WAIT_FOR_FINISH , reason HOST_REQUESTED
    ```

1.  In the same shell, enter the following text **BUT DO NOT PRESS ENTER**. Only
    leave the text entered:

    ```
    # vepsm power-state finish shut-down
    ```

1.  In another host terminal in the android source tree run:

    ```
    $ ./system/software_defined_vehicle/samples/update_manager/scripts/prepare.sh <path/to/downloaded/aosp_cf_x86_64_sdv_core-ota-xxxxxxxx.zip> --interrupt-threshold 3,0.1
    /mnt/android/main-swcar-dev-2/dist/care_map.pb: 1 file pushed, 0 skipped. 5.8 MB/s (649 bytes in 0.000s)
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
    Status: 3, Progress: 010%
    Interrupt threshold met
    ```

1.  When this command exits, immediately switch back to the other terminal and
    press ENTER. Your `adb shell` will exit, dropping you back into the host.

1.  The VM should be shutdown at this point:

    ```
    $ adb devices
    List of devices attached
    0.0.0.0:6520    offline    <- This line may be missing, that also indicates the VM is shutdown
    ```

1.  Power the VM back up:

    ```
    $ cvd restart
    03-20 10:05:23.028 1981189 1981189 I cvd     : instance_record.cpp:122 Requesting restart
    03-20 10:05:23.065 1981189 1981189 I cvd     : instance_record.cpp:126 Waiting for device to boot up again
    03-20 10:05:30.291 1981189 1981189 I cvd     : instance_record.cpp:134 Restart successful
    ```
