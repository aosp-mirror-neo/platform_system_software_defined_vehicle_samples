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

# SDV CORE: Critical User Journey 27

The sample based on [CUJ-8](../cuj-core-8/README.md). It demonstrates 3 service
bundle instances `Foo` (1 instances) and `Qux` (2 instances) with VSIDL, MW,
Lifecycle, FQIN, UnitType, APEX deployment, cross VM MultiPub Pub/Sub.

This sample additionally demonstrates Orchestration configurations, Permissions
and focuses on cross VM RPC and cross VM MultiPub Pub/Sub communication of
service bundles `Foo` and `Qux`.

```
+-----+    QuxMessage    +-----+    QuxMessage    +-----+
| VM1 |----------------->| VM3 |<-----------------| VM2 |
| Qux |                  | Foo |                  | Qux |
+-----+                  +-----+                  +-----+
```

## Components

### VSIDL, Service Bundles, MW, packaging

Please, read the [CUJ-8 README](../cuj-core-8/README.md) to get familiar with
[CUJs VSIDL catalog](/system/software_defined_vehicle/samples/cujs/catalog),
service bundles `ServiceBundleFoo`.

### Lifecycle management

`ServiceBundleFoo` and `ServiceBundleQux` implement the service bundle trait to
react on the create, start, stop and destroy events.

### Orchestration

Orchestration provides
[a set of configuration files](../configs/orchestration/README.md).

The following configuration files are explicitly used for this CUJ:

*   `vm_foo_orch_config.textproto` global configuration to automatically start
    `ServiceBundleFoo` on startup.
*   `vm_qux_orch_config.textproto` global configuration to automatically start
    `ServiceBundleQux` on startup,

### Permissions

Permissions policies are stored in files under
[/system/software_defined_vehicle/samples/cujs/configs/permissions/](/system/software_defined_vehicle/samples/cujs/configs/permissions/).

For this CUJ, the following files are used:
*   [com.android.sdv.sample.foo.ServiceBundleFoo.permissions.textproto](/system/software_defined_vehicle/samples/cujs/configs/permissions/com.android.sdv.sample.foo.ServiceBundleFoo.permissions.textproto)
    allows `ServiceBundleFoo` to discover and subscribe to `QuxMessage`.
*   [com.android.sdv.sample.qux.ServiceBundleQux.permissions.textproto](/system/software_defined_vehicle/samples/cujs/configs/permissions/com.android.sdv.sample.qux.ServiceBundleQux.permissions.textproto)
    allows `ServiceBundleQux` to publish `QuxMessage`.

### Gathering logs

To gather `ServiceBundleFoo` and `ServiceBundleQux` logs use the logcat
filtering:

```bash
adb logcat *:F com_android_sdv_sample_foo_ServiceBundleFoo_instance:* com_android_sdv_sample_qux_ServiceBundleQux_instance:*
```

## Setup and Execution

### Build

```bash
m installclean && m
```

### Reset previously created VMs

```bash
cvd reset -y ; (yes | cvd rm) ; cvd clear
```

### Create 3 VM instances

```bash
# Create 1st VM.
sdv-cf create --instance_name=instance1
# Create 2nd VM.
sdv-cf create --instance_name=instance2
# Create 3rd VM.
sdv-cf create --instance_name=instance3
# List devices to detect serials of each VM.
# Example of output:
#   List of devices attached
#   0.0.0.0:6520    device
#   0.0.0.0:6521    device
#   0.0.0.0:6522    device
adb devices
# Set the SERIAL of the 1st VM
export SERIAL1=0.0.0.0:6520
# Set the SERIAL of the 2nd VM
export SERIAL2=0.0.0.0:6521
# Set the SERIAL of the 3rd VM
export SERIAL3=0.0.0.0:6522
```

### Setup global orchestration configurations for 1st VM

To apply global orchestration configurations set the
`persist.sdv.orchestrator_config_path` system property and reboot VM.

```bash
# Root device
adb -s $SERIAL1 root
# Enable debug and verbose logs
adb -s $SERIAL1 shell setprop persist.log.tag V
# Set system property
adb -s $SERIAL1 shell setprop persist.sdv.orchestrator_config_path "etc/orch/vm_qux_orch_config.textproto"
# Reboot device
adb -s $SERIAL1 reboot
```

### Setup global orchestration configurations for 2nd VM

To apply global orchestration configurations set the
`persist.sdv.orchestrator_config_path` system property and reboot VM.

```bash
# Root device
adb -s $SERIAL2 root
# Enable debug and verbose logs
adb -s $SERIAL2 shell setprop persist.log.tag V
# Set system property
adb -s $SERIAL2 shell setprop persist.sdv.orchestrator_config_path "etc/orch/vm_qux_orch_config.textproto"
# Reboot device
adb -s $SERIAL2 reboot
```

### Setup global orchestration configurations for 3rd VM

To apply global orchestration configurations set the
`persist.sdv.orchestrator_config_path` system property and reboot VM.

```bash
# Root device
adb -s $SERIAL3 root
# Enable debug and verbose logs
adb -s $SERIAL3 shell setprop persist.log.tag V
# Set system property
adb -s $SERIAL3 shell setprop persist.sdv.orchestrator_config_path "etc/orch/vm_foo_orch_config.textproto"
# Reboot device
adb -s $SERIAL3 reboot
```

### Verify ServiceBundleQux is started on the 1st VM

```bash
# Find service bundle in logcat
adb -s $SERIAL1 logcat -d *:F lifecycle_manager:* | grep 'Service bundle.*com.android.sdv.sample.qux.*ServiceBundleQux.*is started' || echo 'Bundle NOT FOUND'
```

### Verify ServiceBundleBar is started on the 2nd VM

```bash
# Find service bundle in logcat
adb -s $SERIAL2 logcat -d *:F lifecycle_manager:* | grep 'Service bundle.*com.android.sdv.sample.qux.*ServiceBundleQux.*is started' || echo 'Bundle NOT FOUND'
```

### Verify ServiceBundleFoo is started on the 3rd VM

```bash
# Find service bundle in logcat
adb -s $SERIAL3 logcat -d *:F lifecycle_manager:* | grep 'Service bundle.*com.android.sdv.sample.foo.*ServiceBundleFoo.*is started' || echo 'Bundle NOT FOUND'
```

### Check Publishing in 1st VM

Check that the `ServiceBundleQux` instance in VM1 sent the QuxMessage:

```bash
adb -s $SERIAL1 logcat *:F com_android_sdv_sample_qux_ServiceBundleQux_instance:*  | grep "Sent.*QuxMessage.*42"
```

### Check Publishing in 2nd VM

Check that the `ServiceBundleQux` instance in VM2 sent the QuxMessage:

```bash
adb -s $SERIAL2 logcat *:F com_android_sdv_sample_qux_ServiceBundleQux_instance:*  | grep "Sent.*QuxMessage.*42"
```

### Check Subscription in 3rd VM

Check that the `ServiceBundleFoo` instance in VM3 received the QuxMessage:

```bash
adb -s $SERIAL3 logcat *:F com_android_sdv_sample_foo_ServiceBundleFoo_instance:*  | grep "Received.*QuxMessage.*42"
```

### Check Permissions

Check service discovery allowing `ServiceBundleQux` to register `QuxMessage`
publishing.

```bash
adb -s $SERIAL1 logcat | grep 'audit message' | grep "Permitted by 'publisher' permission on message 'com.android.sdv.sample.qux.QuxMessage'"
```

```bash
adb -s $SERIAL2 logcat | grep 'audit message' | grep "Permitted by 'publisher' permission on message 'com.android.sdv.sample.qux.QuxMessage'"
```

Check service discovery allowing `ServiceBundleFoo` to subscribe to the
`QuxMessage` published by `ServiceBundleQux`.

```bash
adb -s $SERIAL3 logcat | grep 'audit message' | grep "Permitted by 'subscriber' permission on message 'com.android.sdv.sample.qux.QuxMessage'"
```

In allow scenario log contains: `Permitted by`.

In deny scenario log contains: `lacks 'publisher' permission` or `lacks 'subscriber' permission`.
