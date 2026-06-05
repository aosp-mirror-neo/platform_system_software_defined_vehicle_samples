/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

#pragma once

namespace android::sdv::grpc_tls_credentials {
namespace test {

/**
 * Root CA certificate for vm0 (CN = epmj0) generated as follows:
 * ```
 * % openssl ecparam -name prime256v1 -genkey -noout -out root.key
 * % openssl req -new -x509 -sha256 -key root.key -subj "/CN=epmj0" -days 36500 -out root.crt
 * -----
 * % cat root.crt
 * -----BEGIN CERTIFICATE-----
 * MIIBdjCCAR2gAwIBAgIUWxke0LkD0sHTWKW0GgXt5gj57+IwCgYIKoZIzj0EAwIw
 * EDEOMAwGA1UEAwwFZXBtajAwIBcNMjYwNjA4MTAzNjE2WhgPMjEyNjA1MTUxMDM2
 * MTZaMBAxDjAMBgNVBAMMBWVwbWowMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE
 * YckO5esCAIzt2C4zJofcNDsI51wiecPJfE/NKpipgs13dDVQCwmMiZ/SIdejpsJn
 * P5g2mbGHhEOR4id7B/QlWKNTMFEwHQYDVR0OBBYEFHU+5xtAZ0tTH9ZXC7GnVKjW
 * xGujMB8GA1UdIwQYMBaAFHU+5xtAZ0tTH9ZXC7GnVKjWxGujMA8GA1UdEwEB/wQF
 * MAMBAf8wCgYIKoZIzj0EAwIDRwAwRAIgH58N183pHlNg5QHSU7ByQNTslP7E46I7
 * w+H+04pCRGwCICIno+C6obke7t1Cxkhwcj3F67mkg/4uHEXF/fNWXxjq
 * -----END CERTIFICATE-----
 * -----
 * % openssl x509 -in root.crt -text -noout
 * Certificate:
 *     Data:
 *         Version: 3 (0x2)
 *         Serial Number:
 *             5b:19:1e:d0:b9:03:d2:c1:d3:58:a5:b4:1a:05:ed:e6:08:f9:ef:e2
 *         Signature Algorithm: ecdsa-with-SHA256
 *         Issuer: CN=epmj0
 *         Validity
 *             Not Before: Jun  8 10:36:16 2026 GMT
 *             Not After : May 15 10:36:16 2126 GMT
 *         Subject: CN=epmj0
 *         Subject Public Key Info:
 *             Public Key Algorithm: id-ecPublicKey
 *                 Public-Key: (256 bit)
 *                 pub:
 *                     04:61:c9:0e:e5:eb:02:00:8c:ed:d8:2e:33:26:87:
 *                     dc:34:3b:08:e7:5c:22:79:c3:c9:7c:4f:cd:2a:98:
 *                     a9:82:cd:77:74:35:50:0b:09:8c:89:9f:d2:21:d7:
 *                     a3:a6:c2:67:3f:98:36:99:b1:87:84:43:91:e2:27:
 *                     7b:07:f4:25:58
 *                 ASN1 OID: prime256v1
 *                 NIST CURVE: P-256
 *         X509v3 extensions:
 *             X509v3 Subject Key Identifier:
 *                 75:3E:E7:1B:40:67:4B:53:1F:D6:57:0B:B1:A7:54:A8:D6:C4:6B:A3
 *             X509v3 Authority Key Identifier:
 *                 75:3E:E7:1B:40:67:4B:53:1F:D6:57:0B:B1:A7:54:A8:D6:C4:6B:A3
 *             X509v3 Basic Constraints: critical
 *                 CA:TRUE
 *     Signature Algorithm: ecdsa-with-SHA256
 *     Signature Value:
 *         30:44:02:20:1f:9f:0d:d7:cd:e9:1e:53:60:e5:01:d2:53:b0:
 *         72:40:d4:ec:94:fe:c4:e3:a2:3b:c3:e1:fe:d3:8a:42:44:6c:
 *         02:20:22:27:a3:e0:ba:a1:b9:1e:ee:dd:42:c6:48:70:72:3d:
 *         c5:eb:b9:a4:83:fe:2e:1c:45:c5:fd:f3:56:5f:18:ea
 * ```
 */
constexpr char kRootCert0[] = R"(-----BEGIN CERTIFICATE-----
MIIBdjCCAR2gAwIBAgIUWxke0LkD0sHTWKW0GgXt5gj57+IwCgYIKoZIzj0EAwIw
EDEOMAwGA1UEAwwFZXBtajAwIBcNMjYwNjA4MTAzNjE2WhgPMjEyNjA1MTUxMDM2
MTZaMBAxDjAMBgNVBAMMBWVwbWowMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE
YckO5esCAIzt2C4zJofcNDsI51wiecPJfE/NKpipgs13dDVQCwmMiZ/SIdejpsJn
P5g2mbGHhEOR4id7B/QlWKNTMFEwHQYDVR0OBBYEFHU+5xtAZ0tTH9ZXC7GnVKjW
xGujMB8GA1UdIwQYMBaAFHU+5xtAZ0tTH9ZXC7GnVKjWxGujMA8GA1UdEwEB/wQF
MAMBAf8wCgYIKoZIzj0EAwIDRwAwRAIgH58N183pHlNg5QHSU7ByQNTslP7E46I7
w+H+04pCRGwCICIno+C6obke7t1Cxkhwcj3F67mkg/4uHEXF/fNWXxjq
-----END CERTIFICATE-----)";

/**
 * Root CA certificate for vm1 (CN = epmj2) generated as follows:
 * ```
 * % openssl ecparam -name prime256v1 -genkey -noout -out root-1.key
 * % openssl req -new -x509 -sha256 -key root-1.key -subj "/CN=epmj2" -days 36500 -out root-1.crt
 * -----
 * % cat root-1.crt
 * -----BEGIN CERTIFICATE-----
 * MIIBdzCCAR2gAwIBAgIUIW607jWCmrIM27x7N3+OzEnKIPcwCgYIKoZIzj0EAwIw
 * EDEOMAwGA1UEAwwFZXBtajIwIBcNMjYwNjA4MTAzNjE2WhgPMjEyNjA1MTUxMDM2
 * MTZaMBAxDjAMBgNVBAMMBWVwbWoyMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE
 * unUPyOojIlS7IgPgUjsIAAzX/fuRhqLPhLMbNnfmwNNnyjgaUWgEpPwCAnaIHuQ9
 * W4PhZm+rRjoqJPuvLLI8lKNTMFEwHQYDVR0OBBYEFODhS8dPfxHnV1ZHE7Z6f0xJ
 * Weu/MB8GA1UdIwQYMBaAFODhS8dPfxHnV1ZHE7Z6f0xJWeu/MA8GA1UdEwEB/wQF
 * MAMBAf8wCgYIKoZIzj0EAwIDSAAwRQIgMnrT4I2Pj44ygawHPia7qDLfFxv+G7vw
 * Up76TO+XW1wCIQDmCnfTOqFmM44CGAk55n5uJZh8V9XwMqbD8wNAqLr/Sg==
 * -----END CERTIFICATE-----
 * -----
 * % openssl x509 -in root-1.crt -text -noout
 * Certificate:
 *     Data:
 *         Version: 3 (0x2)
 *         Serial Number:
 *             21:6e:b4:ee:35:82:9a:b2:0c:db:bc:7b:37:7f:8e:cc:49:ca:20:f7
 *         Signature Algorithm: ecdsa-with-SHA256
 *         Issuer: CN=epmj2
 *         Validity
 *             Not Before: Jun  8 10:36:16 2026 GMT
 *             Not After : May 15 10:36:16 2126 GMT
 *         Subject: CN=epmj2
 *         Subject Public Key Info:
 *             Public Key Algorithm: id-ecPublicKey
 *                 Public-Key: (256 bit)
 *                 pub:
 *                     04:ba:75:0f:c8:ea:23:22:54:bb:22:03:e0:52:3b:
 *                     08:00:0c:d7:fd:fb:91:86:a2:cf:84:b3:1b:36:77:
 *                     e6:c0:d3:67:ca:38:1a:51:68:04:a4:fc:02:02:76:
 *                     88:1e:e4:3d:5b:83:e1:66:6f:ab:46:3a:2a:24:fb:
 *                     af:2c:b2:3c:94
 *                 ASN1 OID: prime256v1
 *                 NIST CURVE: P-256
 *         X509v3 extensions:
 *             X509v3 Subject Key Identifier:
 *                 E0:E1:4B:C7:4F:7F:11:E7:57:56:47:13:B6:7A:7F:4C:49:59:EB:BF
 *             X509v3 Authority Key Identifier:
 *                 E0:E1:4B:C7:4F:7F:11:E7:57:56:47:13:B6:7A:7F:4C:49:59:EB:BF
 *             X509v3 Basic Constraints: critical
 *                 CA:TRUE
 *     Signature Algorithm: ecdsa-with-SHA256
 *     Signature Value:
 *         30:45:02:20:32:7a:d3:e0:8d:8f:8f:8e:32:81:ac:07:3e:26:
 *         bb:a8:32:df:17:1b:fe:1b:bb:f0:52:9e:fa:4c:ef:97:5b:5c:
 *         02:21:00:e6:0a:77:d3:3a:a1:66:33:8e:02:18:09:39:e6:7e:
 *         6e:25:98:7c:57:d5:f0:32:a6:c3:f3:03:40:a8:ba:ff:4a
 * ```
 */
constexpr char kRootCert1[] = R"(-----BEGIN CERTIFICATE-----
MIIBdzCCAR2gAwIBAgIUIW607jWCmrIM27x7N3+OzEnKIPcwCgYIKoZIzj0EAwIw
EDEOMAwGA1UEAwwFZXBtajIwIBcNMjYwNjA4MTAzNjE2WhgPMjEyNjA1MTUxMDM2
MTZaMBAxDjAMBgNVBAMMBWVwbWoyMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE
unUPyOojIlS7IgPgUjsIAAzX/fuRhqLPhLMbNnfmwNNnyjgaUWgEpPwCAnaIHuQ9
W4PhZm+rRjoqJPuvLLI8lKNTMFEwHQYDVR0OBBYEFODhS8dPfxHnV1ZHE7Z6f0xJ
Weu/MB8GA1UdIwQYMBaAFODhS8dPfxHnV1ZHE7Z6f0xJWeu/MA8GA1UdEwEB/wQF
MAMBAf8wCgYIKoZIzj0EAwIDSAAwRQIgMnrT4I2Pj44ygawHPia7qDLfFxv+G7vw
Up76TO+XW1wCIQDmCnfTOqFmM44CGAk55n5uJZh8V9XwMqbD8wNAqLr/Sg==
-----END CERTIFICATE-----)";

/**
 * Client certificate for vm0 (CN = client0) signed by vm0 Root CA generated as follows:
 * ```
 * % openssl ecparam -name prime256v1 -genkey -noout -out client.key
 * % openssl req -new -key client.key -subj "/CN=client0" -out client.csr
 * % openssl x509 -req -in client.csr -CA root.crt -CAkey root.key \
 *   -CAcreateserial -out client.crt -days 36500 -sha256
 * -----
 * % cat client.crt
 * -----BEGIN CERTIFICATE-----
 * MIIBaTCCAQ6gAwIBAgIUR87RjCbVGKjpwBJRa9qwBfzCFkkwCgYIKoZIzj0EAwIw
 * EDEOMAwGA1UEAwwFZXBtajAwIBcNMjYwNjA4MTAzNjE2WhgPMjEyNjA1MTUxMDM2
 * MTZaMBIxEDAOBgNVBAMMB2NsaWVudDAwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNC
 * AAQw3kKstdIw+0/phFd5Oct/5rsE60Od9Kj/1Ds4u6WsyTTOjv/0vNtyqoeZJkJR
 * BymO81JRRFl7iQKXIhG317cWo0IwQDAdBgNVHQ4EFgQUn57XfNAIwEBU6yoL9jwC
 * g4GD/l8wHwYDVR0jBBgwFoAUdT7nG0BnS1Mf1lcLsadUqNbEa6MwCgYIKoZIzj0E
 * AwIDSQAwRgIhAI5e4813RJ7b/b+y9vgh9d0v/fLHG/EJoEb6o1xyXNKDAiEAsmqM
 * y/84dR2PBSQOYHzSx5euhCrN48VwepYlrytXM+4=
 * -----END CERTIFICATE-----
 * -----
 * % openssl x509 -in client.crt -text -noout
 * Certificate:
 *     Data:
 *         Version: 3 (0x2)
 *         Serial Number:
 *             47:ce:d1:8c:26:d5:18:a8:e9:c0:12:51:6b:da:b0:05:fc:c2:16:49
 *         Signature Algorithm: ecdsa-with-SHA256
 *         Issuer: CN=epmj0
 *         Validity
 *             Not Before: Jun  8 10:36:16 2026 GMT
 *             Not After : May 15 10:36:16 2126 GMT
 *         Subject: CN=client0
 *         Subject Public Key Info:
 *             Public Key Algorithm: id-ecPublicKey
 *                 Public-Key: (256 bit)
 *                 pub:
 *                     04:30:de:42:ac:b5:d2:30:fb:4f:e9:84:57:79:39:
 *                     cb:7f:e6:bb:04:eb:43:9d:f4:a8:ff:d4:3b:38:bb:
 *                     a5:ac:c9:34:ce:8e:ff:f4:bc:db:72:aa:87:99:26:
 *                     42:51:07:29:8e:f3:52:51:44:59:7b:89:02:97:22:
 *                     11:b7:d7:b7:16
 *                 ASN1 OID: prime256v1
 *                 NIST CURVE: P-256
 *         X509v3 extensions:
 *             X509v3 Subject Key Identifier:
 *                 9F:9E:D7:7C:D0:08:C0:40:54:EB:2A:0B:F6:3C:02:83:81:83:FE:5F
 *             X509v3 Authority Key Identifier:
 *                 75:3E:E7:1B:40:67:4B:53:1F:D6:57:0B:B1:A7:54:A8:D6:C4:6B:A3
 *     Signature Algorithm: ecdsa-with-SHA256
 *     Signature Value:
 *         30:46:02:21:00:8e:5e:e3:cd:77:44:9e:db:fd:bf:b2:f6:f8:
 *         21:f5:dd:2f:fd:f2:c7:1b:f1:09:a0:46:fa:a3:5c:72:5c:d2:
 *         83:02:21:00:b2:6a:8c:cb:ff:38:75:1d:8f:05:24:0e:60:7c:
 *         d2:c7:97:ae:84:2a:cd:e3:c5:70:7a:96:25:af:2b:57:33:ee
 * ```
 */
constexpr char kLeafCert0[] = R"(-----BEGIN CERTIFICATE-----
MIIBaTCCAQ6gAwIBAgIUR87RjCbVGKjpwBJRa9qwBfzCFkkwCgYIKoZIzj0EAwIw
EDEOMAwGA1UEAwwFZXBtajAwIBcNMjYwNjA4MTAzNjE2WhgPMjEyNjA1MTUxMDM2
MTZaMBIxEDAOBgNVBAMMB2NsaWVudDAwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNC
AAQw3kKstdIw+0/phFd5Oct/5rsE60Od9Kj/1Ds4u6WsyTTOjv/0vNtyqoeZJkJR
BymO81JRRFl7iQKXIhG317cWo0IwQDAdBgNVHQ4EFgQUn57XfNAIwEBU6yoL9jwC
g4GD/l8wHwYDVR0jBBgwFoAUdT7nG0BnS1Mf1lcLsadUqNbEa6MwCgYIKoZIzj0E
AwIDSQAwRgIhAI5e4813RJ7b/b+y9vgh9d0v/fLHG/EJoEb6o1xyXNKDAiEAsmqM
y/84dR2PBSQOYHzSx5euhCrN48VwepYlrytXM+4=
-----END CERTIFICATE-----)";
/**
 * Client certificate for vm1 (CN = client1) signed by vm1 Root CA generated as follows:
 * ```
 * % openssl ecparam -name prime256v1 -genkey -noout -out client-1.key
 * % openssl req -new -key client-1.key -subj "/CN=client1" -out client-1.csr
 * % openssl x509 -req -in client-1.csr -CA root-1.crt -CAkey root-1.key \
 *   -CAcreateserial -out client-1.crt -days 36500 -sha256
 * -----
 * % cat client-1.crt
 * -----BEGIN CERTIFICATE-----
 * MIIBaDCCAQ6gAwIBAgIUTja9zfoIDDT5GxOuCRGzo8haAb0wCgYIKoZIzj0EAwIw
 * EDEOMAwGA1UEAwwFZXBtajIwIBcNMjYwNjA4MTAzNjE2WhgPMjEyNjA1MTUxMDM2
 * MTZaMBIxEDAOBgNVBAMMB2NsaWVudDEwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNC
 * AATgPCk92eGr4P/a1Buc/sgkwLcvOc6om4vaT/lgoTMkvF7YpQIAlVDgBQo87iwk
 * NTzee2yK+6SRDvpvQU6R5tUqo0IwQDAdBgNVHQ4EFgQU+MTmfZ4G5kN/MV+q34E/
 * NMnqX8swHwYDVR0jBBgwFoAU4OFLx09/EedXVkcTtnp/TElZ678wCgYIKoZIzj0E
 * AwIDSAAwRQIgN6QDJTD766Uo9BKBe/jAcrz9OQ0tctyuaZTtXuvzpBACIQCfL9Ae
 * wfEOPbquOX54qoleyDmTlRFkO0BDDd3kXi4WDQ==
 * -----END CERTIFICATE-----
 * -----
 * % openssl x509 -in client-1.crt -text -noout
 * Certificate:
 *     Data:
 *         Version: 3 (0x2)
 *         Serial Number:
 *             4e:36:bd:cd:fa:08:0c:34:f9:1b:13:ae:09:11:b3:a3:c8:5a:01:bd
 *         Signature Algorithm: ecdsa-with-SHA256
 *         Issuer: CN=epmj2
 *         Validity
 *             Not Before: Bad time value
 *             Not After : May 15 10:36:16 2126 GMT
 *         Subject: CN=client1
 *         Subject Public Key Info:
 *             Public Key Algorithm: id-ecPublicKey
 *                 Public-Key: (256 bit)
 *                 pub:
 *                     04:e0:3c:29:3d:d9:e1:ab:e0:ff:da:d4:1b:9c:fe:
 *                     c8:24:c0:b7:2f:39:ce:a8:9b:8b:da:4f:f9:60:a1:
 *                     33:24:bc:5e:d8:a5:02:00:95:50:e0:05:0a:3c:ee:
 *                     2c:24:35:3c:de:7b:6c:8a:fb:a4:91:0e:fa:6f:41:
 *                     4e:91:e6:d5:2a
 *                 ASN1 OID: prime256v1
 *                 NIST CURVE: P-256
 *         X509v3 extensions:
 *             X509v3 Subject Key Identifier:
 *                 F8:C4:E6:7D:9E:06:E6:43:7F:31:5F:AA:DF:81:3F:34:C9:EA:5F:CB
 *             X509v3 Authority Key Identifier:
 *                 E0:E1:4B:C7:4F:7F:11:E7:57:56:47:13:B6:7A:7F:4C:49:59:EB:BF
 *     Signature Algorithm: ecdsa-with-SHA256
 *     Signature Value:
 *         30:45:02:20:37:a4:03:25:30:fb:eb:a5:28:f4:12:81:7b:f8:
 *         c0:72:bc:fd:39:0d:2d:72:dc:ae:69:94:ed:5e:eb:f3:a4:10:
 *         02:21:00:9f:2f:d0:1e:c1:f1:0e:3d:ba:ae:39:7e:78:aa:89:
 *         5e:c8:39:93:95:11:64:3b:40:43:0d:dd:e4:5e:2e:16:0d
 * ```
 */
constexpr char kLeafCert1[] = R"(-----BEGIN CERTIFICATE-----
MIIBaDCCAQ6gAwIBAgIUTja9zfoIDDT5GxOuCRGzo8haAb0wCgYIKoZIzj0EAwIw
EDEOMAwGA1UEAwwFZXBtajIwIBcNMjYwNjA4MTAzNjE2WhgPMjEyNjA1MTUxMDM2
MTZaMBIxEDAOBgNVBAMMB2NsaWVudDEwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNC
AATgPCk92eGr4P/a1Buc/sgkwLcvOc6om4vaT/lgoTMkvF7YpQIAlVDgBQo87iwk
NTzee2yK+6SRDvpvQU6R5tUqo0IwQDAdBgNVHQ4EFgQU+MTmfZ4G5kN/MV+q34E/
NMnqX8swHwYDVR0jBBgwFoAU4OFLx09/EedXVkcTtnp/TElZ678wCgYIKoZIzj0E
AwIDSAAwRQIgN6QDJTD766Uo9BKBe/jAcrz9OQ0tctyuaZTtXuvzpBACIQCfL9Ae
wfEOPbquOX54qoleyDmTlRFkO0BDDd3kXi4WDQ==
-----END CERTIFICATE-----)";
}  // namespace test
}  // namespace android::sdv::grpc_tls_credentials