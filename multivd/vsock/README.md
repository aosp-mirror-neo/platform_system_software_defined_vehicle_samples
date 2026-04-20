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

# SDV MultiVD Vsock communication sample

Sample client and server code communicating over vsock.

## Build

Set vhost_user_vsock to true at
`device/google/sdv/aosp_cf_x86_64_sdv_core/android-info.txt`

```bash
cd path/to/android-repo
source build/envsetup.sh
lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
m
```

## Test Vsock communication

1.  Launch two SDV instances using cvd load and below json config.

    ```bash
    {
        "common": {
            "host_package": "/path/to/local/host/tools/package"
        },
        "instances": [
            {
                "disk": {
                    "default_build": "/path/to/local/sdv/image"
                },
                 "connectivity": {
                    "vsock": {
                        "guest_group": "g1+g2"
                    }
                }
            },
            {
                "disk": {
                    "default_build": "/path/to/local/sdv/image"
                },
                 "connectivity": {
                    "vsock": {
                        "guest_group": "g3+g5"
                    }
                }
            }
        ]
    }
    ```

    ```bash
    cvd load sdv.json
    ```

2.  List all the SDV instances.

    ```bash
    adb devices
    ```

3.  Connect via adb to the first instance as root and launch server binary.

    ```bash
    sdv_sample_multivd_vsock_server 1234
    ```

4.  Connect via adb to the second instance as root and launch client binary and
    expect logs like "Sent a to server. Received b from server".

    ```bash
    sdv_sample_multivd_vsock_client 3 1234
    ```
