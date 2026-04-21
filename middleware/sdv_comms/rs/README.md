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

# SDV Commstack Samples

## RPC

Sample client and server communicating over SDV RPC.

### Build

```bash
  cd path/to/android-repo
  source build/envsetup.sh
  lunch aosp_cf_x86_64_sdv_core-trunk_staging-userdebug
  m
```

### Test RPC (cross-VM)

1.  Launch 1st SDV VM

    ```bash
    sdv-cf create --instance_name=instance1 --authz_enable=false
    ```

2.  Launch 2nd SDV VM

    ```bash
    sdv-cf create --instance_name=instance2 --authz_enable=false
    ```

3.  Restart ADB as root

    ```bash
    adb -s 0.0.0.0:6520 root && adb -s 0.0.0.0:6521 root
    ```

4.  Start a new terminal and run SDV RPC server on 1st VM

    ```bash
    adb -s 0.0.0.0:6520 shell sdv_comms_sample_rpc_server_rs
    ```

5.  Start a new terminal and run SDV RPC client on 2nd VM

    ```bash
    adb -s 0.0.0.0:6521 shell sdv_comms_sample_rpc_client_rs
    ```

6.  Verify the logs

    ```bash
    adb -s 0.0.0.0:6521 logcat | grep sample_rpc_client
    # Expect some logs finishing by "sample_rpc_client: Received response: hello_world"
    ```

#### Performance measurements

The performance client sdv_comms_performance_rpc_client_rs supports an optional
--payload-size argument (in bytes) for latency and throughput tests. The default
payload size is 0 bytes. For complete information and all options, run:

````
```bash
adb -s 0.0.0.0:6520 shell sdv_comms_performance_rpc_client_rs --help
```
````

1.  To measure latency on same VM

    ```bash
    adb -s 0.0.0.0:6520 shell sdv_comms_performance_rpc_client_rs latency
    ```

2.  To measure latency cross VM

    ```bash
    adb -s 0.0.0.0:6521 shell sdv_comms_performance_rpc_client_rs latency
    ```

3.  To measure throughput on same VM

    ```bash
    adb -s 0.0.0.0:6520 shell sdv_comms_performance_rpc_client_rs throughput
    ```

4.  To measure throughput cross VM

    ```bash
    adb -s 0.0.0.0:6521 shell sdv_comms_performance_rpc_client_rs throughput
    ```

5.  Check the results. They are printed in terminal and in logcat. E.g. logcat:

    ```bash
    adb -s 0.0.0.0:6521 logcat | grep rpc_performance_client
    ```

## CommStack Client App

To make this work, start (restart) VM with authz disabled to make the client app
work with SDV Authz . This is a workaround [bug](http://b/398938869)

```bash
cvd create --extra_kernel_cmdline="androidboot.sdv.authz.enable=false"
```

```sh
adb shell /system/bin/sdv_comms_client_rs
```

Available commands:

```none
SDV CommStack Client App

Usage: sdv_comms_client_rs <COMMAND>

Commands:
  discover          Displays a list of available publications [Not implemented]
  publish           Creates a new publication and writes messages into it
  subscribe         Subscribe and read messages from the specified publications
  subscribe-mpub    Subscribe and read messages from all the publication of the specified unit type
  get-last-message  Retrieves the last message in the specified publications
  local-perf-test   Runs local performance test
  ping-pong-client  Runs ping-pong performance test [Not implemented]
  ping-pong-server  Runs ping-pong server [Not implemented]
  help              Print this message or the help of the given subcommand(s)

Options:
  -h, --help     Print help
  -V, --version  Print version
```

### Publish

This command creates a new publication and writes messages into it.

```sh
adb shell /system/bin/sdv_comms_client_rs publish --help
```

Command line options and arguments:

```none
Usage: sdv_comms_client_rs publish [OPTIONS] --instance-name <INSTANCE_NAME> --service-unit-name <SERVICE_UNIT_NAME>

Options:
  -i, --instance-name <INSTANCE_NAME>
          Instance Name
  -s, --service-unit-name <SERVICE_UNIT_NAME>
          Publisher's Service Unit Name
  -m, --message-size <MESSAGE_SIZE>
          Publication's message size in bytes [default: 16]
  -q, --queue-size <QUEUE_SIZE>
          Publication's queue size in messages [default: 32]
  -q, --quantity <QUANTITY>
          The number of messages to publish [default: 50]
  -i, --interval-msec <INTERVAL_MSEC>
          Interval between messages in milliseconds [default: 500]
  -h, --help
          Print help
```

### Subscribe to a publication

This command creates a subscription to the specified publication and reads the
specified number of messages from it.

```sh
adb shell /system/bin/sdv_comms_client_rs subscribe --help
```

Command line options and arguments:

```none
Usage: sdv_comms_client_rs subscribe [OPTIONS] --instance-name <INSTANCE_NAME> --service-unit-name <SERVICE_UNIT_NAME>

Options:
  -i, --instance-name <INSTANCE_NAME>          Instance Name
  -s, --service-unit-name <SERVICE_UNIT_NAME>  Publisher's Service Unit Name
  -q, --quantity <QUANTITY>                    The number of messages to read [default: 10]
  -h, --help                                   Print help
```

### Subscribe to a unit type (Multipub)

This command creates a multipub subscription to all the publications of the
specified unit type and reads the specified number of messages from it.

```sh
adb shell /system/bin/sdv_comms_client_rs subscribe-mpub --help
```

Command line options and arguments:

```none
Usage: sdv_comms_client_rs subscribe [OPTIONS] --instance-name <INSTANCE_NAME> --service-unit-name <SERVICE_UNIT_NAME>

Options:
  -i, --instance-name <INSTANCE_NAME>          Instance Name
  -s, --service-unit-type <SERVICE_UNIT_TYPE>  Unit Type to subscribe
  -q, --quantity <QUANTITY>                    The number of messages to read [default: 10]
  -d, --duration-sec <DURATION_SEC>            Duration in seconds (0 = infinite) [default: 0]
  -h, --help                                   Print help
```

### Get last message or InstantRead

This command retrieves the last message in the specified publication.

```sh
$ adb -s 0.0.0.0:6520 shell /system/bin/sdv_comms_client_rs get-last-message --help
```

Command line options and arguments:

```none
Usage: sdv_comms_client_rs get-last-message --instance-name <INSTANCE_NAME> --service-unit-name <SERVICE_UNIT_NAME>

Options:
  -i, --instance-name <INSTANCE_NAME>          Instance Name
  -s, --service-unit-name <SERVICE_UNIT_NAME>  Publisher's Service Unit Name
  -h, --help                                   Print help
```

### Local performance test

This command allows you to measure the performance of Data Tunnel on a single VM
without using notifications. In other words, the client application measures the
performance of message transmission between Publisher and Subscriber using the
CommStack SDK API. This mode requires only one VM.

The following command will attempt to write and read one million messages of 20
thousand bytes each:

```sh
$ adb shell /system/bin/sdv_comms_client_rs local-perf-test --message-size=20000 --quantity=1000000
```

The following result means that, on average, it took 3 usec to transmit (write)
and receive (read) one 20 thousand bytes message:

```json
{
    "Status":"Ok",
    "Result":{
        "total_duration_msec":3156,
        "total_messages":1000000,
        "total_bytes":20000000000,
        "avg_read_write_msg_nsec":3156,
        "avg_read_write_mbps":6043
    }
}
```

This command has an optional flag `--validate`, which compares the content of
the sent and received messages, but this creates additional overhead and affects
the measurement results.

### Ping-Pong notifications latency test

This command will measure the round-trip time for sending a message between two
services, which can be located either on the same VM or on different ones. To do
this, you need to run two instances of sdv_comms_client_rs in ping-pong-client
and ping-pong-server modes on one or different VMs:

```sh
adb -s 0.0.0.0:6520 shell /system/bin/sdv_comms_client_rs ping-pong-server \
    --instance-name pingpongserver \
    --service-unit-name pingpong

adb -s 0.0.0.0:6520 shell /system/bin/sdv_comms_client_rs ping-pong-client \
    --instance-name pingpongclient \
    --service-unit-name pingpong \
    --quantity 100000 \
    --message-size=4096
```

The measurement results will be available on the client side:

```json
{
    "Status":"Ok",
    "Result":{
        "total_duration_msec":3140,
        "message_size":4096,
        "messages_processed":100000,
        "min_round_trip_time_usec":19,
        "max_round_trip_time_usec":483,
        "avg_round_trip_time_usec":30,
        "total_round_trip_time_usec":3076964,
        "total_transmitted_bytes":409600000
    }
}
```

The result above says that 100000 x 4KB messages were transferred to the server
and received back and round-trip transmission of a single message took about 30
microseconds in average.

### E2E Example

1.  Run 2x VM instances and root them (androidboot.sdv.authz.enable=false is
    required to make the client app work with SDV AuthZ):

    ```sh
    # VM 1
    cvd create --extra_kernel_cmdline="androidboot.sdv.authz.enable=false" \
        && adb -s 0.0.0.0:6520 wait-for-device \
        && adb -s 0.0.0.0:6520 root

    # VM 2
    cvd create --config=sdv_core_instance2 --extra_kernel_cmdline="androidboot.sdv.authz.enable=false" \
        && adb -s 0.0.0.0:6521 wait-for-device \
        && adb -s 0.0.0.0:6521 root
    ```

2.  Use discover command to ensure SD and DT agents are started in both VMs:

    ```sh
    # VM 1
    adb -s 0.0.0.0:6520 shell /system/bin/sdv_comms_client_rs discover --package-name com.android.sdv.dt --bundle-name IDataTunnelAgent
    # VM 2
    adb -s 0.0.0.0:6521 shell /system/bin/sdv_comms_client_rs discover --package-name com.android.sdv.dt --bundle-name IDataTunnelAgent
    ```

3.  Start two publishers in both VMs that publish 2 messages per second (one
    message every 500 milliseconds) and publishe 100 messages each in total:

    ```sh
    # publicationa in VM#1
    adb -s 0.0.0.0:6520 shell /system/bin/sdv_comms_client_rs publish \
        --instance-name publishera \
        --service-unit-name publicationa \
        --service-unit-type CommsClientAppUnitType \
        --quantity 100 \
        --interval-msec 500

    # publicationb in VM#2
    adb -s 0.0.0.0:6521 shell /system/bin/sdv_comms_client_rs publish \
        --instance-name publisherb \
        --service-unit-name publicationb \
        --service-unit-type CommsClientAppUnitType \
        --quantity 100 \
        --interval-msec 500
    ```

    NOTE: The publisher's lifetime is limited to 50 seconds, as it will stop
    working and delete the publication after publishing 100 messages. Therefore,
    it is advisable to run subsequent commands within this time interval. Of
    course, the publisher's lifetime time can be increased by changing the
    `--quantity` value to a larger one.

    Expected output after the `publishera` exits:

    ```json
    {
        "Status":"Ok",
        "Result":{
            "publisher_fqin":"instance1:google.sdv.comms.CommsClientApp/publishera",
            "duration_msec":50511,
            "messages_written":100
        }
    }
    ```

    Expected output after the `publisherb` exits:

    ```json
    {
        "Status":"Ok",
        "Result":{
            "publisher_fqin":"instance2:google.sdv.comms.CommsClientApp/publisherb",
            "duration_msec":50511,
            "messages_written":100
        }
    }
    ```

4.  Start a subscribers in the first and in the second VMs to read 10 messages:

    ```sh
    # VM 1
    adb -s 0.0.0.0:6520 shell /system/bin/sdv_comms_client_rs subscribe  \
        --instance-name subscriber \
        --service-unit-name publicationa \
        --quantity 10

    adb -s 0.0.0.0:6520 shell /system/bin/sdv_comms_client_rs subscribe  \
        --instance-name subscriber \
        --service-unit-name publicationb \
        --quantity 10

    # VM 2
    adb -s 0.0.0.0:6521 shell /system/bin/sdv_comms_client_rs subscribe  \
        --instance-name subscriber \
        --service-unit-name publicationa \
        --quantity 10

    adb -s 0.0.0.0:6521 shell /system/bin/sdv_comms_client_rs subscribe  \
        --instance-name subscriber \
        --service-unit-name publicationb \
        --quantity 10
    ```

    Expected output for each subscriber:

    ```json
    {
        "Status":"Ok",
        "Result":{
            "duration_msec":4793,
            "messages_read":10,
            "messages_missed":0,
            "messages_corrupted":0,
            "first_message":22
        }
    }
    ```

5.  Run the client app from both VMs to fetch the last availabe message:

    ```sh
    # VM 1
    adb -s 0.0.0.0:6520 shell /system/bin/sdv_comms_client_rs get-last-message  --instance-name instantreader --service-unit-name publication
    # VM 2
    adb -s 0.0.0.0:6521 shell /system/bin/sdv_comms_client_rs get-last-message  --instance-name instantreader --service-unit-name publication
    ```

    Expected output:

    ```json
    {
        "Status":"Ok",
        "Result":{
            "duration_msec":2,
            "message_size":16,
            "message":[
                222,192,237,254,12,0,0,0,13,0,0,0,14,0,0,0
            ]
        }
    }
    ```

6.  Create a multipub subscriber that subscribes to both publications and read
    no more than 100 messages with 5 seconds timeout:

    ```sh
    adb -s 0.0.0.0:6520 shell /system/bin/sdv_comms_client_rs subscribe-mpub \
        --instance-name subscriber \
        --service-unit-type CommsClientAppUnitType \
        --quantity 100 \
        --duration-sec 5
    ```

    Expected output:

    ```json
    {
        "Status":"Ok",
        "Result":{
            "duration_msec":5001,
            "messages_read":10,
            "messages_missed":0,
            "messages_corrupted":0,
            "first_message":92
        }
    }
    ```
