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

# SDV MultiVD IPv4 communication sample

Sample client and server code communicating over ethernet.

## Build

```bash
  cd path/to/android-repo
  source build/envsetup.sh
  lunch aosp_cf_x86_64_sdv_core-userdebug
  m
```

## Test Ethernet communication

1.  Launch 1st SDV VM. Expect tons of logs finishing by "Virtual device booted
    successfully".

    ```bash
    cvd -instance_name first_instance start --extra_kernel_cmdline androidboot.virt.address=3 -- -enable_automotive_proxy true
    ```

2.  Launch 2nd SDV VM.

    ```bash
    cvd -instance_name second_instance start --extra_kernel_cmdline androidboot.virt.address=4
    ```

3.  Start a new terminal and run SDV IPv4 server using root on 1st VM.

    ```bash
    adb -s 0.0.0.0:6520 shell su root sdv_sample_multivd_ipv4_server
    ```

4.  Start a new terminal and expect logs like "multivd-ipv4-server: Received a
    from client!" after running the client.

    ```bash
    adb -s 0.0.0.0:6520 logcat | grep "multivd"
    ```

5.  Start a new terminal and run SDV IPv4 client using root on 2nd VM.

    ```bash
    adb -s 0.0.0.0:6521 shell su root sdv_sample_multivd_ipv4_client 192.168.98.3
    ```

6.  Start a new terminal and expect logs like "multivd-ipv4-server: Received b
    from server!".

    ```bash
    adb -s 0.0.0.0:6521 logcat | grep "multivd"
    ```
