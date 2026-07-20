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
