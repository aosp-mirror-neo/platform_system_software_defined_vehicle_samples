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

# [APEX](https://source.android.com/docs/core/ota/apex) sample

This sample shows you how to pack your binaries into an APEX format, following
this
[guideline](https://docs.google.com/document/d/1gJOC4D_Emg2yidVB1hSxWh6cPk9wcvgGrJy8IO7BeZs/edit?usp=sharing).

## Files Overview

-   `Android.bp`: configuration file, used by soong build, contains description
    of modules to be build.
-   `srcs/`: source files
-   `apex/`: APEX build rules, manifest, keys & SELinux security contexts

## Details

### Android.bp

It contains the executable binaries, `apex_available` should be defined to
specify on which APEXes these binaries will be included.

### apex/ directory

#### apex/Android.bp

It contains the `apex` and `apex_key` modules.

-   `apex` module:
    -   `binaries`: List of native executables that are embedded inside this
        APEX.
    -   `manifest`: Json manifest file describing meta info of this APEX bundle.
    -   `compile_multilib`: control whether this module compiles for 32-bit,
        64-bit, or both.
    -   `product_specific`: specify that this module extends system, and is
        installed onto the `product` partition.
    -   `file_contexts`: Determines the file contexts file for setting the
        security contexts to files in this APEX bundle.
    -   `updatable`: specify if this APEX is updatable or not.
    -   `min_sdk_version`: should be set when updatable is `true`.
-   `apex_key` module: private and public keys to sign this APEX bundle.

#### apex/apex_manifest.json

The APEX's manifest file, commonly named `apex_manifest.json`. It contains a
`version` which should be changed with each new update.

NOTE: Don't use 0 for version. Currently APEXs with version 0 cannot be updated.

#### apex/file_contexts

The APEX's file_contexts file, commonly named `file_contexts`. It assigns
SELinux security contexts (also called SELinux labels) to the files in this APEX
bundle. The most important part of the security context is the SELinux type
which allows the definition of SELinux policies for the files within the APEX.
The paths are relative to the APEX's directory.

The labels are in the format `user:role:type:sensitivity`. Where, in Android:

-   `user` is always `u`,
-   `role` can be `object_r` or `r`,
-   `type` must be defined and used in SELinux policy files,
-   `sensitivity` is always `s0`.

For more details see the
[Android SELinux - documentation](https://source.android.com/docs/security/features/selinux/concepts#security_contexts).
For example:

```bash
(/.*)?                           u:object_r:system_file:s0
/lib(64)?(/.*)?                  u:object_r:system_lib_file:s0
/bin/sdv_hello_apex              u:object_r:sdv_hello_apex_exec:s0
```

Note that from the example above, the `sdv_hello_apex_exec` SELinux type should
be predefined in a separate policy such as
`devices/google/sdv/aosp_cf_x86_64_sdv_core/sepolicy`; otherwise SELinux would
not be able to map the type at runtime. See `sdv_sd_default.te` as an example.

## Build

```bash
source build/envsetup.sh
lunch aosp_cf_x86_64_sdv_core-userdebug
m
```

## Test

1.  Launch SDV device

    ```bash
    cvd start
    # Expect tons of logs finishing by "Virtual device booted successfully"
    ```

2.  Start a new terminal and root the device

    ```bash
    adb root
    # Expected "restarting adbd as root"
    adb shell
    ```

3.  Check sample APEX

    ```bash
    ls /product/apex/ | grep hello
    # Expected "com.android.sdv.sample.hello.apex.apex"
    ```

4.  Run sample APEX binary

    ```bash
    apex/com.android.sdv.sample.hello.apex/bin/sdv_hello_apex
    # Expected "Hello APEX 🌍!"
    ```
