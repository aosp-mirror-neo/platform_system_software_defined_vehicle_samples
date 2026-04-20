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

# SDV Gateway on IVI Test App Sample

Test App on IVI that communicates with SDV services via an SDV Gateway shared
library using SDV Service Discovery, SDV DT and SDV RPC.

When communicating with User Preferences and the cluster samples: the Test App
does not decide if RPC should use TLS or not, it respects the configuration
received from Service Discovery (ICertificateAuthority service).

## VLAN for SDV-RPC

See core_services/sdv_gateway/README.md#VLAN-for-SDV-RPC for details on how to
the virtual local area network (VLAN) interface used for SDV-RPC communication
is configured.

## SELinux permissions

Native and Java applications require specific SELinux permissions to use the
features within the SDV Gateway client library. These permissions can be granted
via the `sdv_gateway_client_domain()` SELinux macro.

```selinux
sdv_gateway_client_domain(my_oem_sdv_gateway_client_app)
```

Where the `my_oem_sdv_gateway_client_app` domain is defined by the OEM for the
Java application. The SDV Gateway should only be used from system and privileged
applications.

## Build the SDV VM

Setup the environment and build the SDV VM.

```bash
export OUT_DIR=out_sdv
source build/envsetup.sh
lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
m
```

To make things easier for later steps, you can open additional terminals and set
up the environment for the SDV VM in them (no need to rerun `m` for these).

## Build the IVI VM

Setup the environment and build the IVI VM in another terminal.

```bash
export OUT_DIR=out_ivi
source build/envsetup.sh
lunch sdv_ivi_cf-trunk_staging-userdebug
m
```

To make things easier for later steps, you can open additional terminals and set
up the environment for the IVI VM in them (no need to rerun `m` for these).

## Run the SDV VM in an SDV terminal

```bash
cvd create -base_instance_num=1 --config=sdv_core_instance1
```

Expect some output finishing with `VIRTUAL_DEVICE_BOOT_COMPLETED` to know that
the VM is ready to be used.

This command starts the VM using the preconfigured `instance1` values from the
SDV development mesh (see
`device/google/sdv/aosp_cf_x86_64_sdv_core/config/Android.bp` for details).
Although this configuration uses test secrets, it is set to `locked` SDV boot
mode—the production configuration where TLS is enabled for RPC. In contrast, TLS
is disabled in `unlocked` SDV boot mode. Ensure the companion IVI VM is also
started in `locked` SDV boot mode to enable communication. For more information,
see
[Mesh status and provisioning](https://docs.partner.android.com/automotive/sdv/workstreams/core/vm-attestation/provisioning).

## Run the IVI VM in an IVI terminal

```bash
cvd create -base_instance_num=2 --config=sdv_ivi_instance2
```

Expect some output finishing with `VIRTUAL_DEVICE_BOOT_COMPLETED` to know that
the VM is ready to be used.

Notice the message `Point your browser to https://localhost:8444 to interact
with the device`. After you launch the App you can navigate to that URL to see
its UI and changes.

Similarly to the first VM, this command starts the VM using the preconfigured
`instance2` values from the SDV development mesh that is set to `locked` SDV
boot mode. Ensure the companion SDV Core VM is also started in `locked` SDV boot
mode to enable communication.

## Launch gRPC servers

Restart `adbd` with root permissions, so it can start the servers installed to
the `/vendor` partition:

```bash
adb -s 0.0.0.0:6520 root
```

Run each of the gRPC servers that are contacted by the Android App. Run each in
separate SDV terminals:

1.  To run the cluster grpc sample (with middleware generated code):

    ```bash
    adb -s 0.0.0.0:6520 shell sdv_mw_cluster_server
    ```

2.  To run the tpms grpc sample (with middleware generated code):

    ```bash
    adb -s 0.0.0.0:6520 shell sdv_mw_tpms_server
    ```

## Launch UserPreferences services

Launch the Car Seat Service:

```bash
adb -s 0.0.0.0:6520 shell sdv_service_bundle start local-vm:com.android.sdv.sample.user_preferences.CarSeatsService/default
```

Launch the HVAC Service:

```bash
adb -s 0.0.0.0:6520 shell sdv_service_bundle start local-vm:com.android.sdv.sample.user_preferences.HvacService/default
```

### Logcat Verification

This logcat + grep command:

```bash
adb -s 0.0.0.0:6520 logcat | grep com_android_sdv_sample_user_preferences_CarSeatsService_default
```

Should print:

```bash
I com_android_sdv_sample_user_preferences_CarSeatsService_default: user_controllable_service_impl: Registering settings group with name: DRIVER_SEAT,
I com_android_sdv_sample_user_preferences_CarSeatsService_default: Version: 1
I com_android_sdv_sample_user_preferences_CarSeatsService_default: sdv_car_seats_service: Started service bundle
```

This logcat + grep command:

```bash
adb -s 0.0.0.0:6520 logcat | grep com_android_sdv_sample_user_preferences_HvacService_default
```

Should print:

```bash
I com_android_sdv_sample_user_preferences_HvacService_default: user_controllable_service_impl: Registering settings group with name: HVAC,
I com_android_sdv_sample_user_preferences_HvacService_default: Version: 1
I com_android_sdv_sample_user_preferences_HvacService_default: sdv_hvac_service: Started service bundle
```

### Verification

Car seat service After launching UI you are seeing the "Car seat position"
displaying the value 3, and when pressing "Toggle car seat position", you are
able to loop through the values up to 5, and then starting again at 1.

HVAC service After launching UI and pressing "Increase HVAC temperature" and
"Decrease HVAC temperature" you are able to increase / decrease through the
values 16-32 by a value of one at a time.

## Launch the DT publisher

Run on a separate terminal the following cmd

```bash
adb -s 0.0.0.0:6520 shell sdv_dt_mw_publisher_rs
```

## Launch the SDV Car Monitor Test App

Execute the following command in an IVI terminal

```bash
adb -s 0.0.0.0:6521 shell am start com.android.testapp.sdvcarmonitor/.MainActivity
```

Alternatively, you could launch the App using the UI provided by the web
browser.

## Launch the Sunroof gRPC client

Run the following gRPC client (with middleware generated code) in a separate SDV
terminal to retrieve the sunroof state:

```bash
adb -s 0.0.0.0:6520 shell sdv_mw_sunroof_client
```

Subsequent calls to this client will loop over the sunroof states.

## Check the logs to see communication logs between the Android App and gRPC servers

In an IVI terminal, execute

```bash
adb -s 0.0.0.0:6521 logcat | grep "SdvCarMonitorTestApp: Changing"
```

You should see alternating messages for changes in the driving and tpms states,
similar to:

```bash
02-14 18:52:20.563  6041  6061 D SdvCarMonitorTestApp: Changing TpmsState to TPMS_STATE_LOW
02-14 18:52:20.598  6041  6061 D SdvCarMonitorTestApp: Changing driving state to DRIVE
```

The state shown by these messages matches the state shown by the log of both
gRPC servers which can be logged as follows:

In additional SDV terminals, execute

For Cluster gRPC server:

```bash
adb -s 0.0.0.0:6520 logcat | grep "Cluster server"
# Expect messages like:
02-15 20:49:31.345   215   220 I cluster_server: sdv_cluster_server: Cluster server set driving state to DRIVING_STATE_DRIVE
02-15 20:49:33.345   215   220 I cluster_server: sdv_cluster_server: Cluster server set driving state to DRIVING_STATE_LOW
```

For Tpms gRPC server:

```bash
adb -s 0.0.0.0:6520 logcat | grep "Tpms server"
# Expect messages like:
02-15 20:50:39.883   230   235 I tpms_server: sdv_tpms_server: Tpms server set tpms state to TPMS_STATE_LOW
02-15 20:50:39.883   230   235 I tpms_server: sdv_tpms_server: Tpms server set 2 low tires, being:
02-15 20:50:39.883   230   235 I tpms_server: sdv_tpms_server: Tpms server:  TIRE_POSITION_FL
02-15 20:50:39.883   230   235 I tpms_server: sdv_tpms_server: Tpms server:  TIRE_POSITION_FR
```

For Sunroof gRPC client:

```bash
adb -s 0.0.0.0:6520 logcat | grep "sdv_sunroof_client"
# Expect messages like these per invocation of Sunroof client:
08-05 18:35:35.296   692   692 I sunroof_client: sdv_sunroof_client: gRPC sample Sunroof client received: SUNROOF_STATE_PARTIALLY_OPEN as the current Sunroof state
08-05 18:36:16.087   731   731 I sunroof_client: sdv_sunroof_client: gRPC sample Sunroof client received: SUNROOF_STATE_OPEN as the current Sunroof state
08-05 18:36:17.027   742   742 I sunroof_client: sdv_sunroof_client: gRPC sample Sunroof client received: SUNROOF_STATE_CLOSED as the current Sunroof state
08-05 18:37:26.851   781   781 I sunroof_client: sdv_sunroof_client: gRPC sample Sunroof client received: SUNROOF_STATE_PARTIALLY_OPEN as the current Sunroof state
```

For DT publisher services:

```bash
adb -s 0.0.0.0:6520 logcat | grep "dt_mw_publisher:"
# Expect logs like:
03-28 09:44:55.913   813   813 I dt_mw_publisher: main: Published message: TirePressure {...
03-28 09:44:58.915   813   813 I dt_mw_publisher: main: Published message: MirrorPositionAdjust {...
```

If you are visualizing the VM in a web browser you should see the UI being
updated: fields for driving state, tpms state and low tires should periodically
change and match the log shown by gRPC servers.

For Data tunnel workflow:

```bash
adb -s 0.0.0.0:6521 logcat | grep "SdvCarMonitorTestApp: Message received:"
#Expect messages like:
04-12 16:19:19.068  3143  3175 D SdvCarMonitorTestApp: Message received: Mirror adjust =
04-12 16:19:19.068  3143  3175 D SdvCarMonitorTestApp: Message received: tire pressure =
```

```bash
adb -s 0.0.0.0:6521 logcat | grep "SdvCarMonitorTestApp"

# Expect logs like:
05-20 17:38:52.258  1999  2080 D SdvCarMonitorTestApp: Tire pressure received:
05-20 17:38:52.258  1999  2080 D SdvCarMonitorTestApp: {
05-20 17:38:52.258  1999  2080 D SdvCarMonitorTestApp:  pressure: 39
05-20 17:38:52.258  1999  2080 D SdvCarMonitorTestApp: } {
05-20 17:38:52.258  1999  2080 D SdvCarMonitorTestApp:  location: FRONT_LEFT
05-20 17:38:52.258  1999  2080 D SdvCarMonitorTestApp: }
05-20 17:38:52.258  1999  2080 D SdvCarMonitorTestApp: Notifications received from Data Tunnel publications: 8
05-20 17:38:54.258  1999  2080 D SdvCarMonitorTestApp: Mirror adjust received:
05-20 17:38:54.258  1999  2080 D SdvCarMonitorTestApp: {
05-20 17:38:54.258  1999  2080 D SdvCarMonitorTestApp:  axis: AXIS_X
05-20 17:38:54.258  1999  2080 D SdvCarMonitorTestApp: } {
05-20 17:38:54.258  1999  2080 D SdvCarMonitorTestApp:  intensity: 0.768230
05-20 17:38:54.258  1999  2080 D SdvCarMonitorTestApp: }
05-20 17:38:54.258  1999  2080 D SdvCarMonitorTestApp: Notifications received from Data Tunnel publications: 9
```

And on the UI, you should be able to see tire pressure and mirror adjust data
updated every 5 seconds, also an updated counter that increments with each
notification.

## Publishing data through data tunnel

1.  Start the UI

    ```bash
    aae device screen 0.0.0.0:6521
    ```

2.  Start the test app from the UI

3.  Run the following cmd to start the subscriber

    ```bash
    adb -s 0.0.0.0:6520 shell sdv_dt_mw_subscriber_rs
    ```

4.  Run the following cmd to get the subscriber logs: Note that you can only
    start the subscriber service after the app is started as it expects the
    publications to be registered by the app

    ```bash
    adb -s 0.0.0.0:6520 logcat | grep "dt_mw_subscriber"
    ```

5.  on the UI you should add a value for the tire pressure or mirror adjust,
    press the publish button and should be able to see logs similar to the
    following:

    ```bash
    06-06 17:21:38.922   375   379 I dt_mw_subscriber: main: Subscribed message from {...} received: TirePressure {...
    06-06 17:21:38.922   375   379 I dt_mw_subscriber: main: Subscribed message from {...} received: MirrorPositionAdjust {...
    ```

## Stop / restart SDV Gateway Client

### Stop SDV Gateway Client (Java)

1.  On the top of the UI, click "Stop SDV Gateway Client"

2.  You should see some logs related to stopping internal objects of SDVGateway,
    and you should not see any error logs for this:

    ```bash
    adb -s 0.0.0.0:6521 logcat | grep -Ei "(sdv_gateway|libsdvgatewayclient)"
    ```

    Expected logs:

    ```bash
    05-23 12:29:28.103  5207  5207 I libsdvgatewayclient: Destroyed publication 0.
    05-23 12:29:28.103  5207  5207 I libsdvgatewayclient: Unregistered service unit, name = tire-pressure
    05-23 12:29:28.103  5207  5207 I libsdvgatewayclient: Destroyed publication 1.
    05-23 12:29:28.103  5207  5207 I libsdvgatewayclient: Unregistered service unit, name = mirror-position-adjust
    05-23 12:29:28.105  5207  5232 I libsdvgatewayclient: NotificationClient: Shutdown
    ```

3.  You cannot access the services and the publishers provided by
    SdvCarMonitorTestApp.

### Restart SDV Gateway Client (Java)

1.  On the top of the UI, click "Start SDV Gateway Client"

2.  From logcat, there should be logs related to creating SDVGatewayClient:

    ```bash
    adb -s 0.0.0.0:6521 logcat | grep -Ei "(sdv_gateway|libsdvgatewayclient)"
    ```

    Expected logs:

    ```bash
    05-23 12:33:00.648   788   802 I sdv_gateway: Package name provided = com.android.testapp.sdvcarmonitor, package name fetched = shared:android.uid.shared
    05-23 12:33:00.648   788   802 I sdv_gateway: Process (uid 1010040 pid 5207) has been registered before, skip identity creation.
    05-23 12:33:00.648   788   802 I sdv_gateway: Registered identity successfully for service bundle: SdvCarMonitorTestApp from package com.android.testapp.sdvcarmonitor
    05-23 12:33:00.650  5207  5349 I libsdvgatewayclient: loopNotificationDispatcher started
    05-23 12:33:00.650  5207  5207 I libsdvgatewayclient: Bind process to RPC network handle: 437197393933 during init
    05-23 12:33:00.653  5207  5207 I libsdvgatewayclient: createRpcCredentials rootCertsPem: 570
    05-23 12:33:00.656  5207  5207 I libsdvgatewayclient: Registered service unit, name = tire-pressure
    05-23 12:33:00.657  5207  5207 I libsdvgatewayclient: Registered publication, id = 2
    05-23 12:33:00.657  5207  5207 I libsdvgatewayclient: Registered service unit, name = mirror-position-adjust
    05-23 12:33:00.659  5207  5207 I libsdvgatewayclient: Registered publication, id = 3
    05-23 12:33:00.671   788   802 I sdv_gateway: Server created successfully for: com-android-sdv-samples-gateway-sunroof-sunroof at port 4849
    ```

3.  The services and publishers provided by SdvCarMonitorTestApp should be
    available to client and subscribers. SdvCarMonitorTestApp should receive
    published values from other publishers.

### Test the internet connectivity

1.  Run the command to trigger the test application to connect to the internet:

    ```bash
    adb -s 0.0.0.0:6521 shell am broadcast -a com.android.testapp.sdvcarmonitor.ACTION_HANDLE_EVENT --es OPERATION_TYPE "test_internet_connectivity"
    ```

2.  From logcat, there should be logs confirming a successful connection
    (assuming that the test device has internet access):

    ```bash
    adb -s 0.0.0.0:6521 logcat | grep "SdvCarMonitorTestApp: HTTP "
    ```

    Expected logs:

    ```bash
    06-20 15:17:34.050  7801  9605 I SdvCarMonitorTestApp: HTTP 204. Successfully connected to https://connectivitycheck.gstatic.com/generate_204
    ```
