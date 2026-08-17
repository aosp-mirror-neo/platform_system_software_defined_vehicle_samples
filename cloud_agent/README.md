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

# Cloud Agent Sample

This sample demonstrates how to interface the SDV comms stack with NATS.

## Prerequisites

1.  **Cuttlefish Instance**: Ensure you have an active Cuttlefish instance
    running SDV Core.

    ```bash
    cvd create --config sdv_core_instance1
    ```

2.  **Environment Setup**: Initialize your environment with the correct lunch
    target.

    ```bash
    source build/envsetup.sh
    lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
    ```

## Building the Integration Tests

To build the integration tests for the `cloud_agent`:

```bash
build_sdk build '{"targets": ["sdv_cloud_agent_tests"]}'
```

## Running the Integration Tests

The integration tests run on the device and require root privileges. They also
use a template that temporarily disables authorization enforcement to allow
local testing.

To run the tests:

```bash
ANDROID_SERIAL=127.0.0.1:6520 atest sdv_cloud_agent_tests
```

*(Replace `127.0.0.1:6520` with your actual device serial if different).*

The test verifies:

-   `LockCommand` forwarding (parsing from bytes and publishing to
    `cloud-lock-command`).
-   `RechargeCommand` forwarding (wrapping raw bytes into `BytesValue` and
    publishing to `recharge-command` with matching message type).

## Manual End-to-End Testing

To test `sdv_cloud_agent` manually with a running NATS server:

1.  **Start NATS Server on Host**: Run NATS with JetStream enabled on port
    `4223`:

    ```bash
    nats-server -p 4223 -js
    ```

2.  **Setup Port Forwarding**: Forward port `4223` from the virtual device to
    your host:

    ```bash
    adb reverse tcp:4223 tcp:4223
    ```

3.  **Run the Cloud Agent on the Device**: Ensure you have root privileges and
    start the agent binary on the device, passing the vehicle identification
    number (VIN) as an argument:

    ```bash
    adb root
    adb shell RUST_LOG=info /system/bin/sdv_cloud_agent sample-vin
    ```

    The agent will connect to NATS and subscribe to the configured topics:

    -   `services.sample-vin.charge`
    -   `services.sample-vin.remote-lock`

4.  **Publish a Test Message from Host**: In a separate terminal on the host,
    publish a message to one of the subscribed topics using the `nats` CLI:

    ```bash
    nats pub -s 127.0.0.1:4223 services.sample-vin.charge "manual_charge_test"
    ```

5.  **Verify Delivery**: Check the agent output or inspect `logcat`:

    ```bash
    adb logcat -d | grep -i cloud_agent
    ```

    You should see:

    ```
    Received message on NATS topic: services.sample-vin.charge
    Message written to the publication
    ```

## Configuring the NATS Connection

`sdv_cloud_agent` supports custom NATS server addresses, TLS, and authentication
via command-line arguments and environment variables. If not specified, it
defaults to `127.0.0.1:4223`.

### Server Address

-   **CLI Argument**: `sdv_cloud_agent <VIN> [NATS_URL]`

    ```bash
    adb shell /system/bin/sdv_cloud_agent sample-vin nats://192.168.1.100:4222
    ```
-   **Environment Variable**: `NATS_URL` or `NATS_ADDRESS`

    ```bash
    adb shell "NATS_URL=tls://nats.mycloud.example.com:4222 /system/bin/sdv_cloud_agent sample-vin"
    ```

### Authentication & TLS Options

-   **Username / Password**: `NATS_USER` and `NATS_PASSWORD`
-   **Token**: `NATS_TOKEN`
-   **Root CA Certificate**: `NATS_CA_CERT` (path to PEM/DER certificate file on
    device)
-   **Client Certificate / Key (mTLS)**: `NATS_CLIENT_CERT` and
    `NATS_CLIENT_KEY`
-   **Force TLS**: `NATS_REQUIRE_TLS=true` (or use `tls://` URL prefix)

### Testing with Sample TLS & mTLS Certificates

Pre-generated test certificates are provided in the `certs/` directory (which
can also be regenerated using `certs/generate_certs.sh`):

1.  **Start NATS with TLS / mTLS on host**:

    ```bash
    nats-server -p 4226 \
      --tls \
      --tlscert system/software_defined_vehicle/samples/cloud_agent/certs/server.crt \
      --tlskey system/software_defined_vehicle/samples/cloud_agent/certs/server.key \
      --tlscacert system/software_defined_vehicle/samples/cloud_agent/certs/ca.crt \
      --tlsverify \
      -js
    ```

2.  **Push certificates to the device and set up port reverse**:

    ```bash
    adb reverse tcp:4226 tcp:4226
    adb push system/software_defined_vehicle/samples/cloud_agent/certs/ca.crt /data/local/tmp/ca.crt
    adb push system/software_defined_vehicle/samples/cloud_agent/certs/client.crt /data/local/tmp/client.crt
    adb push system/software_defined_vehicle/samples/cloud_agent/certs/client.key /data/local/tmp/client.key
    ```

3.  **Run `sdv_cloud_agent` with mTLS**:

    ```bash
    adb root
    adb shell "NATS_CA_CERT=/data/local/tmp/ca.crt \
               NATS_CLIENT_CERT=/data/local/tmp/client.crt \
               NATS_CLIENT_KEY=/data/local/tmp/client.key \
               RUST_LOG=info \
               /system/bin/sdv_cloud_agent sample-vin tls://127.0.0.1:4226"
    ```

4.  **Publish from host over mTLS**:

    ```bash
    nats pub -s tls://127.0.0.1:4226 \
      --tlsca system/software_defined_vehicle/samples/cloud_agent/certs/ca.crt \
      --tlscert system/software_defined_vehicle/samples/cloud_agent/certs/client.crt \
      --tlskey system/software_defined_vehicle/samples/cloud_agent/certs/client.key \
      services.sample-vin.charge "tls_mtls_test_payload"
    ```
