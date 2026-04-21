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

# IVI Service Bundle Sample

The Service Bundle on IVI that communicates with the SDV world via the SDV
Gateway by using the SDV Gateway Client Library's C API.

At a high level the instructions do the steps:

1.  Start a gRPC server and Data Tunnel publisher on the SDV VM
2.  Start the IVI Service Bundle. It will
    *   subscribe to the SDV publication and read messages as they become
        available.
    *   connect to the SDV RPC server and read a message from it.
3.  Update the messages the gRPC server serves and the Data Tunnel publisher
    publishes on the SDV VM, and verify that the communication between the SDV
    and IVI Service Bundles is good.
4.  Update the message schema the gRPC client consumes on the IVI VM, and verify
    that the communication between the SDV and IVI Service Bundles is good.

## Build the SDV VM

Setup the environment and build the SDV VM.

```bash
export OUT_DIR=out_sdv
source build/envsetup.sh
lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
m
```

## Build the IVI VM

Setup the environment and build the IVI VM in another terminal.

```bash
export OUT_DIR=out_ivi
source build/envsetup.sh
lunch sdv_ivi_cf-trunk_staging-userdebug
m
```

## Run the SDV VM on terminal #1

```bash
# Expects some output finishing with `VIRTUAL_DEVICE_BOOT_COMPLETED` to
# know that the VM is ready to be used.
cvd create -base_instance_num=1 --config=sdv_core_instance1
```

The Service Bundle that starts the Data Tunnel publisher and gRPC server is
started by orchestrator during boot.

## Run the IVI VM on terminal #2

```bash
# Expects some output finishing with `VIRTUAL_DEVICE_BOOT_COMPLETED` to
# know that the VM is ready to be used.
cvd create -base_instance_num=2 --config=sdv_ivi_instance2
```

## Launch the IVI Service Bundle

```bash
adb -s 0.0.0.0:6521 root
```

```bash
adb -s 0.0.0.0:6521 shell /apex/com.android.sdv.sample.ivi.service/bin/ivi_service_bundle_apex_update
```

The IVI Service Bundle will output messages containing below in stdout which
indicates the DT/RPC communication with SDV succeeds:

```bash
ivi_service_bundle_apex_update: IVIServiceBundle.cpp:* Received GetTirePressureResponse: 992
ivi_service_bundle_apex_update: native_sdv_gateway_test_app.cpp:* Read data tunnel message: pressure: 42
```

## Update the Service Bundle on SDV VM

1.  Upload the updated APEX to the device (replacing the apex paths with paths
    from the previous step). In SDV Terminal:

    ```bash
    m com.android.sdv.sample.apex.provider.v2
    adb -s 0.0.0.0:6520 root
    adb -s 0.0.0.0:6520 push $OUT/product/apex/com.android.sdv.sample.apex.provider.v2.apex /data/mydir/com.android.sdv.sample.apex.provider.v2.apex
    ```

2.  Run the following command to prepare an update in SDV Terminal:

    ```bash
    adb -s 0.0.0.0:6520 shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client \
        prepare service-bundle \
        --boot_attempts 2 \
        --apex_path /data/mydir/com.android.sdv.sample.apex.provider.v2.apex
    ```

    The prepare step has started when the following is printed:

    ```bash
    Waiting on callback...
    Prepare started

    Prepare completed
    ```

3.  Run the following command to activate the update in SDV Terminal:

    ```bash
    adb -s 0.0.0.0:6520 shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client activate
    ```

    The activate pre-reboot step has started when the following is printed:

    ```bash
    Waiting on callback...
    Activate pre-reboot started

    Activate pre-reboot completed
    ```

4.  Reboot the device to complete the update in SDV Terminal:

    ```bash
    adb -s 0.0.0.0:6520 reboot
    adb -s 0.0.0.0:6520 wait-for-device && adb -s 0.0.0.0:6520 root
    adb -s 0.0.0.0:6520 shell /apex/com.android.sdv.sample.update_manager.client/bin/sdv_update_manager_client commit
    ```

    The commit step has completed when the following is printed:

    ```bash
    Waiting on callback...
    Commit started
    Commit completed
    ```

## Verify the communication on IVI VM

Kill and restart the IVI Service Bundle on IVI terminal:

```bash
adb -s 0.0.0.0:6521 shell /apex/com.android.sdv.sample.ivi.service/bin/ivi_service_bundle_apex_update
```

The IVI Service Bundle will output messages containing below in stdout which
indicates the DT/RPC communication with SDV succeeds. The IVI Service Bundle is
already processing the updated Data Tunnel message because it parses the data
via reflection, and is still processing the updated RPC response with old
message schema.

```bash
ivi_service_bundle_apex_update: IVIServiceBundle.cpp:* Received GetTirePressureResponse: 992
ivi_service_bundle_apex_update: NativeSdvGatewayTestApp.cpp:* Read data tunnel message: pressure: 42
ivi_service_bundle_apex_update: NativeSdvGatewayTestApp.cpp:* new_topic_field: 1
```

## Update the Service Bundle on IVI VM

In IVI Terminal, build and install the updated APEX:

```bash
m com.android.sdv.sample.ivi.service.v2
adb -s 0.0.0.0:6521 install --staged $OUT/vendor/apex/com.android.sdv.sample.ivi.service.v2.apex
adb -s 0.0.0.0:6521 reboot && adb -s 0.0.0.0:6521 wait-for-device
```

## Verify the communication on IVI VM

Start the IVI Service Bundle on IVI terminal:

```bash
adb -s 0.0.0.0:6521 root
adb -s 0.0.0.0:6521 shell /apex/com.android.sdv.sample.ivi.service/bin/ivi_service_bundle_apex_update
```

The IVI Service Bundle will output messages containing below in stdout which
indicates the IVI Service Bundle is processing both updated Data Tunnel message
and updated RPC response.

```bash
ivi_service_bundle_apex_update: IVIServiceBundleV2.cpp:* Received GetTirePressureResponse: 992 and new field value: 1
ivi_service_bundle_apex_update: NativeSdvGatewayTestApp.cpp:* Read data tunnel message: pressure: 42
ivi_service_bundle_apex_update: NativeSdvGatewayTestApp.cpp:* new_topic_field: 1
```
