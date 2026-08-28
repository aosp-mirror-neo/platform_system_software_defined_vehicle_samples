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

# CARLA sim SOME/IP client

A sample meant to showcase communication between SDV and CARLA simulator, via SOME/IP.

To run sample, a SOME/IP node, bridging CARLA signals to SOME/IP, is expected to run
on the host. See `../catalog/carla_client/carla_to_sdv_someip_map.vsidl` for the
coordinates expected from this node.

When running on CF, networking setup is similar to the one expected by the
other some/ip samples: CARLA SOME/IP node should be addressable at default ip assigned
by cvd to the host. That is, `192.168.0.1`.
