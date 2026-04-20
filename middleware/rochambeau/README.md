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

# Service Discovery

This directory contains a SDV Service Discovery sample called "Rochambeau".
Rochambeau (ro-sham-bo), aka Rock paper scissors, is a hand game played between
two people, in which each player simultaneously forms one of three shapes with
an outstretched hand. The name "Rochambeau" is a reference to Count Rochambeau,
a French general who fought against the British during the American
Revolutionary War.

The sample consists of two binaries: `rochambeau_player_rs` and
`rochambeau_judge_rs`. `rochambeau_player_rs` is an RPC server that generates
random player actions; it registers itself to SDV Service Discovery.
`rochambeau_judge_rs` is an RPC client that receives and prints player actions;
it discovers the player using SDV Service Discovery. Both the client and server
are implemented in Rust and they communicate with SDV RPC.

## Usage

First, run the `rochambeau_player_rs` binary in a shell.

```bash
adb shell rochambeau_player_rs
```

Second, run the `rochambeau_judge_rs` binary in a separate shell.

```bash
adb shell rochambeau_judge_rs
```

`rochambeau_judge_rs` should print the player's action on the screen every time
it gets executed.

## Testing

1.  Build

    ```bash
    cd path/to/android-repo
    source build/envsetup.sh
    lunch aosp_cf_x86_64_sdv_core-userdebug
    m
    ```

2.  Launch SDV device

    ```bash
    cvd start
    # Expect tons of logs finishing by "Virtual device booted successfully"
    ```

3.  Switch to root

    ```bash
    adb root
    # Expected "restarting adbd as root"
    ```

4.  Start a new terminal and run player (server)

    ```bash
    adb shell
    # Expect the root terminal "#"
    rochambeau_player_rs
    # Expect "Rochambeau Rust server starting..." in stdout.
    ```

5.  Start a new terminal and run the judge (client)

    ```bash
    adb shell
    # Expect the root terminal "#"
    rochambeau_judge_rs
    # Expect 'SCISSOR' , 'ROCK' or 'PAPER'
    ```
