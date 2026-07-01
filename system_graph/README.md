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

# VSIDL System Graph Sample

## Introduction

This sample demonstrates the use of the **VSIDL System Graph** to declaratively
define the deployment topology, orchestration rules, packaging, and other
configurations of a Software-Defined Vehicle (SDV) directly within VSIDL.

The System Graph extends VSIDL to model the full deployment graph, enabling:

-   **Compile-time validation** of architectural rules and security policies.
-   **Automated configuration generation**, reducing boilerplate, developer
    friction, and manual errors.

## System Graph Concepts Demonstrated

This sample consists of a system with two service bundles: `Manager` and
`Monitor`. The `catalog/` directory demonstrates the primary syntactic
structures introduced by the System Graph:

### 1. Service Bundle Interfaces (`tire.vsidl`)

Defines the logical interfaces and communication contracts for the service
bundles.

-   `Manager`: Publishes `TirePressure` and serves `TireService` (RPC).
-   `Monitor`: Subscribes to `TirePressure` and calls `TireService` (RPC).

### 2. APEX Build Rules (`apex.vsidl`)

The `apex` block acts as the source of truth for physical packaging of service
bundles into Android Pony EXpress (APEX) artifacts.

-   **`manager` APEX**: Packages the `Manager` service bundle, defining its
    `version_name`, `version_number`, `log_tag`, and custom `metadata`.
-   **`monitor` APEX**: Packages the `Monitor` service bundle similarly.

By declaring this in VSIDL, the compiler automatically generates the
corresponding `Android.bp` definitions and APEX metadata files (such as
`sdv_service_bundles_manifest.textproto`).

### 3. System Topology & Orchestration (`host.vsidl`)

The `host` and `vm` blocks define the runtime architecture. They specify how
service bundles are instantiated and their lifecycle behaviors (Orchestration).

-   **Host & VM Definition**: Defines a single host (`MyHost`) with one VM
    (`vm1`).
-   **Instances**:
    -   Instantiates `Manager` as `instance`. Its lifecycle is explicitly
        configured to start unconditionally via a local `instances_states` rule.
    -   Instantiates `Monitor` as `instance` and assigns it to the `auto_start`
        group. It also includes a `health` configuration block that defines
        heartbeat tracking parameters (e.g., `initial_delay_ms`, `period_ms`).
-   **Orchestration**: The `orchestration` block defines VM-wide state triggers.
    It specifies that all instances in the `auto_start` group should start when
    the system state satisfies `"ON || POWER_OFF_EXIT || SUSPEND_TO_RAM_EXIT"`.

### 4. Automated Security (Permissions/ACLs)

Notice that there are no manual permission or ACL configuration files defined in
the source catalog. Because the VSIDL compiler has a complete, declarative view
of the system graph (knowing exactly which instances of `Manager` and `Monitor`
exist and how they are intended to communicate), it **automatically generates
the most restrictive Principle of Least Privilege permissions** (e.g.,
`permissions.textproto`) to secure the pub/sub channels and RPC interfaces.

### 5. Integration of Handwritten Code (hwc)

While VSIDLC can generate a default behavior as a starting point, applications
need to customize this to their specific needs. The `hwc` folder contains the
handwritten code and an Android.bp that specifies a Soong module to build it.

In VSIDL, you can specify which Soong module to use like this
(`catalog/apex.vsidl`):

```textproto
service_bundle_manifest {
    name: "Monitor"
    service_bundle: "Monitor"
    native_library: "libsdv_lm_com_android_sdv_sample_system_graph_monitor_hwc"
}
```

In case you don't have the source code of a library, create a `prebuilt_etc`
Soong module to specify where to copy it within the APEX.

```textproto
prebuilt_etc {
    name: "my_lib",
    src: "my_lib.so",
    relative_install_path: "Monitor",
    filename: "my_lib.so",
    installable: false,
}
```

Use VSIDL to include it in the APEX and set it for a specific service bundle:

```textproto
apex {
    name: "monitor"
    prebuilt_etc: "my_lib"

    service_bundle_manifest {
        name: "Monitor"
        service_bundle: "Monitor"
        native_library_path: "etc/my_lib.so"
    }
}
```

## Running the Sample

The commands for generating the middleware, building the APEXes, and running the
service bundles on a Cuttlefish device are already documented in
[out/README.md](out/README.md).

## Health Monitor

The Health Monitor (HM) agent continuously tracks the health and lifecycle state
of the service bundles running on the VM. You can inspect the current health
status of a specific instance using the `dumpsys` command via `adb shell`.

Note: For health monitor to pick up the instances, the service bundles have to
be started via orchestrator config, not using `sdv_service_bundle start`:

```bash
adb shell setprop persist.sdv.orchestrator_config_path "etc/orch/vm_vm1_orch_config.textproto"
adb reboot
```

For example, to check the health status of the `Manager` instance, you can run
the following command. The output will show its current recovery state,
lifecycle state, and overall health status:

```bash
adb shell dumpsys com.google.sdv.ISdvAgent/hm | grep -B 1 -A 3 "com.android.sdv.sample.system_graph.monitor.Monitor"
```

You should see something like the following output, reporting that the service
bundle instance is healthy:

```text
MONITOR 0:
ID: FQIN: instance1:com.android.sdv.sample.system_graph.monitor.Monitor/instance
is_healthy: Healthy
last_hb_event: Ok(TrackingHeartbeat(ReceivedHeartbeat(SystemTime { tv_sec: 1782478084, tv_nsec: 565822869 })))
monitor_alive: true
--
MONITOR 1:
ID: FQIN: instance1:com.android.sdv.sample.system_graph.monitor.Monitor/instance
Recovery State: Normal
Lifecycle State: Started
Health Status: Healthy
```
