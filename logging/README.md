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

# AAOS SDV logging API sample

Sample code that shows how the C++ logging APIs should be used, with toggles for
testing compile-time and run-time behavior.

The APIs used here are standard Android logging APIs. For more information, see:

*   <https://developer.android.com/studio/command-line/logcat>
*   <https://developer.android.com/ndk/reference/group/logging>
*   <https://source.android.com/docs/core/tests/debug/understanding-logging>

## Example usage

### Basic log sample: `logging.cpp`

The basic log sample presents writing to the `main` Android log buffer. See
[Android documentation](https://developer.android.com/studio/command-line/logcat#alternativeBuffers)
for more info on Android log buffers.

The sample contains an example of assert-like `CHECK(condition)` log, that logs
a FATAL-level message if the condition is false.

*   Setup environment:

    ```bash
    source build/envsetup.sh
    lunch aosp_cf_x86_64_sdv_core-userdebug
    m
    ```

*   Launch SDV device:

    ```bash
    cvd start
    # Expect tons of logs finishing by "Virtual device booted successfully"
    ```

*   Start a new terminal and shell:

    ```bash
    adb shell
    ```

*   Run the sample:

    ```bash
    /apex/com.android.sdv.sample.logging/bin/logging_sdv_sample
    ```

*   To run the sample, making the `CHECK()` fail, simply pass any command line
    arguments:

    ```bash
    /apex/com.android.sdv.sample.logging/bin/logging_sdv_sample test
    ```

This sample also:

*   Uses a function defined in `library_logging.cpp`, which shows an example of
    overriding the log tag (filtering name) for logs emitted from a library (or
    just a particular `.cpp` file) using the `LOG_TAG` macro,

*   Performs an FFI call into a Rust function defined in
    `library_logging_ffi.rs` that uses Rust logging APIs. The logging
    initialization on the C++ side takes care of initializing the Rust logger as
    well.

### Structured logging sample: `structured_logging.cpp` and `structured_logging.rs`

*   Run the sample, logging to the `events` log buffer:

    ```bash
    /apex/com.android.sdv.sample.logging/bin/structured_logging_sdv_sample       # C++ sample
    # TODO: b/361610453 - add to com.android.sdv.sample.logging
    structured_logging_sdv_rust_sample  # Rust sample
    ```

The structured log API writes structured log data, rather than free text, to the
`event` android buffer.

Structured data is logged using the
[event list API](https://cs.android.com/android/platform/superproject/+/master:system/logging/liblog/include/log/log_event_list.h),
and it's always logged with INFO priority, and with a numeric tag ID.

A .logtags file may be defined with a "logtags" attribute in Android.bp. When
given, logcat will use it to derive the tag name from the numeric tag ID. The
tag name can then be used for filtering structured logs. For more details and
the description of the file format, see comment in
[logcat `event.logtags` file](https://cs.android.com/android/platform/superproject/+/master:system/logging/logcat/event.logtags).

During the build process, all logtags files get merged and put into
/system/etc/event-log-tags file in the Android system image.

### Compile time log filtering sample: `compile_time_log_filtering.cpp`

This sample contains a couple macros that can be adjusted to disable some logs
at compile time. Please see the source code for details.

### Compile time log filtering sample (Rust): `compile_time_log_filtering_rs`

This sample shows how different variants of `liblog_rust` library can be
depended upon to disable some logs at compile time. Please see the Android.bp
for an example.

The compile-time log level filter will apply only to this binary and all
statically linked dependencies. Shared library dependencies, including Rust
`.dylib.so` will not be affected unless they themselves use an appropriate
variant of `liblog_rust` dependency.

Note: Rust libraries in Android are linked dynamically by default, use
`prefer_rlib: true` to switch to static linking for rustlibs dependencies. See
<https://source.android.com/docs/setup/build/rust/building-rust-modules/library-modules#linkage-rust-library-rust-ffi>
for details.

### Log filtering sample: `log_filtering.cpp`

*   Run the sample, setting the minimum log priority to `WARN`:

    ```bash
    LOGLEVEL=WARNING /apex/com.android.sdv.sample.logging/bin/log_filtering_sdv_sample
    ```

Log filtering is also affected by system properties:

*   For all logs with tag `<tag>`:

    *   `log.tag.<tag>`
    *   `persist.log.tag.<tag>`

*   For all logs in the system:

    *   `log.tag`
    *   `persist.log.tag`

Each of those can be set to V/D/I/W/E to select desired log level, and they are
checked in order.

The effective log level is the level set on the first system property that has a
value set, which may be lower or higher than the log level set by application
with a `__android_log_set_minimum_priority` call. Only if none of the properties
is set, the level configured with `__android_log_set_minimum_priority` applies.

For more details, see
[logging system overview](https://developer.android.com/studio/command-line/logcat#Overview)
in Android documentation.

*   Run the sample, setting the default log tag to `example_tag`:

    ```bash
    LOGTAG=example_tag /apex/com.android.sdv.sample.logging/bin/log_filtering_sdv_sample
    ```

The sample also contains a commented out `LOG_TAG` macro definition that can be
used to set the log tag for all log messages. The tag set this way overrides the
one set at runtime with `__android_log_set_default_tag`.

If `LOG_TAG` macro is not defined and the application does not call
`__android_log_set_default_tag`, the default tag is the result of
`getprogname()`, i.e. the executable name.

### Basic Rust log sample: `logging.rs`

The sample uses logging macros defined by `log` crate to write to the `main`
Android log buffer. The executable must call `sdv_log::init_logger` first or all
logs will be dropped.

The sample also:

*   Calls into a Rust library function. Rust libraries can use the same `log`
    crate macros, but should not initialize the logger themselves.

*   Calls a C++ library function, which uses C++ interfaces for logging.
    `sdv_log::init_logger` Rust call takes care of initializing the C++ logger.

### Basic sample of logging in Rust Service Bundle: `logging_in_service_bundle.rs`

The sample relies on `sdv_lifecycle_client::register_service_bundle!` macro to
initialize the logger with the log tag of
`com_android_sdv_sample_logging_LoggingSampleServiceBundle_instance`. Any
subsequent logger initialization in the Service Bundle will fail. After the
logger is intialized, the Service Bundle relies on `log` crate to write log
records to the Android log buffer. To try out the sample:

*   Run the VM

```bash
cvd create
adb wait-for-device && adb root
```

*   Create the Service Bundle

```bash
adb shell sdv_service_bundle create local-vm:com.android.sdv.sample.logging.LoggingSampleServiceBundle/instance

# Verifies that the log record exists:
adb logcat -s com_android_sdv_sample_logging_LoggingSampleServiceBundle_instance | grep "Logging sample service bundle successfully created!"
```

*   Start the Service Bundle

```bash
adb shell sdv_service_bundle start local-vm:com.android.sdv.sample.logging.LoggingSampleServiceBundle/instance

# Verifies that the log record exists:
adb logcat -s com_android_sdv_sample_logging_LoggingSampleServiceBundle_instance | grep "Logging sample service bundle successfully started!"

# TODO: b/437239323 - do verification after issue is fixed
# Verifies that the log written from linked C++ library exists with the same log tag:
# adb logcat -s com_android_sdv_sample_logging_LoggingSampleServiceBundle_instance | grep "INFO log from C++ library"
```

*   Stop the Service Bundle

```bash
adb shell sdv_service_bundle stop local-vm:com.android.sdv.sample.logging.LoggingSampleServiceBundle/instance

# Verifies that the log record exists:
adb logcat -s com_android_sdv_sample_logging_LoggingSampleServiceBundle_instance | grep "Logging sample service bundle successfully stopped!"
```

### Basic sample of logging in C++ Service Bundle: `logging_in_service_bundle.cpp`

The sample relies on `REGISTER_SERVICE_BUNDLE` macro to initialize the logger
with the log tag of
`com_android_sdv_sample_logging_LoggingSampleServiceBundleCpp_instance`. Any
subsequent logger initialization in the Service Bundle cannot overwrite the tag.
After the logger is intialized, the Service Bundle can write log records to the
corresponding log buffer. To try out the sample:

*   Run the VM

```bash
cvd create
adb wait-for-device && adb root
```

*   Create the Service Bundle

```bash
adb shell sdv_service_bundle create local-vm:com.android.sdv.sample.logging.LoggingSampleServiceBundleCpp/instance

# Verifies that the log record exists:
adb logcat -s com_android_sdv_sample_logging_LoggingSampleServiceBundleCpp_instance | grep "Logging sample service bundle CPP successfully created!"
```

*   Start the Service Bundle

```bash
adb shell sdv_service_bundle start local-vm:com.android.sdv.sample.logging.LoggingSampleServiceBundleCpp/instance

# Verifies that the log record exists:
adb logcat -s com_android_sdv_sample_logging_LoggingSampleServiceBundleCpp_instance | grep "Logging sample service bundle CPP successfully started!"

# TODO: b/437239323 - do verification after issue is fixed
# Verifies that the log written from linked Rust library exists with the same log tag:
# adb logcat -s com_android_sdv_sample_logging_LoggingSampleServiceBundleCpp_instance | grep "INFO log from Rust library"
```

*   Stop the Service Bundle

```bash
adb shell sdv_service_bundle stop local-vm:com.android.sdv.sample.logging.LoggingSampleServiceBundleCpp/instance

# Verifies that the log record exists:
adb logcat -s com_android_sdv_sample_logging_LoggingSampleServiceBundleCpp_instance | grep "Logging sample service bundle CPP successfully stopped!"
```

### Basic sample of logging with custom log tag in Rust Service Bundle

The sample relies on `sdv_lifecycle_client::register_service_bundle!` macro to
initialize the logger with the log tag configured in Service Bundle manifest
textproto. Any subsequent logger initialization in the Service Bundle will fail.
After the logger is intialized, the Service Bundle relies on `log` crate to
write log records to the Android log buffer. To try out the sample:

*   Run the VM

```bash
cvd create
adb wait-for-device && adb root
```

*   Create the Service Bundle

```bash
adb shell sdv_service_bundle create local-vm:com.android.sdv.sample.logging.LoggingSampleServiceBundleWithCustomTag/instance

# Verifies that the log record exists:
adb logcat -s logging_sample_service_bundle_with_custom_tag | grep "Logging with custom log tag sample service bundle successfully created!"
```

*   Start the Service Bundle

```bash
adb shell sdv_service_bundle start local-vm:com.android.sdv.sample.logging.LoggingSampleServiceBundleWithCustomTag/instance

# Verifies that the log record exists:
adb logcat -s logging_sample_service_bundle_with_custom_tag | grep "Logging with custom log tag sample service bundle successfully started!"
```

*   Stop the Service Bundle

```bash
adb shell sdv_service_bundle stop local-vm:com.android.sdv.sample.logging.LoggingSampleServiceBundleWithCustomTag/instance

# Verifies that the log record exists:
adb logcat -s logging_sample_service_bundle_with_custom_tag | grep "Logging with custom log tag sample service bundle successfully stopped!"
```

### Basic sample of logging with custom log tag in C++ Service Bundle

The sample relies on `REGISTER_SERVICE_BUNDLE` macro to initialize the logger
with the log tag configured in Service Bundle manifest textproto. Any subsequent
logger initialization in the Service Bundle cannot overwrite the tag. After the
logger is intialized, the Service Bundle can write log records to the
corresponding log buffer. To try out the sample:

*   Run the VM

```bash
cvd create
adb wait-for-device && adb root
```

*   Create the Service Bundle

```bash
adb shell sdv_service_bundle create local-vm:com.android.sdv.sample.logging.LoggingSampleServiceBundleWithCustomTagCpp/instance

# Verifies that the log record exists:
adb logcat -s logging_sample_service_bundle_with_custom_tag_cpp | grep "Logging with custom log tag sample service bundle CPP successfully created!"
```

*   Start the Service Bundle

```bash
adb shell sdv_service_bundle start local-vm:com.android.sdv.sample.logging.LoggingSampleServiceBundleWithCustomTagCpp/instance

# Verifies that the log record exists:
adb logcat -s logging_sample_service_bundle_with_custom_tag_cpp | grep "Logging with custom log tag sample service bundle CPP successfully started!"
```

*   Stop the Service Bundle

```bash
adb shell sdv_service_bundle stop local-vm:com.android.sdv.sample.logging.LoggingSampleServiceBundleWithCustomTagCpp/instance

# Verifies that the log record exists:
adb logcat -s logging_sample_service_bundle_with_custom_tag_cpp | grep "Logging with custom log tag sample service bundle CPP successfully stopped!"
```
