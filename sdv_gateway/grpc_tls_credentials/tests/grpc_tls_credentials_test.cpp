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

#include "grpc_tls_credentials_manager.h"
#include "grpc_tls_credentials_test_certs.h"
#include "libsdvgatewayclient.h"

#include <android-base/file.h>
#include <android-base/logging.h>
#include <gmock/gmock.h>
#include <grpcpp/grpcpp.h>
#include <gtest/gtest.h>

#include <grpc_tls_credentials_manager.h>

#include <algorithm>
#include <fstream>
#include <memory>
#include <vector>

using namespace testing;

namespace android::sdv::grpc_tls_credentials {
namespace test {

constexpr char kRootCert[] = R"(-----BEGIN CERTIFICATE-----
MIIC5DCCAcygAwIBAgIUPh8NFbAu+0WIVf2Ry2KGNXEopDgwDQYJKoZIhvcNAQEL
BQAwETEPMA0GA1UEAwwGUm9vdENBMCAXDTI2MDUwNjExMzczMloYDzIxMjYwNDEy
MTEzNzMyWjARMQ8wDQYDVQQDDAZSb290Q0EwggEiMA0GCSqGSIb3DQEBAQUAA4IB
DwAwggEKAoIBAQCakUn36oriI2ldl3oTLecWz4I64Kn40zBTCu/0O2ikG92dzDMo
XWFG+EzFXysbAbN7e1NaODm6k87hJusjIfMmugr9PlzLRfLKFLfBHOmOxqV9VbvR
Su9snOVrnBOoi9PPkY8IqDxP6rY0qDfp0yBndIrYBxeYxNPIidjoQJXcgO1zQ1ah
nnFSz+QhbtqHJbP/BzDAxS9su/xYBsKi7iEoT/UIjTJpieu2GHA/0QGad8zsgtyI
LxnYw4Xmj3TGsQ7QLGNS6S1zIANGiO8JIqTYWvnwdJ+0DPMqcfBYAA8pDM04zRMJ
36WV+XnXbPioHk8H0hcohnLCi+7VALbioY3lAgMBAAGjMjAwMA8GA1UdEwEB/wQF
MAMBAf8wHQYDVR0OBBYEFLA/aeEK0JzAJw8H5Bohv0mysLR3MA0GCSqGSIb3DQEB
CwUAA4IBAQCPHYWK4hpFUB2RPGHYp7hRa/z7LKvrRWOdcGywe4z4vKCyYAHOQq1+
NvqwQbU8uuVFRUINFL08/0NNSpgXePTa7SH0HWYFS0VhwT0Yn8T7xhb3eblpo+vA
p8YHPpoTfJsndlboJbgafSqEu3ovm5bU699nP1TFlQs/MOw5qSo9LU30LLbZzl0E
zkY15DXxjb1TuZOJqG7fKqz9APPvIMcf6FarnFSqsL9iW7m9kvnrM2I93ELDft/R
munknDQ6x9Gyo6O7nV4qz3a6qCQRlBV8zctoWIU7tnDPU/1LOo+DhWb7G8mrClF9
yMcPCy6wV5l/t1ozonCL/IQFxXN1hIrD
-----END CERTIFICATE-----)";

constexpr char kInterCert[] = R"(-----BEGIN CERTIFICATE-----
MIIDDTCCAfWgAwIBAgIUDsy0yJEGH0SbX1TK0z2rVnN8Lt4wDQYJKoZIhvcNAQEL
BQAwETEPMA0GA1UEAwwGUm9vdENBMCAXDTI2MDUwNjExMzczMloYDzIxMjYwNDEy
MTEzNzMyWjAZMRcwFQYDVQQDDA5JbnRlcm1lZGlhdGVDQTCCASIwDQYJKoZIhvcN
AQEBBQADggEPADCCAQoCggEBAMB6yKG3aBHe18Mxdc0vZGIEbLPLse0PShbOaxsj
GJFJzGytSUvOjSk0HoIlpvBAFpunJWPRiPOzpcgfSW5UwmmrF5c6pZA4vDZmBTZU
lRbK2hrc2WHkVmVf1XGQ3kIQILZXWyEazzscaHeCAU+4RrALcqL+W9/BvhFZX6pr
tb3H/f1SpE7Md5cyNq4VrddWRxRsECctwnFPu8YP/7jOAyh+TIJFnAcB0GgIBtdg
7ZzD2vwJ6TBkv+Xn2Q3Jzi3kbcs1m9wKYGu+12G1SPs72qdTeV645LTmX6qNwWZf
gnWlAf7oNdZLpC9jorDcZ1kLZXI1y2a+QrJ9/Pf1++rwLC0CAwEAAaNTMFEwDwYD
VR0TAQH/BAUwAwEB/zAdBgNVHQ4EFgQU5e6Ll1v7S8FqJI9Yt2iTP2v5W3YwHwYD
VR0jBBgwFoAUsD9p4QrQnMAnDwfkGiG/SbKwtHcwDQYJKoZIhvcNAQELBQADggEB
AAvy0BhDlw3gIlgyljTHSmhEfZ+2KVAum9KqDCThwoLIlzLmmlmGeXqRUShXkzjN
Y+/jNF45jeTjBmi68pooHGDeP7llz7pEob0MhNpVBLahufAx2XY7mxoAuDXH0kOp
IXSSDpb81+sgW0GlKRt4d2xSmsW848DiEWaxuje+ZTwyzhnh4+PLf6gHGzCsH7PO
qNIa/laDUJL2hdvppN9DMspideGjOqJPKeY/Q19BqhkQlEVqtrwjiHmAEwlHOQdd
kghWRraUcijHTKgci5Qub5wc+vd49z5IwbfqoKaZbiEyd9gH77wNdiHFU3bU1DqP
5m7/fE40V+Cslke8AJ1asFI=
-----END CERTIFICATE-----)";

constexpr char kLeafInterCert[] = R"(-----BEGIN CERTIFICATE-----
MIIC/zCCAeegAwIBAgIUdNmsf/YtNGVlrDzoGmtVQ5NqsBgwDQYJKoZIhvcNAQEL
BQAwGTEXMBUGA1UEAwwOSW50ZXJtZWRpYXRlQ0EwIBcNMjYwNTA2MTEzNzMyWhgP
MjEyNjA0MTIxMTM3MzJaMBQxEjAQBgNVBAMMCUxlYWZJbnRlcjCCASIwDQYJKoZI
hvcNAQEBBQADggEPADCCAQoCggEBALLHaFpTwaqDbcq0J2F6rngDoBj9l4j7q5e7
0YU027M5rnCne+GArXzkXrok4k8QM7pR0q5L+3WNhrhFDlVv+Dw07N9j0phGzWO1
0FBJ07XvCJ26HhWde6rgzNcUP7xTY49l0LoHp4zfkoBvNbooUbOlraWWy7fQVjJQ
vuOFggf9wsOs7OQKe21Oj9h5GmCvs1B9Jx0ySAHxyvQPDQhUDyJkh2MdgD7Mn4LU
n3UJvx4JrtjEj7w60371GGKPlIKtGyXv9wQ7mGSmd+63nWWzC84dYCGSOFKEO8Vw
VyyZEuDKEc0WAxvzwbbMcLKtI34vNL/2ieH+uGLOhIY1q4fLp/ECAwEAAaNCMEAw
HQYDVR0OBBYEFHVJQkhvs8gTp4n2Ryg06fDVy12BMB8GA1UdIwQYMBaAFOXui5db
+0vBaiSPWLdokz9r+Vt2MA0GCSqGSIb3DQEBCwUAA4IBAQCxDAFhpenQt0brufm/
uD1aFxRv0FBLfT7hQUIlljcy7HCjL4CwuEgAiPZH/4OQbhLgQD5zAqaOtE1v+jb1
jG5U2yGO+Y/ZixbAZZn2a8+IO2wRfYdb94MN0rweH9++Gmvn5gi2ayteLFjz4Ney
2d2dDJmWad9pZEORL8qe5bdAxKyUnuYUyggTW5e3S3AJrbCOxL1I3kmf8q7XMcOU
EvQZuVZJGEhlthwD9wbjK5rsWyrQcs9tDCGWLtLc/K0jvH9yEGZ7DRYif0wAU7u+
Wos8Kia+46pPtbxzTyVigptlwntZL484ZhOAW0b3B4qYWhU3v8PFN/vR+ge0wMLz
D3ng
-----END CERTIFICATE-----)";

constexpr char kLeafRootCert[] = R"(-----BEGIN CERTIFICATE-----
MIIC9jCCAd6gAwIBAgIUDsy0yJEGH0SbX1TK0z2rVnN8Lt8wDQYJKoZIhvcNAQEL
BQAwETEPMA0GA1UEAwwGUm9vdENBMCAXDTI2MDUwNjExMzczM1oYDzIxMjYwNDEy
MTEzNzMzWjATMREwDwYDVQQDDAhMZWFmUm9vdDCCASIwDQYJKoZIhvcNAQEBBQAD
ggEPADCCAQoCggEBAI1t6XryCKD3IPtQpkMyMp63xjwmqas+FzPcDGKvjPkVZ3YQ
V42HdiDA2aa2B1Yvuu9PAgVh3FxE6txzpKmA0xghcw+wN3DcGvqgT3ssFZSgvdH5
MKu31TlcwzRN2xJtCIdA5lJJ40I5ZJLFaOiNH4HRaPnwORkgFN+Wnp3bpJrtpfVS
p1ueLDpm+ylEBxAmmskq9EmMa9XI9/DW8M8wZtCKzY4xHO5ikyaq9HgHvGPD5pTs
EnNoc4lL0D0LQQ2iKNIfAY0o/gHVcurkBlW6SOKO5vfz13i4XiAMp5KhICsof0RA
r9nZGCLKrIBPoDpm3pw2F8XnTN4NDXyOSQt20ZcCAwEAAaNCMEAwHQYDVR0OBBYE
FKuZePu5gQy/YCH8b3Pda1ONi7hjMB8GA1UdIwQYMBaAFLA/aeEK0JzAJw8H5Boh
v0mysLR3MA0GCSqGSIb3DQEBCwUAA4IBAQCQVJgbY2rRpJKr01qy3zf3CMJ8z6F8
VzRuRw6C5KaXhhiCfLBACfD69wAKo9tN03eJB/hq5VGyT71ShNNMxtppdMa5aQkn
IFFdm3+rXEJ5Ih0IM5OHA5A6Klq9yFdggQpXvH1HXalRVYP2/ZL6piYM3ZhlpL9E
cJpZbhe41siN6l8dZ+ib3ubkBfCuIJu3T3a2nskr9r517vznyfSVJQbOdE7pPlON
ehVvNCL/mYpVn9A3w3mUqQlgscN4O0InPTRbCp/ZajSwCYMLyVF7P2TR+2kfdun+
NkwaQquKlfyyMkrFX2seG03OkSvTgrny2Sd2Ip8bEpYWUQyCDPCIaOaW
-----END CERTIFICATE-----)";

TEST(RootCertificateCache, verifySuccessForMatchingCert) {
    RootCertificateCache cache;

    cache.updateTrustStore(kRootCert0);

    EXPECT_TRUE(cache.verify(kLeafCert0, "vm0").ok())
            << "Certificate signed with the root cert should be accepted";
}

TEST(RootCertificateCache, verifyFailedForNotmatchingCert) {
    RootCertificateCache cache;

    cache.updateTrustStore(kRootCert0);

    EXPECT_EQ(cache.verify(kLeafCert1, "vm1").error_code(), grpc::StatusCode::UNAUTHENTICATED)
            << "Certificate signed with the root cert should be rejected";
}

TEST(RootCertificateCache, verifyFailedForNoCert) {
    RootCertificateCache cache;

    cache.updateTrustStore(kRootCert0);

    EXPECT_EQ(cache.verify(std::string_view(), "vm0").error_code(),
              grpc::StatusCode::UNAUTHENTICATED)
            << "Certificate signed with the root cert should be rejected";
}

TEST(RootCertificateCache, updateTrustStore) {
    RootCertificateCache cache;
    cache.updateTrustStore(kRootCert0);

    cache.updateTrustStore(kRootCert1);

    EXPECT_EQ(cache.verify(kLeafCert0, "vm0").error_code(), grpc::StatusCode::UNAUTHENTICATED)
            << "Certificate signed with the root cert should be rejected";
    EXPECT_TRUE(cache.verify(kLeafCert1, "vm1").ok())
            << "Certificate signed with the root cert should be accepted";
}

TEST(RootCertificateCache, verifyFailedForChainWithIntermediate) {
    RootCertificateCache cache;
    cache.updateTrustStore(kRootCert);

    std::string fullChain = std::string(kLeafInterCert) + "\n" + std::string(kInterCert) + "\n" +
            std::string(kRootCert) + "\n";

    grpc::Status status = cache.verify(fullChain, "some_vm");
    EXPECT_EQ(status.error_code(), grpc::StatusCode::UNAUTHENTICATED);
    EXPECT_THAT(status.error_message(),
                HasSubstr("Intermediate certificates are not allowed in the chain"));
}

TEST(RootCertificateCache, verifySuccessForChainOf2) {
    RootCertificateCache cache;
    cache.updateTrustStore(kRootCert0);

    std::string fullChain = std::string(kLeafCert0) + "\n" + std::string(kRootCert0) + "\n";

    grpc::Status status = cache.verify(fullChain, "vm0");
    EXPECT_TRUE(status.ok()) << "Chain of 2 certs with self-signed root should be accepted, got: "
                             << status.error_message();
}

class MockAuthContext : public grpc::AuthContext {
public:
    MOCK_METHOD(bool, IsPeerAuthenticated, (), (const, override));

    MOCK_METHOD(std::vector<grpc::string_ref>, GetPeerIdentity, (), (const, override));
    MOCK_METHOD(grpc::string, GetPeerIdentityPropertyName, (), (const, override));

    MOCK_METHOD(std::vector<grpc::string_ref>, FindPropertyValues, (const grpc::string& name),
                (const, override));

    MOCK_METHOD(grpc::AuthPropertyIterator, begin, (), (const, override));
    MOCK_METHOD(grpc::AuthPropertyIterator, end, (), (const, override));

    MOCK_METHOD(void, AddProperty, (const grpc::string& key, const grpc::string_ref& value),
                (override));
    MOCK_METHOD(bool, SetPeerIdentityPropertyName, (const grpc::string& name), (override));
};

class TestingClientAuthProcessor : public ClientAuthProcessor {
public:
    TestingClientAuthProcessor(ASDVGateway_Client* gatewayClient,
                               std::shared_ptr<RootCertificateCache> rootCertificateCache,
                               std::string_view serverUnitName) :
          ClientAuthProcessor(gatewayClient, rootCertificateCache, serverUnitName) {}

    MOCK_METHOD(ASDVGateway_StatusCode_t, verifyRpcClientAuthorization,
                (const char*, uint32_t, const char*, uint32_t, const char*, uint32_t,
                 ASDVGateway_Status_t*),
                (override));
};

namespace {
constexpr char kMockSan[] = "test.san";
constexpr char kMockUnitName[] = "test.self.unit/name";
constexpr char kMockFqin[] = "vm0:test.sdv.fqin";
constexpr char kFqinRequestHeader[] = "x-sdv-fqin";
}  // namespace

TEST(ClientAuthProcessor, processAcceptsForGoodRequest) {
    MockAuthContext mockContext;
    EXPECT_CALL(mockContext, FindPropertyValues(GRPC_X509_PEM_CERT_PROPERTY_NAME))
            .WillOnce(Return(std::vector<grpc::string_ref>{kLeafCert0}));
    EXPECT_CALL(mockContext, FindPropertyValues(GRPC_X509_SAN_PROPERTY_NAME))
            .WillOnce(Return(std::vector<grpc::string_ref>{kMockSan}));
    std::shared_ptr<RootCertificateCache> cache = std::make_shared<RootCertificateCache>();
    cache->updateTrustStore(kRootCert0);
    // client is not actually used in this unit test.
    TestingClientAuthProcessor authProcessor(nullptr, cache, kMockUnitName);
    EXPECT_CALL(authProcessor,
                verifyRpcClientAuthorization(StrEq(kMockSan), _, StrEq(kMockFqin), _,
                                             StrEq(kMockUnitName), _, _))
            .WillOnce(Return(ASDVGateway_StatusCode_OK));
    grpc::AuthMetadataProcessor::InputMetadata inputMetadata = {{kFqinRequestHeader, kMockFqin}};

    grpc::Status result =
            authProcessor.Process(inputMetadata, &mockContext, /*consumed_auth_metadata*/ nullptr,
                                  /*response_metadata*/ nullptr);
    EXPECT_TRUE(result.ok()) << "Expected to be ok, got " << result.error_message() << "/"
                             << result.error_details();
}

TEST(ClientAuthProcessor, processRejctedWithBadCertChain) {
    MockAuthContext mockContext;
    EXPECT_CALL(mockContext, FindPropertyValues(GRPC_X509_PEM_CERT_PROPERTY_NAME))
            .WillOnce(Return(std::vector<grpc::string_ref>{kLeafCert1}));
    std::shared_ptr<RootCertificateCache> cache = std::make_shared<RootCertificateCache>();
    cache->updateTrustStore(kRootCert0);
    // client is not actually used in this unit test.
    TestingClientAuthProcessor authProcessor(nullptr, cache, kMockUnitName);
    EXPECT_CALL(authProcessor, verifyRpcClientAuthorization(_, _, _, _, _, _, _)).Times(0);
    grpc::AuthMetadataProcessor::InputMetadata inputMetadata = {{kFqinRequestHeader, kMockFqin}};

    grpc::Status result =
            authProcessor.Process(inputMetadata, &mockContext, /*consumed_auth_metadata*/ nullptr,
                                  /*response_metadata*/ nullptr);

    EXPECT_EQ(result.error_code(), grpc::StatusCode::UNAUTHENTICATED)
            << "Expected to be UNAUTHENTICATED, got " << result.error_message() << "/"
            << result.error_details();
}

TEST(ClientAuthProcessor, processRejectedWithMismatchedFqin) {
    MockAuthContext mockContext;
    EXPECT_CALL(mockContext, FindPropertyValues(GRPC_X509_PEM_CERT_PROPERTY_NAME))
            .WillOnce(Return(std::vector<grpc::string_ref>{kLeafCert0}));
    std::shared_ptr<RootCertificateCache> cache = std::make_shared<RootCertificateCache>();
    cache->updateTrustStore(kRootCert0);
    // client is not actually used in this unit test.
    TestingClientAuthProcessor authProcessor(nullptr, cache, kMockUnitName);
    EXPECT_CALL(authProcessor, verifyRpcClientAuthorization(_, _, _, _, _, _, _)).Times(0);

    constexpr char kMismatchedFqin[] = "vm1:test.sdv.fqin";
    grpc::AuthMetadataProcessor::InputMetadata inputMetadata = {
            {kFqinRequestHeader, kMismatchedFqin}};

    grpc::Status result =
            authProcessor.Process(inputMetadata, &mockContext, /*consumed_auth_metadata*/ nullptr,
                                  /*response_metadata*/ nullptr);

    EXPECT_EQ(result.error_code(), grpc::StatusCode::UNAUTHENTICATED)
            << "Expected to be UNAUTHENTICATED, got " << result.error_message() << "/"
            << result.error_details();
}

TEST(ClientAuthProcessor, processRejectedWithNoSan) {
    MockAuthContext mockContext;
    EXPECT_CALL(mockContext, FindPropertyValues(GRPC_X509_PEM_CERT_PROPERTY_NAME))
            .WillOnce(Return(std::vector<grpc::string_ref>{kLeafCert0}));
    EXPECT_CALL(mockContext, FindPropertyValues(GRPC_X509_SAN_PROPERTY_NAME))
            .WillOnce(Return(std::vector<grpc::string_ref>{}));
    std::shared_ptr<RootCertificateCache> cache = std::make_shared<RootCertificateCache>();
    cache->updateTrustStore(kRootCert0);
    TestingClientAuthProcessor authProcessor(/*gatewayClient*/ nullptr, cache, kMockUnitName);
    EXPECT_CALL(authProcessor, verifyRpcClientAuthorization(_, _, _, _, _, _, _)).Times(0);
    grpc::AuthMetadataProcessor::InputMetadata inputMetadata = {{kFqinRequestHeader, kMockFqin}};

    grpc::Status result =
            authProcessor.Process(inputMetadata, &mockContext, /*consumed_auth_metadata*/ nullptr,
                                  /*response_metadata*/ nullptr);

    EXPECT_EQ(result.error_code(), grpc::StatusCode::PERMISSION_DENIED)
            << "Expected to be PERMISSION_DENIED, got " << result.error_message() << "/"
            << result.error_details();
}

TEST(ClientAuthProcessor, processRejectedWithNoFqinHeader) {
    MockAuthContext mockContext;
    std::shared_ptr<RootCertificateCache> cache = std::make_shared<RootCertificateCache>();
    cache->updateTrustStore(kRootCert0);
    // client is not actually used in this unit test.
    TestingClientAuthProcessor authProcessor(nullptr, cache, kMockUnitName);
    EXPECT_CALL(authProcessor, verifyRpcClientAuthorization(_, _, _, _, _, _, _)).Times(0);

    grpc::Status result = authProcessor.Process(/*input_metadata*/ {}, &mockContext,
                                                /*consumed_auth_metadata*/ nullptr,
                                                /*response_metadata*/ nullptr);

    EXPECT_EQ(result.error_code(), grpc::StatusCode::PERMISSION_DENIED)
            << "Expected to be PERMISSION_DENIED, got " << result.error_message() << "/"
            << result.error_details();
}

TEST(ClientAuthProcessor, processRejectedWithRejectedAcl) {
    MockAuthContext mockContext;
    EXPECT_CALL(mockContext, FindPropertyValues(GRPC_X509_PEM_CERT_PROPERTY_NAME))
            .WillOnce(Return(std::vector<grpc::string_ref>{kLeafCert0}));
    EXPECT_CALL(mockContext, FindPropertyValues(GRPC_X509_SAN_PROPERTY_NAME))
            .WillOnce(Return(std::vector<grpc::string_ref>{kMockSan}));
    std::shared_ptr<RootCertificateCache> cache = std::make_shared<RootCertificateCache>();
    cache->updateTrustStore(kRootCert0);
    // client is not actually used in this unit test.
    TestingClientAuthProcessor authProcessor(nullptr, cache, kMockUnitName);
    EXPECT_CALL(authProcessor,
                verifyRpcClientAuthorization(StrEq(kMockSan), _, StrEq(kMockFqin), _,
                                             StrEq(kMockUnitName), _, _))
            .WillOnce(Return(ASDVGateway_StatusCode_PERMISSION_DENIED));
    grpc::AuthMetadataProcessor::InputMetadata inputMetadata = {{kFqinRequestHeader, kMockFqin}};

    grpc::Status result =
            authProcessor.Process(inputMetadata, &mockContext, /*consumed_auth_metadata*/ nullptr,
                                  /*response_metadata*/ nullptr);

    EXPECT_EQ(result.error_code(), grpc::StatusCode::PERMISSION_DENIED)
            << "Expected to be PERMISSION_DENIED, got " << result.error_message() << "/"
            << result.error_details();
}

}  // namespace test
}  // namespace android::sdv::grpc_tls_credentials
