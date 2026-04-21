<!-- Copyright (C) 2026 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

    http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License. -->

# SDV ConCal and OverrideLibrary Sample Implementation

The sample contains a test implementation for the ConCal service and library
which can apply ConfigOverride messages to the config. It shows the syntax for
ConfigOverride messages.

## ConCal Demo Application

The samples include a reference implementation of the ConCal server along with a
sample client. The client registers a configuration in ConCal, updates it via
overrides, and performs a rollback. The ConCal service is defined in an apex. It
implements Lifecycle Manager interface. To run the demo, follow the steps below:

1.  Start the sample ConCal server

    ```bash
    adb root
    adb shell sdv_service_bundle start local-vm:com.android.sdv.sample.oem.concal.SampleOemConCalServiceBundle/default
    ```

    The output `ConCalServer service bundle started` printed in `logcat` means
    that the server was successfully launched.

2.  Run the sample ConCal client

    ```bash
    adb root
    adb shell sdv_service_bundle start local-vm:com.android.sdv.sample.oem.concal.SampleOemConCalClientServiceBundle/sample
    ```

3.  Once executed the client will register the following configuration and you
    will see the output as in
    [expected client stdout file](`cat ./client_stdout.txt`)

## SDV ConCal Sample Code Generation

To generate code from the VSIDL definitions, run the following command from
`system/software_defined_vehicle/automotive_services/concal/`:

```bash
vsidlc   --catalog-path catalog/     --output-path ../../samples/concal/
```

If you get an error that *vsidlc* is not found, build it first:

```bash
mm vsidlc
```

## ConCal Config Override Library

1.  Setup environment

    ```bash
    source build/envsetup.sh
    lunch aosp_cf_x86_64_sdv_core-userdebug
    m
    m lib_override_tests
    ```

2.  Run the device

    ```bash
    cvd start
    ```

3.  Run tests

    ```bash
    atest lib_override_tests
    ```
