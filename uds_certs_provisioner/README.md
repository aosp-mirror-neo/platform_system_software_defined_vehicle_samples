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

# SDV uds_certs provisioner sample

A sample that showcases setting up the SELinux policies for a service that
creates the `uds_certs` file on the `/vvmtruststore` partition. See
[sdv_uds_certs_provisioner_sample.te] for the sample policy.

## Executing the sample

1.  Use either the `aosp_cf_x86_64_sdv_core` or the `sdv_ivi_cf` target.

2.  Create a VM with a writable `/vvmtruststore` partition which means booting
    in `unlocked` SDV mesh mode:

    ```bash
    sdv-cf create --blank --boot_mode=unlocked --instance_name=instance1
    ```

3.  Root the shell:

    ```bash
    adb root
    ```

4.  (Optional) Verify that there's no `uds_certs` file provisioned:

    ```bash
    adb shell ls -lZ /vvmtruststore/uds_certs
    ```

    Which outputs:

    ```bash
    ls: /vvmtruststore/uds_certs: No such file or directory
    ```

5.  Trigger `init` to launch the `sdv_uds_certs_provisioner_sample` `service`:

    ```bash
    adb shell start sdv_uds_certs_provisioner_sample
    ```

6.  Observe that the `uds_certs` file was created and has the expected SELinux
    label:

    ```bash
    adb shell ls -lZ /vvmtruststore/uds_certs
    ```

    Which outputs:

    ```bash
    -rw------- 1 system system u:object_r:uds_certs_file:s0  5 xxxx-xx-xx xx:xx /vvmtruststore/uds_certs
    ```

[sdv_uds_certs_provisioner_sample.te]: /device/google/sdv/sdv_base/sepolicy/samples/vendor/sdv_uds_certs_provisioner_sample.te
