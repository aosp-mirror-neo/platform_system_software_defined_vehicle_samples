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

# SDV CORE: Critical User Journey 22

The sample based on [CUJ-8](../cuj-core-8/README.md), which demonstrates 3
service bundles `Foo`, `Bar` and `Baz` with VSIDL, MW, Lifecycle, FQIN,
UnitType, APEX deployment, cross VM Pub/Sub.

This sample additionally demonstrates Orchestration configurations, ACLs and
focuses on cross VM RPC (including streaming) and cross VM Pub/Sub communication of service bundles
`Foo` and `Bar`.

## Components

### VSIDL, Service Bundles, MW, packaging

Please, read the [CUJ-8 README](../cuj-core-8/README.md) to get familiar with
[CUJs VSIDL catalog](/system/software_defined_vehicle/samples/cujs/catalog),
service bundles `ServiceBundleFoo` and `ServiceBundleBar`.

It also extends `FooRPC` in `foo_rpc.proto` to
demonstrate streaming RPC capabilities.

### Lifecycle management

`ServiceBundleFoo` and `ServiceBundleBar` implement the service bundle trait to
react on the create, start, stop and destroy events.

### Orchestration

Orchestration provides
[a set of configuration files](../configs/orchestration/README.md).

The following configuration files are explicitly used for this CUJ:

*   `vm_bar_orch_config.textproto` global configuration to automatically start
    `ServiceBundleBar` on startup,
*   `vm_foo_orch_config.textproto` global configuration to automatically start
    `ServiceBundleFoo` on startup.

### ACLs

ACLs policy is stored in the file
[foo_bar_service_bundles_acls.textproto](/system/software_defined_vehicle/samples/cujs/configs/acls/foo_bar_service_bundles_acls.textproto)
and allows `ServiceBundleBar` to discover and subscribe to `FooMessage`.

### Gathering logs

To gather `ServiceBundleFoo` and `ServiceBundleBar` logs use the logcat
filtering:

```bash
adb logcat *:F com_android_sdv_sample_foo_ServiceBundleFoo_instance:* com_android_sdv_sample_bar_ServiceBundleBar_instance:*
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

### Create 2 VM instances

```bash
# Create 1st VM.
sdv-cf create --instance_name=instance1
# Create 2nd VM.
sdv-cf create --instance_name=instance2
# List devices to detect serials of each VM.
# Example of output:
#   List of devices attached
#   0.0.0.0:6520    device
#   0.0.0.0:6521    device
adb devices
# Set the SERIAL of the 1st VM
export SERIAL1=0.0.0.0:6520
# Set the SERIAL of the 2nd VM
export SERIAL2=0.0.0.0:6521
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
adb -s $SERIAL1 shell setprop persist.sdv.orchestrator_config_path "etc/orch/vm_foo_orch_config.textproto"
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
adb -s $SERIAL2 shell setprop persist.sdv.orchestrator_config_path "etc/orch/vm_bar_orch_config.textproto"
# Reboot device
adb -s $SERIAL2 reboot
```

### Verify ServiceBundleFoo is started on the 1st VM

```bash
# Find service bundle in logcat
adb -s $SERIAL1 logcat -d *:F lifecycle_manager:* | grep 'Service bundle.*com.android.sdv.sample.foo.*ServiceBundleFoo.*is started' || echo 'Bundle NOT FOUND'
```

### Verify ServiceBundleBar is started on the 2nd VM

```bash
# Find service bundle in logcat
adb -s $SERIAL2 logcat -d *:F lifecycle_manager:* | grep 'Service bundle.*com.android.sdv.sample.bar.*ServiceBundleBar.*is started' || echo 'Bundle NOT FOUND'
```

### Check Publishing

Check `ServiceBundleFoo` sent the FooMessage:

```bash
adb -s $SERIAL1 logcat *:F com_android_sdv_sample_foo_ServiceBundleFoo_instance:* com_android_sdv_sample_bar_ServiceBundleBar_instance:*  | grep "Sent.*FooMessage.*42"
```

### Check Subscription

Check `ServiceBundleBar` received the FooMessage:

```bash
adb -s $SERIAL2 logcat *:F com_android_sdv_sample_foo_ServiceBundleFoo_instance:* com_android_sdv_sample_bar_ServiceBundleBar_instance:*  | grep "Received.*FooMessage.*42"
```

### Check RPC request

```bash
adb -s $SERIAL2 logcat *:F com_android_sdv_sample_foo_ServiceBundleFoo_instance:* com_android_sdv_sample_bar_ServiceBundleBar_instance:*  | grep -A 10 "GetFooRequest "
```

### Check RPC response

```bash
adb -s $SERIAL2 logcat *:F com_android_sdv_sample_foo_ServiceBundleFoo_instance:* com_android_sdv_sample_bar_ServiceBundleBar_instance:*  | grep -A 10 "GetFooResponse "
```

### Check Streaming RPC

Check `ServiceBundleBar` called the Streaming RPC on `ServiceBundleFoo`:

#### Server Streaming
Verify responses from server on client VM:
```bash
adb -s $SERIAL2 logcat *:F com_android_sdv_sample_foo_ServiceBundleFoo_instance:* com_android_sdv_sample_bar_ServiceBundleBar_instance:* | grep "fooServerStream Response:"
```

#### Client Streaming
Verify requests received on server VM:
```bash
adb -s $SERIAL1 logcat *:F com_android_sdv_sample_foo_ServiceBundleFoo_instance:* | grep "Request: fooClientStream request:"
```

### Check ACLs

<!-- TODO(lamzin): Update instruction when ACLs are enforced. -->

Check service discovery allowing `ServiceBundleFoo` to register `FooMessage`
publishing and `FooRPC`.

```bash
adb -s $SERIAL1 logcat | grep 'audit message'
```

Check service discovery allowing `ServiceBundleBar` to subscribe to `FooMessage`
and call `FooRPC`.

```bash
adb -s $SERIAL2 logcat | grep 'audit message'
```

In allow scenario log contains: `allows access to`.

In deny scenario log contains: `denies access to`.
