# Harry Demo Publisher

The `harry_demo_publisher` is a standalone SDV Comms publisher used for headless Display Safety testing and HAR validation.

Instead of running the legacy gRPC translators or the old Demo Sequence bundles, this native Rust binary hooks directly into the SOME/IP middleware via SDV Comms and feeds predefined scenarios (e.g. `highway` or `city`) to the HAR VM. It updates Speed, RPM, Gears, Tire Pressures, and Telltales at fixed frequencies.

## Usage

Since `harry_demo_publisher` is now a Service Bundle managed by the SDV orchestrator, its lifecycle is handled automatically via orchestration configurations during boot. 

You can configure its behavior using standard Android system properties:

**To skip the demo sequence on boot:**
```bash
adb shell setprop ro.boot.display_safety.skip_demo_seq true
```
*(Note: As this is a boot property, you will need to set it in advance or reboot for it to take effect).*

**To set a specific demo scenario to run (defaults to "highway"):**
```bash
adb shell setprop vendor.display_safety.demo_scenario city
```

## Testing
This module is fully covered by Rust unit tests:
```bash
atest harry_demo_publisher_test
```
