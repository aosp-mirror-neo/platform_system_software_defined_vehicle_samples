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

# VHAL Proxy Samples

## Overview

This contains several samples for testing the VHAL Proxy.

### vhal_proxy_publisher/

This contains a binary to create an isolated VHAL proxy instance to test sending
messages to SDV.

### vhal_proxy_subscriber/

This contains a binary to create an isolated VHAL proxy instance to test
receiving messages from SDV publishers.

### sdv_emulated_vhal/

This contains an implementation of an emulator VHAL service.

### sdv_tire_pressure/

This includes a binary to simulate a publisher and transmit messages for the
tire pressure VHAL property.

### sdv_range_remaining/

This includes a binary to simulate a subscriber and receive messages for the
range remaining VHAL property.

## How to run everything

### SDV Publisher -> IVI Subscriber

The following steps are required in order to start all the gears of this sample
for **N** VMs:

1.  Build VMs
2.  Run SDV VM instance with mock Vhal property publisher
3.  Run IVI VM instance with VHAL proxy

### 1. Build VMs

For Core profile run in terminal 1

```sh
export OUT_DIR=out_sdv
source build/envsetup.sh
lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
m
```

For IVI run in terminal 2

```sh
export OUT_DIR=out_ivi
source build/envsetup.sh
lunch sdv_ivi_cf-trunk_staging-userdebug
m
```

### 2. SDV Publisher

In terminal 1

```sh
# Run crosvm with SDV image
cvd create -base_instance_num=1 --config=sdv_core_instance1
```

Wait until the following message appears in the terminal:

```sh
Virtual device booted successfully
```

In terminal 1

Restart `adbd` with root permissions, so it can start the `sdv_tire_pressure`
installed to the `/vendor` partition:

```sh
adb -s 0.0.0.0:6520 root
```

```sh
# Start mock SDV tire pressure service
adb -s 0.0.0.0:6520 shell /vendor/bin/sdv_tire_pressure
```

### 3. IVI

In terminal 2

```sh
# Run crosvm with IVI image
# Note that `base_instance_num` is incremented from the previous VM.
cvd create -base_instance_num=2 --config=sdv_ivi_instance2
```

Wait until the following message appears in the terminal:

```sh
Virtual device booted successfully
```

Please, note that `base_instance_num` is incremented for the second VM. Ensure
both VMs are visible via `adb devices`:

```sh
List of devices attached
0.0.0.0:6520    device
0.0.0.0:6521    device
```

### 4. View messages

Events can be viewed in the GUI such as via the Kitchensink app or via shell
with debug logging enabled:

```sh
adb -s 0.0.0.0:6521 logcat | grep VhalProxy
```

### IVI Publisher -> SDV Subscriber

The following steps are required in order to start all the gears of this sample
for **N** VMs:

1.  Build VMs
2.  Run SDV VM instance with mock Vhal property subscriber
3.  Run IVI VM instance with VHAL proxy

### 1. Build VMs

For Core profile run in terminal 1

```sh
export OUT_DIR=out_sdv
source build/envsetup.sh
lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
m
```

For IVI run in terminal 2

```sh
export OUT_DIR=out_ivi
source build/envsetup.sh
lunch sdv_ivi_cf-trunk_staging-userdebug
m
```

### 2. SDV

In terminal 1

```sh
# Run crosvm with SDV image
cvd create -base_instance_num=1 --config=sdv_core_instance1
```

Wait until the following message appears in the terminal:

```sh
Virtual device booted successfully
```

### 3. IVI

In terminal 2

```sh
# Run crosvm with IVI image
# Note that `base_instance_num` is incremented from the previous VM.
cvd create -base_instance_num=2 --config=sdv_ivi_instance2
```

Wait until the following message appears in the terminal:

```sh
Virtual device booted successfully
```

Please, note that `base_instance_num` is incremented for the second VM. Ensure
both VMs are visible via `adb devices`:

```sh
List of devices attached
0.0.0.0:6520    device
0.0.0.0:6521    device
```

### 4. View messages

In terminal 1

Restart `adbd` with root permissions, so it can start the
`sdv_range_remaining_subscriber` installed to the `/vendor` partition:

```sh
adb -s 0.0.0.0:6520 root
```

```sh
# Start mock SDV sdv_range_remaining_subscriber
adb -s 0.0.0.0:6520 shell /vendor/bin/sdv_range_remaining_subscriber
```

To write messages for the range remaining property, open the Kitchensink app in
the IVI VM GUI, and use the property test option under the `Beta` version of the
app.

Select the `RANGE_REMAINING` property from the drop down menu, type in a float
value in the space provided and select the `SET` or `SET_ASYNC` option to
publish the property values.

Events can be viewed via shell with debug logging enabled:

```sh
adb -s 0.0.0.0:6520 logcat | grep SdvRangeRemaining
```

Sample logs should look something as follows:

```
12-13 09:54:40.634   659   659 I SdvRangeRemaining: range_remaining_subscriber: Received the following protobuf message: RangeRemaining { pressure: Some(123.45), special_fields: SpecialFields { unknown_fields: UnknownFields { fields: None }, cached_size: CachedSize { size: 0 } } }
12-13 09:54:46.130   659   659 I SdvRangeRemaining: range_remaining_subscriber: Received the following protobuf message: RangeRemaining { pressure: Some(12121.0), special_fields: SpecialFields { unknown_fields: UnknownFields { fields: None }, cached_size: CachedSize { size: 0 } } }
```
