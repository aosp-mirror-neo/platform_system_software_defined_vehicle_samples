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

# SDV C++ gRPC Integration Test with Middleware

This sample C++ gRPCio client is meant to check the compatibility with services
using Middleware.

To run the test manually:

## Build the SDV VM

Setup the environment and build the SDV VM.

```bash
export OUT_DIR=out_sdv
source build/envsetup.sh
lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
m
```

## Run SDV VM

```bash
sdv-cf create --instance_name=instance1
```

Ensure that samples are executed in root mode in this VM by executing:

```bash
adb -s 0.0.0.0:6520 root
```

## Launch UserPreferences C++ client

Note that UserPreferences server is part of pre-installed APEX and is launched
by default.

```bash
adb -s 0.0.0.0:6520 shell sdv_user_preferences_client_cpp
```

## Check the logs

For server:

```bash
adb -s 0.0.0.0:6520 logcat | grep "sdv_user_preferences:"
# Expect messages like:
I sdv_user_preferences_service_stable::admin_service_impl: Successfully added user: User { id: 1, flags: 1 }
I sdv_user_preferences_service_stable::admin_service_impl: User 1 was successfully deleted
```

For client:

```bash
adb -s 0.0.0.0:6520 logcat | grep "sdv_user_preferences_client_cpp:"
# Expect messages like:
I sdv_user_preferences_client_cpp: User created successfully
I sdv_user_preferences_client_cpp: User deleted successfully
```
