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

An example JSON file to use as input for the `vvmconfig_generator` tool.

It produces a `vvmconfig.example` target.

`vvmconfig.example` is used by the sample SDV VMs `aosp_cf_x86_64_sdv_core` and
`sdv_ivi_cf`.

## 'policies' field

The 'policies' field contains an array of two DICE policies

-   A DICE policy against the Android SDV DICE chain at `PolicyIndex` `0`.

-   A DICE policy aganst the Secure World DICE chain at `PolicyIndex` `1`.

These policies are used for all VM instances within this example SDV mesh.

### Android SDV DICE policy

It contains 5 constraint lists which correspond to the ExplicitKeyDiceCertChain
version, the UDS, and the 3 CDI layers in the reference Android SDV DICE chain.

#### 1st constraint list: ExplicitKeyDiceCertChain version

-   Matches against the ExplicitKeyDiceCertChain version. Curently, the only
    version is 1.

-   Not verified in this DICE policy.

#### 2nd constraint list: UDS Public key

-   Expects to match UDS public key

-   Not being verified in DICE policy check, because the UDS public key is
    unique to a particular vehicle, while the policies in the vvmconfig are
    common to all vehicles of the same model or platform.

#### 3rd constraint list: CDI0 layer

-   Expects to match CDI0 layer

-   Checks exact match of code hash, which is alternative to security version
    check

-   Checks exact match of component name

#### 4th constraint list: CDI1 layer

-   Expects to match CDI1 layer

-   Checks that security version is >= 2

-   Checks exact match of component name. For example, this could be based on
    the assumption that the software for the CDI1 layer with security version 1
    has a known vulnerability and not trusted any more.

#### 5th constraint list: Android HLOS CDI layer

-   Expects to match Android SDV (leaf) CDI layer

-   Checks that component version (system OS version) is >= 15

-   Checks exact match of component name

-   Checks that security version (system security patch level) is >= 20241105

-   Checks that system_ext security patch level is >= 20241105

-   Checks that product security patch level is >= 20241105

-   Checks that vendor security patch level is >= 20241105

-   Checks that boot security patch level is >= 20241105

### Secure world DICE policy

It contains 4 constraint lists which correspond to the ExplicitKeyDiceCertChain
version, the UDS, and two CDI layers in the reference Secure World DICE
chain.

#### 1st constraint list: ExplicitKeyDiceCertChain version

-   Matches against the ExplicitKeyDiceCertChain version. Curently, the only
    version is 1.

-   Not verified in this DICE policy.

#### 2nd constraint list: UDS Public key

-   Expects to match UDS public key

-   Not being verified in DICE policy check, because the UDS public key is
    unique to a particular vehicle, while the policies in the vvmconfig are
    common to all vehicles of the same model or platform.

#### 3rd constraint list: CDI0 layer

-   Expects to match Stage 1 CDI layer

-   Checks exact match of issuer

-   Checks exact match of subject

#### 4th constraint list: CDI1 layer

-   Expects to match Keymint (Stage 2) CDI layer

-   Checks exact match of issuer

-   Checks exact match of subject
