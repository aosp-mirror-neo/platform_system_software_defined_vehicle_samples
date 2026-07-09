# VSIDL and Middleware Rust Client Library Samples

Sample Consumer/Producer demonstrating SDV middleware communication (RPC, Pub/Sub) deployable in 3 ways: as Core service bundles, Core native services, or IVI native services.

## Overview

- **Business Logic**: The core business logic is implemented in [base_services](base_services).
  - **Producer**: Publishes sample data messages and hosts an Echo RPC server.
  - **Consumer**: Subscribes to the sample data topic and periodically sends Echo RPC requests to the Producer.
- **VSIDL Catalog**: All communication interfaces and topic structures are defined in the [catalog](catalog) directory. The deployment configurations, permissions, and IPC boilerplate are automatically generated from this catalog using VSIDL.

## Deployment Options

Each program (Consumer and Producer) can be built and run in three different configurations:

1. **Core Service Bundle**: Deployed as a service bundle inside an APEX on the SDV Core VM. These are managed and started by the **Lifecycle Manager** (Orchestrator).
   - Related files are in [service_bundles](service_bundles).
2. **Native Service on Core or IVI**: Run as a standalone native binary directly on the SDV Core VM or the IVI VM. These are started via Android **init** `.rc` scripts.
   - Related files are in [native_services](native_services).

---

## Build Instructions

### 1. Build IVI VM

In a new terminal, set a distinct output directory, source the environment, and build the IVI VM:

```bash
export OUT_DIR=out_ivi
source build/envsetup.sh
lunch sdv_ivi_cf-trunk_staging-userdebug
m
```

Start the IVI VM:

```bash
cvd create -base_instance_num=1 --config=sdv_ivi_instance1
```

### 2. Build SDV Core VM

In a separate terminal, source the environment and build the Core VM (uses default output directory `out`):

```bash
source build/envsetup.sh
lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
m
```

Start the Core VM:

```bash
cvd create -base_instance_num=2 --config=sdv_core_instance2 --gpu_mode=guest_swiftshader
```

---

## Sample Runs

Ensure you run `adb root` on the target device before starting the services.

### Sample Run 1: Consumer (Native on Core) + Producer (Native on IVI)

1. **Start the Producer** as a native service on the IVI VM (Instance 1):

   ```bash
   adb -s 127.0.0.1:6520 shell start sdv_mw_native_rs_producer
   ```

2. **Start the Consumer** as a native service on the Core VM (Instance 2):

   ```bash
   adb -s 127.0.0.1:6521 shell start sdv_mw_native_rs_consumer
   ```

### Sample Run 2: Consumer (Native on IVI) + Producer (Service Bundle on Core)

1. **Start the Producer** as a service bundle on the Core VM (Instance 2):

   ```bash
   adb -s 127.0.0.1:6521 shell sdv_service_bundle start local-vm:com.android.sdv.samples.mw.rs.Producer/default
   ```

2. **Start the Consumer** as a native service on the IVI VM (Instance 1):

   ```bash
   adb -s 127.0.0.1:6520 shell start sdv_mw_native_rs_consumer
   ```

---

## Verification

You can verify successful communication by checking the logs of the running processes.

### Expected Logs

Run `adb logcat` on the respective VM to observe the RPC requests/responses and pub/sub message deliveries.

**On the Producer VM, look for:**
- `Publishing on SampleData#SAMPLE_TOPIC` (Indicates the Producer is sending data)
- `Received request on Producer/SampleService: EchoRequest` (Indicates the Producer received an RPC call)

**On the Consumer VM, look for:**
- `Received message on SampleData#SAMPLE_TOPIC` (Indicates the Consumer received the data)
- `Received response on Consumer/SampleService: EchoResponse` (Indicates the Consumer received the RPC reply)

