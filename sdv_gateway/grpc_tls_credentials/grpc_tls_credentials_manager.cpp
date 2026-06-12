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

#include <android-base/expected.h>
#include <openssl/base.h>
#include <openssl/base64.h>
#include <openssl/obj_mac.h>
#include <openssl/pem.h>
#include <openssl/pki/verify.h>
#include <openssl/x509.h>
#include <sdv/logging.h>

#include <vector>

using bssl::UniquePtr;

namespace android::sdv::grpc_tls_credentials {

namespace {

std::string base32DnsSec(const std::string& input) {
    // The alphabet is the same as one used in Rust.
    // https://doc.servo.org/data_encoding/constant.BASE32_DNSSEC.html
    const std::string alphabet = "0123456789abcdefghijklmnopqrstuv";

    std::string result;
    int bitsLeft = 0;
    uint32_t buffer = 0;

    for (uint8_t c : input) {
        buffer = (buffer << 8) | static_cast<uint8_t>(c);
        bitsLeft += 8;

        while (bitsLeft >= 5) {
            int i = (buffer >> (bitsLeft - 5)) & 31;
            result += alphabet[i];
            bitsLeft -= 5;
        }
    }

    if (bitsLeft > 0) {
        int i = (buffer << (5 - bitsLeft)) & 31;
        result += alphabet[i];
    }

    return result;
}

android::base::expected<UniquePtr<STACK_OF(X509)>, grpc::Status> parsePemCertChain(
        std::string_view pemFullChain) {
    UniquePtr<BIO> bio(BIO_new_mem_buf(pemFullChain.data(), pemFullChain.size()));
    if (!bio) {
        LOG(ERROR) << "Failed to create BIO (size = " << pemFullChain.size() << ")";
        return android::base::unexpected(
                grpc::Status(grpc::StatusCode::INTERNAL,
                             "Failed to create structure for certificate verification"));
    }
    UniquePtr<STACK_OF(X509)> chain(sk_X509_new_null());
    if (!chain) {
        LOG(ERROR) << "Failed to create X509 chain";
        return android::base::unexpected(
                grpc::Status(grpc::StatusCode::INTERNAL,
                             "Failed to create certificate chain for certificate verification"));
    }

    for (X509* cert = nullptr; (cert = PEM_read_bio_X509(bio.get(), nullptr, nullptr, nullptr));) {
        // sk_X509_push "takes" the ownership of cert.
        sk_X509_push(chain.get(), cert);
    }
    return chain;
}

grpc::Status checkNoIntermediateCerts(STACK_OF(X509) * chain) {
    if (chain == nullptr) {
        return grpc::Status(grpc::StatusCode::INVALID_ARGUMENT, "Certificate chain is null");
    }
    int chain_len = sk_X509_num(chain);
    if (chain_len > 2) {
        LOG(ERROR) << "Certificate chain too long: " << chain_len;
        return grpc::Status(grpc::StatusCode::UNAUTHENTICATED,
                            "Intermediate certificates are not allowed in the chain");
    }
    if (chain_len == 2) {
        X509* root = sk_X509_value(chain, 1);
        if (X509_check_issued(root, root) != X509_V_OK) {
            LOG(ERROR) << "Second certificate in chain is not self-signed";
            return grpc::Status(grpc::StatusCode::UNAUTHENTICATED,
                                "Intermediate certificates are not allowed in the chain");
        }
    }
    return grpc::Status::OK;
}

// Verifies that the issuer of the leaf certificate is a distinguished name
// containing only a single Common Name (CN) field equal to the base32DnsSec-encoded
// peer VM name.
grpc::Status verifyIssuerName(const X509* leafCert, std::string_view peerVmName) {
    X509_NAME* issuerName = X509_get_issuer_name(leafCert);
    if (issuerName == nullptr) {
        return grpc::Status(grpc::StatusCode::UNAUTHENTICATED,
                            "Could not extract issuer name from peer cert");
    }

    UniquePtr<X509_NAME> expectedIssuerName(X509_NAME_new());
    if (!expectedIssuerName) {
        LOG(ERROR) << "Failed to allocate expected X509_NAME";
        return grpc::Status(grpc::StatusCode::INTERNAL, "Failed to create expected X509_NAME");
    }
    std::string expectedIssuer = base32DnsSec(std::string(peerVmName));
    std::vector<uint8_t> expectedIssuerBytes(expectedIssuer.begin(), expectedIssuer.end());
    if (X509_NAME_add_entry_by_NID(expectedIssuerName.get(), NID_commonName, MBSTRING_ASC,
                                   expectedIssuerBytes.data(), expectedIssuerBytes.size(), -1,
                                   0) != 1) {
        LOG(ERROR) << "Failed to add CN to expected X509_NAME";
        return grpc::Status(grpc::StatusCode::INTERNAL, "Failed to build expected X509_NAME");
    }

    if (X509_NAME_cmp(issuerName, expectedIssuerName.get()) != 0) {
        return grpc::Status(grpc::StatusCode::UNAUTHENTICATED,
                            "Peer certificate issuer is not matching peer vm name");
    }

    return grpc::Status::OK;
}
}  // namespace

// RootCertificateCache
grpc::Status RootCertificateCache::verify(std::string_view pemFullChain,
                                          std::string_view peerVmName) {
    // When verify is called, the TLS handshare should be finished, thus pemFullChain must be a
    // valid certificate chain of the client.
    auto chain_or_status = parsePemCertChain(pemFullChain);
    if (!chain_or_status.has_value()) {
        return chain_or_status.error();
    }
    auto chain = std::move(chain_or_status.value());
    if (sk_X509_num(chain.get()) == 0) {
        return grpc::Status(grpc::StatusCode::UNAUTHENTICATED, "No valid cert chain received");
    }

    return verifyCertificateChain(std::move(chain), peerVmName);
}

grpc::Status RootCertificateCache::verifyCertificateChain(UniquePtr<STACK_OF(X509)> chain,
                                                          std::string_view peerVmName) {
    std::lock_guard lock(mTrustStoreMutex);

    grpc::Status chain_status = checkNoIntermediateCerts(chain.get());
    if (!chain_status.ok()) {
        return chain_status;
    }

    UniquePtr<X509_STORE_CTX> ctx(X509_STORE_CTX_new());
    if (!ctx) {
        LOG(ERROR) << "Failed to create X509_STORE_CTX";
        return grpc::Status(grpc::StatusCode::INTERNAL,
                            "Failed to create context for certificate verification.");
    }

    if (peerVmName.empty()) {
        return grpc::Status(grpc::StatusCode::INVALID_ARGUMENT, "peerVmName is empty");
    }

    X509* leafCert = sk_X509_value(chain.get(), 0);

    grpc::Status issuer_status = verifyIssuerName(leafCert, peerVmName);
    if (!issuer_status.ok()) {
        return issuer_status;
    }

    if (X509_STORE_CTX_init(ctx.get(), mTrustStore.get(), leafCert, chain.get()) != 1) {
        LOG(ERROR) << "Failed to initialize X509_STORE_CTX";
        return grpc::Status(grpc::StatusCode::INTERNAL,
                            "Failed to init context for certificate verification.");
    }

    if (X509_verify_cert(ctx.get()) != 1) {
        auto error = X509_STORE_CTX_get_error(ctx.get());
        LOG(ERROR) << "Certificate verification failed with error: "
                   << X509_verify_cert_error_string(error) << " (" << error << ")";
        return grpc::Status(grpc::StatusCode::UNAUTHENTICATED,
                            "Certification verification failed.");
    }

    return grpc::Status::OK;
}

void RootCertificateCache::updateTrustStore(const std::string& rootCerts) {
    LOG(INFO) << "UpdateTrustStore";
    UniquePtr<X509_STORE> newTrustStore;
    UniquePtr<BIO> bio(BIO_new_mem_buf(rootCerts.data(), rootCerts.size()));
    if (!bio) {
        LOG(ERROR) << "UpdateTrustStore: Failed to create BIO (size = " << rootCerts.size() << ")";
        return;
    }

    newTrustStore.reset(X509_STORE_new());
    if (!newTrustStore) {
        LOG(ERROR) << "UpdateTrustStore: Failed to create X509_STORE";
        return;
    }

    UniquePtr<X509> cert;
    while ((cert = UniquePtr<X509>(PEM_read_bio_X509(bio.get(), nullptr, nullptr, nullptr)))) {
        // X509_STORE_add_cert does not take the ownership of cert.
        if (X509_STORE_add_cert(newTrustStore.get(), cert.get()) == 1) {
            char nameBuffer[128];
            // X509_get_subject_name returns an internal pointer, and should not be freed.
            X509_NAME* name = X509_get_subject_name(cert.get());
            if (name != nullptr &&
                X509_NAME_get_text_by_NID(name, NID_commonName, nameBuffer, sizeof(nameBuffer)) >
                        0) {
                LOG(INFO) << "UpdateTrustStore: Added cert CN=" << nameBuffer << " to trust store";
            } else {
                LOG(INFO) << "UpdateTrustStore: Added cert to trust store (failed to get CN)";
            }
        } else {
            LOG(ERROR) << "UpdateTrustStore: Failed to add cert to trust store";
        }
        cert = nullptr;
    }

    std::lock_guard lock(mTrustStoreMutex);
    mTrustStore = std::move(newTrustStore);

    LOG(INFO) << "UpdateTrustStore: RootCertificateCache updated";
}

grpc::Status ClientAuthProcessor::Process(
        const grpc::AuthMetadataProcessor::InputMetadata& requestHeaders,
        grpc::AuthContext* authContext, grpc::AuthMetadataProcessor::OutputMetadata*,
        grpc::AuthMetadataProcessor::OutputMetadata*) {
    auto fqinItem = requestHeaders.find(kFqinHeaderKey);
    if (fqinItem == requestHeaders.end()) {
        return grpc::Status(grpc::StatusCode::PERMISSION_DENIED, "Missing x-sdv-fqin header");
    }
    auto fqin = fqinItem->second;
    std::string_view fqinStr(fqin.data(), fqin.length());

    if (fqinStr.empty()) {
        return grpc::Status(grpc::StatusCode::UNAUTHENTICATED, "Invalid FQIN format");
    }
    auto colonPos = fqinStr.find(':');
    if (colonPos == std::string_view::npos) {
        return grpc::Status(grpc::StatusCode::UNAUTHENTICATED, "Invalid FQIN format");
    }
    std::string_view peerVmName = fqinStr.substr(0, colonPos);

    // Certificate check
    auto leafCerts = authContext->FindPropertyValues(GRPC_X509_PEM_CERT_PROPERTY_NAME);
    grpc::Status trustedStatus;
    for (grpc::string_ref cert : leafCerts) {
        if ((trustedStatus = mRootCertCache->verify(std::string_view(cert.data(), cert.length()),
                                                    peerVmName))
                    .ok()) {
            break;
        }
    }
    if (!trustedStatus.ok()) {
        return trustedStatus;
    }

    // ACL check
    auto sanProperties = authContext->FindPropertyValues(GRPC_X509_SAN_PROPERTY_NAME);
    if (sanProperties.size() == 0) {
        return grpc::Status(grpc::StatusCode::PERMISSION_DENIED, "Client cert has no SAN field");
    }
    auto san = sanProperties[0];

    LOG(DEBUG) << "ClientAuthProcessor: SAN: " << san << " FQIN: " << fqin
               << " ServiceUnit: " << mUnitName;
    ASDVGateway_StatusCode_t statusCode =
            verifyRpcClientAuthorization(san.data(), san.size(), fqin.data(), fqin.size(),
                                         mUnitName.data(), mUnitName.size(), nullptr);

    return statusCode == ASDVGateway_StatusCode_OK
            ? grpc::Status::OK
            : grpc::Status(grpc::StatusCode::PERMISSION_DENIED, "Client is not authorized");
}

IssuerCommonNameVerifier::IssuerCommonNameVerifier(const std::string& expectedIssuer) {
    mExpectedIssuerValue = "CN=" + base32DnsSec(expectedIssuer);
}

bool IssuerCommonNameVerifier::Verify(
        grpc::experimental::TlsCustomVerificationCheckRequest* request,
        std::function<void(grpc::Status)>, grpc::Status* sync_status) {
    if (request == nullptr) {
        *sync_status = grpc::Status(grpc::StatusCode::INVALID_ARGUMENT, "Request cannot be null");
        return true;
    }

    // Enforce no intermediates rule
    grpc::string_ref chain_pem = request->peer_cert_full_chain();
    auto chain_or_status =
            parsePemCertChain(std::string_view(chain_pem.data(), chain_pem.length()));
    if (!chain_or_status.has_value()) {
        LOG(INFO) << "Verification error: Certificate chain parsing failed: "
                  << chain_or_status.error().error_message();
        *sync_status = chain_or_status.error();
        return true;
    }
    auto chain = std::move(chain_or_status.value());
    grpc::Status chain_status = checkNoIntermediateCerts(chain.get());
    if (!chain_status.ok()) {
        LOG(INFO) << "Verification error: Certificate chain invalid: "
                  << chain_status.error_message();
        *sync_status = chain_status;
        return true;
    }

    grpc::string_ref common_name = request->verified_root_cert_subject();
    if (common_name != grpc::string_ref(mExpectedIssuerValue)) {
        LOG(INFO) << "Verification error: Certificate issuer " << common_name << " is not equal to "
                  << mExpectedIssuerValue;
        *sync_status =
                grpc::Status(grpc::StatusCode::UNAUTHENTICATED,
                             "Custom verification failed: Issuer name is missing or incorrect.");
        return true;
    }
    *sync_status = grpc::Status();
    return true;
}

void IssuerCommonNameVerifier::Cancel(grpc::experimental::TlsCustomVerificationCheckRequest*) {}

}  // namespace android::sdv::grpc_tls_credentials
