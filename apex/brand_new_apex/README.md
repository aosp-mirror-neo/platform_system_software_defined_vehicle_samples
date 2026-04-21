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

# Brand-new APEX

'Brand-new' APEX is the APEX that is not pre-installed in
[supported built-in directories](https://cs.android.com/android/platform/superproject/main/+/main:system/apex/apexd/apex_constants.h;l=48;drc=5a076ca77ec7925384909dddd9b3899e1f94134f)
in system and vendor partitions. Similar to updating a pre-installed APEX,
[apex mananger](https://cs.android.com/android/platform/superproject/main/+/main:system/apex/apexd/)
also allows installation of brand-new APEX and SDV partners can use the same SDV
Update Manager API ([example](../../update_manager/SERVICE_BUNDLE_UPDATE.md))
for update/installation of both pre-installed and brand-new APEXes.

Security best practices recommend utilizing pre-installed APEX whenever
possible. In case of brand-new APEX, partners are obligated to maintain
comprehensive security protocols, which include

-   Pre-install and maintain the confidentiality of keypairs

-   Establish a robust process for identifying and blocking malicious packages

-   Retroactively pre-install brand-new APEX where applicable

Configurations are needed in order to utilize the feature of brand-new APEX
installation/update.

## Pre-install trusted public keys

APEXes with pre-installed version are verified against their corresponding
pre-installed versions. For brand-new APEX users are required to pre-install
trusted public keys in one of the
[config directories](https://cs.android.com/android/platform/superproject/main/+/main:system/apex/apexd/apex_constants.h;l=112;drc=5a076ca77ec7925384909dddd9b3899e1f94134f)
in the target partition. Brand-new APEXes without a matching pre-installed
public key cannot be installed.

Public keys (.avbpubkey) can be pre-installed using `prebuilt_etc` Soong module.
The following example pre-installs all the public keys in the current directory
in source tree to `/product/etc/brand_new_apex/` on device.

```android.bp
prebuilt_etc {
    name: "sdv.brand_new.apex.config",
    srcs: [
        "*.avbpubkey",
    ],
    relative_install_path: "brand_new_apex",
    product_specific: true,
}
```

## Block malicious brand-new APEX

A brand-new APEX might be identified as malicious after it is installed in which
case users need to initiate a system update that configures the APEX in
blocklist. The blockage must be configured in the APEX's target partition (the
partition where its public key is found). One blocklist file per partition is
expected.

The blocklist must be named as `blocklist.json` and follow the
[schema](https://cs.android.com/android/platform/superproject/main/+/main:system/apex/proto/apex_blocklist.proto).
The following example indicates any version that is lower than or equal to 2 of
the APEX `com.android.sdv.some.brand_new.apex` cannot be installed. The blockage
configuration ensures the removal of any pre-existing malicious packages upon
system reboot.

```json
{
  "blocked_apex": [
    {
      "name": "com.android.sdv.some.brand_new.apex",
      "version": 2
    }
  ]
}
```

Similar to the trusted public keys, the blocklist can be pre-installed using
`prebuilt_etc` Soong module. The following example pre-installs the blocklist
file in the current directory in source tree to `/product/etc/brand_new_apex/`
on device.

```android.bp
prebuilt_etc {
    name: "sdv.brand_new.apex.config",
    srcs: [
        "blocklist.json",
    ],
    relative_install_path: "brand_new_apex",
    product_specific: true,
}
```

## Sample of brand-new APEX

### Install an allowed brand-new APEX

1.  Open a terminal, build the original image, and start the VM.

    ```bash
    source build/envsetup.sh
    lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
    m
    cvd create
    adb wait-for-device && adb root
    ```

2.  Obtain brand-new APEX artifact

    If you have access to the code:

    1.  Build the APEX:

        ```bash
        m com.android.sdv.sample.hello.brand_new.allowed
        ```

    2.  Find the APEX file in the build directory:

        -   `$OUT/product/apex/com.android.sdv.sample.hello.brand_new.allowed.apex`

3.  Upload the updated APEX to the device (replacing the apex paths with paths
    from the previous step).

    ```bash
    adb shell mkdir /data/mydir
    adb push $OUT/product/apex/com.android.sdv.sample.hello.brand_new.allowed.apex /data/mydir
    ```

4.  Run the following command to prepare an update:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client \
        prepare service-bundle \
        --boot_attempts 2 \
        --apex_path /data/mydir/com.android.sdv.sample.hello.brand_new.allowed.apex
    ```

    The prepare step has started when the following is printed:

    ```bash
    Waiting on callback...
    Prepare started

    Prepare completed
    ```

5.  Run the following command to activate the update:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client activate
    ```

    The activate pre-reboot step has started when the following is printed:

    ```bash
    Waiting on callback...
    Activate pre-reboot started

    Activate pre-reboot completed
    ```

6.  Reboot the device to complete the update:

    ```bash
    adb reboot
    adb wait-for-device && adb root
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client commit
    ```

    Finally, ensure that the APEX is installed:

    ```bash
    # Expects "Hello APEX 🌍!" printed
    adb shell /apex/com.android.sdv.sample.brand_new_apex/bin/sdv_hello_apex
    ```

### Install a blocked brand-new APEX

1.  Obtain brand-new APEX artifact

    If you have access to the code:

    1.  Build the APEX:

        ```bash
        m com.android.sdv.sample.hello.brand_new.blocked
        ```

    2.  Find the APEX file in the build directory:

        -   `$OUT/product/apex/com.android.sdv.sample.hello.brand_new.blocked.apex`

2.  Upload the APEX to the device (replacing the apex paths with paths from the
    previous step).

    ```bash
    adb shell mkdir /data/mydir
    adb push $OUT/product/apex/com.android.sdv.sample.hello.brand_new.blocked.apex /data/mydir
    ```

3.  Run the following command to prepare an update:

    ```bash
    adb shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client \
        prepare service-bundle \
        --boot_attempts 2 \
        --apex_path /data/mydir/com.android.sdv.sample.hello.brand_new.blocked.apex
    ```

    The following error should be found in the output:

    ```bash
    Prepare failure, failure reason: FailureReason { error_code: ApexServiceError, error_message: "SdvStatusCode::Internal(13): IApexService::submitStagedSession(1) failed (caused by Status(-8, EX_SERVICE_SPECIFIC): '0: No preinstalled apex found for unverified package com.android.sdv.sample.brand_new_apex')", special_fields: SpecialFields { unknown_fields: UnknownFields { fields: None }, cached_size: CachedSize { size: 0 } } }
    ```
