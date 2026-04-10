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

#include "NativeSdvGatewayTestApp.h"

#include "google/protobuf/util/delimited_message_util.h"
#include "libsdvgatewayclient.h"

#include <android-base/logging.h>
#include <android/binder_manager.h>
#include <android/binder_process.h>
#include <google/protobuf/descriptor.h>
#include <google/protobuf/descriptor_database.h>
#include <google/protobuf/dynamic_message.h>
#include <google/protobuf/message.h>
#include <google/protobuf/text_format.h>
#include <grpcpp/grpcpp.h>
#include <grpcpp/server_context.h>
#include <openssl/base.h>
#include <openssl/obj_mac.h>
#include <openssl/pem.h>
#include <openssl/pki/verify.h>
#include <openssl/x509.h>
#include <sdv/logging.h>

#include <grpc_tls_credentials_manager.h>

#include <chrono>
#include <condition_variable>
#include <csignal>
#include <cstdint>
#include <memory>
#include <mutex>
#include <optional>
#include <set>
#include <string>
#include <string_view>
#include <thread>

#include <cluster.grpc.pb.h>
#include <google/protobuf/descriptor.pb.h>
#include <message_metadata.pb.h>
#include <mirror.pb.h>
#include <tire.pb.h>

using android::sdv::grpc_tls_credentials::ClientAuthProcessor;
using android::sdv::grpc_tls_credentials::IssuerCommonNameVerifier;
using android::sdv::grpc_tls_credentials::RootCertificateCache;
using bssl::UniquePtr;
using google::protobuf::Descriptor;
using google::protobuf::Empty;
using google::protobuf::io::ArrayInputStream;
using google::protobuf::io::ArrayOutputStream;
using google::protobuf::io::CodedInputStream;
using google::protobuf::io::CodedOutputStream;
using google::sdv::vsidl::MessageMetadata;

using namespace std::chrono_literals;
using namespace google::protobuf::util;

namespace android::sdv::samples::gateway {

namespace {

constexpr std::chrono::nanoseconds kBatchingWindowMs = std::chrono::milliseconds(10);

// ASDVGateway_Status_t allows us to retrieve the error message in addition to the
// ASDVGateway_StatusCode that is being returned by most API functions. This structure allocates a
// buffer for ASDVGateway_Status_t to store the error message in.
struct StatusWithErrorMsg : ASDVGateway_Status_t {
    StatusWithErrorMsg() {
        statusCode = ASDVGateway_StatusCode_OK;
        errorMessage = errorMessageBuffer.data();
        maxErrorMessageSize = errorMessageBuffer.size();
    }

    std::array<char, 2048> errorMessageBuffer;
};

void printStatus(const char* operationDescription, const StatusWithErrorMsg& statusWithErrorMsg) {
    if (statusWithErrorMsg.statusCode != ASDVGateway_StatusCode_OK) {
        LOG(ERROR) << operationDescription
                   << " completed with status: " << statusWithErrorMsg.statusCode
                   << " and error message: " << statusWithErrorMsg.errorMessage;
    } else {
        LOG(INFO) << operationDescription << " completed successfully";
    }
}

// Creates the credentials for a gRPC channel used by an RPC client.
std::shared_ptr<grpc::ChannelCredentials> createSecureChannelCredentials(
        ASDVGateway_RpcCredentials_t* rpcCredentials) {
    grpc::experimental::TlsChannelCredentialsOptions options;
    options.set_certificate_provider(
            std::make_shared<grpc::experimental::StaticDataCertificateProvider>(
                    rpcCredentials->rootCertsPem,
                    std::vector<grpc::experimental::IdentityKeyCertPair>{
                            grpc::experimental::IdentityKeyCertPair{
                                    .private_key = rpcCredentials->privateKeyPem,
                                    .certificate_chain = rpcCredentials->certChainPem,
                            }}));
    options.set_verify_server_certs(true);
    // These options are needed to prevent the TLS Security connector from searching for root and
    // server certs on the device.
    options.watch_identity_key_cert_pairs();
    options.watch_root_certs();

    std::shared_ptr<grpc::experimental::CertificateVerifier> custom_verifier =
            grpc::experimental::ExternalCertificateVerifier::Create<IssuerCommonNameVerifier>(
                    rpcCredentials->vmName);

    options.set_certificate_verifier(std::move(custom_verifier));

    return grpc::experimental::TlsCredentials(options);
}

// Creates the credentials for setting up a gRPC server. The rpcCredentials is used for
// providing the server's certificate.
std::shared_ptr<grpc::ServerCredentials> createSecureServerCredentials(
        ASDVGateway_Client* gatewayClient,
        std::shared_ptr<RootCertificateCache> rootCertificateCache,
        ASDVGateway_RpcCredentials_t* rpcCredentials, std::string_view serverUnitName) {
    grpc::experimental::TlsServerCredentialsOptions options(
            std::make_shared<grpc::experimental::StaticDataCertificateProvider>(
                    std::vector<grpc::experimental::IdentityKeyCertPair>{
                            grpc::experimental::IdentityKeyCertPair{
                                    .private_key = rpcCredentials->privateKeyPem,
                                    .certificate_chain = rpcCredentials->certChainPem,
                            }}));
    options.set_cert_request_type(GRPC_SSL_REQUEST_AND_REQUIRE_CLIENT_CERTIFICATE_BUT_DONT_VERIFY);
    // These options are needed to prevent the TLS Security connector from searching for root
    // and server certs on the device.
    options.watch_identity_key_cert_pairs();

    auto credentials = grpc::experimental::TlsServerCredentials(options);
    credentials->SetAuthMetadataProcessor(
            std::make_shared<ClientAuthProcessor>(gatewayClient, std::move(rootCertificateCache),
                                                  serverUnitName));

    return credentials;
}

// Creates a secure or unsecure channel depending on the parameters from the SDV Gateway.
std::shared_ptr<grpc::Channel> createChannel(const ASDVGateway_SocketAddress_t& socketAddress,
                                             ASDVGateway_RpcCredentials_t* rpcCredentials) {
    std::string address =
            std::string(socketAddress.host) + ":" + std::to_string(socketAddress.port);
    if (rpcCredentials == nullptr) {
        return grpc::CreateChannel(address, grpc::InsecureChannelCredentials());
    } else {
        grpc::ChannelArguments args;
        args.SetSslTargetNameOverride(rpcCredentials->subjectAlternativeName);
        return grpc::CreateCustomChannel(address, createSecureChannelCredentials(rpcCredentials),
                                         args);
    }
}

void SetField(char* dest_field, const std::string& value, size_t N) {
    strncpy(dest_field, value.data(), N - 1);
    dest_field[N - 1] = '\0';
}

}  // namespace

NativeSdvGatewayTestApp::NativeSdvGatewayTestApp() {
    StatusWithErrorMsg statusWithErrorMsg;
    ASDVGateway_Client_new(&mClient, &statusWithErrorMsg);
    printStatus("ASDVGateway_Client_new", statusWithErrorMsg);
    mRootCertificateCache = std::make_shared<RootCertificateCache>();
}

NativeSdvGatewayTestApp::~NativeSdvGatewayTestApp() {
    shutdown();
}

/** Initializes the communication with the SDV Gateway and also starts the reader thread*/
void NativeSdvGatewayTestApp::initComms(const ASDVGateway_InitCommsParams_t& params) {
    if (mClient == nullptr) {
        LOG(ERROR) << "Missing client. Skipping initComms";
        return;
    }
    if (mClientInitialized) {
        LOG(ERROR) << "Already initialized. Skipping initComms";
        return;
    }

    StatusWithErrorMsg statusWithErrorMsg;
    ASDVGateway_StatusCode_t statusCode =
            ASDVGateway_Client_initComms(mClient, &params, &statusWithErrorMsg);
    printStatus("ASDVGateway_Client_initComms", statusWithErrorMsg);

    mClientInitialized = (statusCode == ASDVGateway_StatusCode_OK);

    if (mClientInitialized) {
        // Store the value of the "x-sdv-fqin" header that must be set when connecting to RPC
        // servers. A temporarily buffer containing only NILs and sufficiently large for the
        // largest FQIN is filled by the C API call. The C string (until the first NIL) is
        // copied from the buffer to a string for use with the gRPC API.
        std::array<char, ASDVGATEWAY_SERVICE_FQIN_NAME_MAX_SIZE_BYTES_INCLUDING_NUL> fqinBuffer{};
        ASDVGateway_Client_getOwnServiceFqinAsString(mClient, fqinBuffer.size(), fqinBuffer.data(),
                                                     &statusWithErrorMsg);
        printStatus("ASDVGateway_Client_getOwnServiceFqinAsString", statusWithErrorMsg);
        mSdvFqinHeader = fqinBuffer.data();
    }

    // Starts the reader thread which waits listens for any new read notification added
    // to the reader queue, and executes the read call.
    mReaderThread = std::thread(&NativeSdvGatewayTestApp::readAndPrintMessages, this);
    mConfigurationThread = std::thread(&NativeSdvGatewayTestApp::handleConfigurationChanges, this);

    registerClientNotificationCallback();
}

std::string NativeSdvGatewayTestApp::getSdvFqinHeader() {
    return mSdvFqinHeader;
}

void NativeSdvGatewayTestApp::readUsingPublicationIds(std::set<int32_t> publicationIds) {
    for (auto& publicationId : publicationIds) {
        if (this->mSubscriptionMetadataStore.find(publicationId) ==
            this->mSubscriptionMetadataStore.end()) {
            LOG(ERROR) << "Subscription Metadata not found for publication: " << publicationId;
            continue;
        }

        auto subscriptionMetadata = this->mSubscriptionMetadataStore[publicationId];
        auto pubMetadata = subscriptionMetadata.pubMetadata;
        auto appMetadata = subscriptionMetadata.appMetadata;

        uint32_t messagesAvailable = 0;
        StatusWithErrorMsg statusWithErrorMsg;

        ASDVGateway_Client_availableToRead(this->mClient, publicationId, &messagesAvailable,
                                           &statusWithErrorMsg);

        if (statusWithErrorMsg.statusCode != ASDVGateway_StatusCode_OK || messagesAvailable == 0) {
            LOG(ERROR) << "No messages available for publicationId id: " << publicationId;
            continue;
        }

        std::vector<uint8_t> bytesForMessages;
        bytesForMessages.resize(pubMetadata.messageSizeBytes * messagesAvailable);
        uint32_t actualMessageCount = 0;
        ASDVGateway_Client_readAvailableMessages(this->mClient, publicationId,
                                                 bytesForMessages.data(), bytesForMessages.size(),
                                                 &actualMessageCount, &statusWithErrorMsg);
        if (actualMessageCount == 0) {
            LOG(ERROR) << "Unable to read messages for publicationId id: " << publicationId;
            continue;
        }

        MessageMetadata messageMetadataProto;
        std::string serializedFdProto(appMetadata.begin(), appMetadata.end());

        if (!messageMetadataProto.ParseFromString(serializedFdProto)) {
            LOG(ERROR) << "Failed to deserialize FileDescriptorProto from "
                          "valueHolder for publicationId id: "
                       << publicationId;
            continue;
        }

        // Building descriptor database based on the application metadata.
        google::protobuf::SimpleDescriptorDatabase descriptorDb;
        for (const auto& fd : messageMetadataProto.file_descriptors()) {
            if (!descriptorDb.Add(fd)) {
                LOG(ERROR) << "Failed to add file descriptor from publicationId id: "
                           << publicationId;
                continue;
            }
        }

        // Create a descriptor pool.
        google::protobuf::DescriptorPool pool(&descriptorDb);
        pool.AllowUnknownDependencies();

        // Add the file descriptor proto to the pool.
        auto fullyQualifiedName = messageMetadataProto.message_full_name();
        if (fullyQualifiedName.starts_with(".")) {
            fullyQualifiedName = fullyQualifiedName.substr(1);
        }
        const Descriptor* messageDescriptor = pool.FindMessageTypeByName(fullyQualifiedName);

        if (messageDescriptor == nullptr) {
            LOG(ERROR) << "Failed to get messageDescriptor for: "
                       << messageMetadataProto.message_full_name();
            continue;
        }

        google::protobuf::DynamicMessageFactory factory;

        // Create a new message based on the descriptor.
        const google::protobuf::Message* prototype = factory.GetPrototype(messageDescriptor);

        for (size_t i = 0; i < actualMessageCount; ++i) {
            size_t startIndex = i * pubMetadata.messageSizeBytes;
            // Create an ArrayInputStream to read the current message
            google::protobuf::io::ArrayInputStream arrayInputStream(bytesForMessages.data() +
                                                                            startIndex,
                                                                    pubMetadata.messageSizeBytes);
            CodedInputStream codedInputStream(&arrayInputStream);

            // Parse the delimited message from the CodedInputStream.
            uint32_t size;
            std::unique_ptr<google::protobuf::Message> parsedMessage(prototype->New());
            if (codedInputStream.ReadVarint32(&size)) {
                google::protobuf::io::CodedInputStream::Limit limit =
                        codedInputStream.PushLimit(size);
                if (parsedMessage->ParseFromCodedStream(&codedInputStream)) {
                    std::string messageString;
                    google::protobuf::TextFormat::PrintToString(*parsedMessage, &messageString);
                    LOG(INFO) << "Read data tunnel message: " << messageString
                              << "from publicationId: " << publicationId;
                } else {
                    LOG(ERROR) << "Failed to ReadVarint32 for publicationId id: " << publicationId;
                }
                codedInputStream.PopLimit(limit);
            } else {
                LOG(ERROR) << "Failed to ReadVarint32 for publicationId id: " << publicationId;
            }
        }
    }
}

// Process Data Tunnel message available notification as long as the application is running. The
// processing is done in a dedicated worker thread and involves repeating the steps:
//
// 1. Waits for notifications originating from the SDV Gateway Subscription callback.
// 2. Calls a helper method to read messages from the Data Tunnel publisher, decodes the
// protobuf and prints them to the logger.
void NativeSdvGatewayTestApp::readAndPrintMessages() {
    LOG(INFO) << "Started readAndPrintMessages";
    while (!isShutdownRequested()) {
        std::set<int32_t> publicationIds;
        {
            std::unique_lock guard(mPendingReadPublicationsIdsMutex);
            mPendingReadCondition.wait_for(guard, kBatchingWindowMs, [this]() {
                return !mPendingReadPublicationsIds.empty() || isShutdownRequested();
            });
            std::swap(publicationIds, mPendingReadPublicationsIds);
        }

        readUsingPublicationIds(publicationIds);
    }
    LOG(INFO) << "Stopped readAndPrintMessages";
}

// Fetches the current service units and prints the fetch result.
void NativeSdvGatewayTestApp::fetchServiceUnitChanges(ASDVGateway_UnitType_t unitType) {
    if (!mClientInitialized) {
        LOG(ERROR) << "Initialized client required. Skipping fetchServiceUnitChanges";
        return;
    }

    StatusWithErrorMsg statusWithErrorMsg;
    ASDVGateway_Client_fetchServiceUnitsByType(mClient, &unitType,
                                               NativeSdvGatewayTestApp::FetchServiceUnitsCallback,
                                               this, &statusWithErrorMsg);
    printStatus("ASDVGateway_Client_fetchServiceUnitsByType", statusWithErrorMsg);
}

// Registers a callback lister for service unit changes which notifies the application
// when the state of a service unit changes registered or unregistered.
void NativeSdvGatewayTestApp::listenForServiceUnitChanges(ASDVGateway_UnitType_t unitType) {
    if (!mClientInitialized) {
        LOG(ERROR) << "Initialized client required. Skipping listenForServiceUnitChanges";
        return;
    }

    LOG(INFO) << "Listen for Service Unit Changes for " << unitType.unitTypeName;

    StatusWithErrorMsg statusWithErrorMsg;
    ASDVGateway_Client_registerListenerForServiceUnitChangeByType(
            mClient, &unitType, NativeSdvGatewayTestApp::ServiceUnitChangeListenerCallback, this,
            &mListenerHandle, &statusWithErrorMsg);
    printStatus("ASDVGateway_Client_registerListenerForServiceUnitChangeByType",
                statusWithErrorMsg);
}

// Creates a gRPC server running the provided service and return the listening port of the
// server. This RPC server can't be discovered by any applications until it is registered.
NativeSdvGatewayTestApp::RpcServerHolder NativeSdvGatewayTestApp::createGrpcServer(
        std::string_view serverUnitName, grpc::Service* serviceImpl) {
    RpcServerHolder result;
    if (!mClientInitialized) {
        LOG(ERROR) << "Initialized client required. Skipping createGrpcServer";
        return result;
    }
    if (serviceImpl == nullptr) {
        LOG(ERROR) << "serviceImpl required. Skipping createGrpcServer";
        return result;
    }

    // Retrieve the credentials that must be used when creating RPC servers or connecting to RPC
    // servers. The credentials allow for confidential communication between services using TLS.
    // The absence of the credentials indicates that insecure connections must be used. The
    // credentials TLS mutual authentication is used depending on the SDV Boot Mode. TLS is used
    // if SDV Boot Mode is LOCKED, and insecure communication if the SDV Boot Mode is UNLOCKED.
    ASDVGateway_RpcCredentials_t* rpcCredentials = nullptr;
    StatusWithErrorMsg statusWithErrorMsg;
    ASDVGateway_Client_rpcCredentials(mClient, &rpcCredentials, &statusWithErrorMsg);
    printStatus("ASDVGateway_Client_rpcCredentials", statusWithErrorMsg);
    if (statusWithErrorMsg.statusCode != ASDVGateway_StatusCode_OK) {
        return result;
    }

    if (rpcCredentials == nullptr) {
        LOG(INFO) << "Use insecure credentials";
    } else {
        LOG(INFO) << "Use secure credentials:";
        LOG(INFO) << "RootCerts:  " << rpcCredentials->rootCertsPem;
        LOG(INFO) << "CertChain:  " << rpcCredentials->certChainPem;
        LOG(INFO) << "SAN: " << rpcCredentials->subjectAlternativeName;
    }

    grpc::ServerBuilder builder;
    // Allow gRPC server to bind to a port selected by the underlying implementation (eg:
    // OkHttp).
    const std::string kServerAddress = "0.0.0.0:0";
    int selectedPort = 0;

    if (rpcCredentials == nullptr) {
        builder.AddListeningPort(kServerAddress, grpc::InsecureServerCredentials(), &selectedPort);
    } else {
        builder.AddListeningPort(kServerAddress,
                                 createSecureServerCredentials(mClient, mRootCertificateCache,
                                                               rpcCredentials, serverUnitName),
                                 &selectedPort);
        mRootCertificateCache->updateTrustStore(rpcCredentials->rootCertsPem);
    }

    // Release the RPC credentials now that they are not needed anymore.
    ASDVGateway_Client_deleteRpcCredentials(mClient, rpcCredentials);
    builder.RegisterService(serviceImpl);

    // The order of the operations is important. "selectedPort" is only set after the server is
    // built and started.
    result.server = builder.BuildAndStart();
    result.listeningPort = static_cast<uint16_t>(selectedPort);
    LOG(INFO) << "Created gRPC server listening on port: " << selectedPort;
    return result;
}

// Registers a gRPC server with the SDV Gateway so that it can be discovered by other
// SDV applications.
void NativeSdvGatewayTestApp::registerGrpcServer(
        const ASDVGateway_RegisterRpcServerParams_t& params) {
    if (!mClientInitialized) {
        LOG(ERROR) << "Initialized client required. Skipping registerGrpcServer";
        return;
    }
    if (params.listeningPort == 0) {
        LOG(ERROR) << "Invalid listeningPort: " << params.listeningPort
                   << ". Skipping registerGrpcServer";
        return;
    }

    StatusWithErrorMsg statusWithErrorMsg;
    ASDVGateway_Client_registerRpcServer(mClient, &params, &statusWithErrorMsg);
    printStatus("ASDVGateway_Client_registerRpcServer", statusWithErrorMsg);
}

// Unregisters a gRPC service with the given name.
void NativeSdvGatewayTestApp::unregisterGrpcServer(std::string_view serviceUnitName) {
    if (!mClientInitialized) {
        LOG(ERROR) << "Initialized client required. Skipping unregisterGrpcServer";
        return;
    }

    ASDVGateway_UnregisterRpcServerParams_t params;
    strncpy(params.serviceUnitName, serviceUnitName.data(), sizeof(params.serviceUnitName));

    StatusWithErrorMsg statusWithErrorMsg;
    ASDVGateway_Client_unregisterRpcServer(mClient, &params, &statusWithErrorMsg);
    printStatus("ASDVGateway_Client_unregisterRpcServer", statusWithErrorMsg);
}

void NativeSdvGatewayTestApp::createManagedGrpcServer(
        const ASDVGateway_RegisterRpcServerParams_t& params,
        std::shared_ptr<grpc::Service> serviceImpl) {
    std::string serverUnitName = params.serviceUnitName;

    RpcServerHolder serverHolder{};
    if (ASDVGateway_Client_isProcessBoundToSdvRpcNetworkInterface(mClient)) {
        serverHolder = createGrpcServer(serverUnitName, serviceImpl.get());
        if (serverHolder.server == nullptr) {
            LOG(ERROR) << "Failed to create server for " << serverUnitName;
        }
    }

    auto serverAndServiceHolder = std::make_unique<RpcServerAndServiceHolder>();
    serverAndServiceHolder->server = std::move(serverHolder.server);
    serverAndServiceHolder->service = std::move(serviceImpl);
    serverAndServiceHolder->registerParams = params;
    const uint8_t* valueHolderPtr = params.applicationMetadata.valueHolder;
    if (valueHolderPtr != nullptr) {
        uint32_t valueHolderSizeBytes = params.applicationMetadata.valueHolderSizeBytes;
        serverAndServiceHolder->valueHolder.assign(valueHolderPtr,
                                                   valueHolderPtr + valueHolderSizeBytes);
        serverAndServiceHolder->registerParams.applicationMetadata.valueHolder =
                serverAndServiceHolder->valueHolder.data();
        serverAndServiceHolder->registerParams.applicationMetadata.valueHolderSizeBytes =
                valueHolderSizeBytes;
    }
    serverAndServiceHolder->registerParams.listeningPort = serverHolder.listeningPort;
    RpcServerAndServiceHolder* serverAndServiceHolderPtr = serverAndServiceHolder.get();

    std::unique_ptr<RpcServerAndServiceHolder> oldServerAndServiceHolder;
    std::lock_guard guard(mRpcServersMutex);
    auto it = mRpcServers.find(serverUnitName);
    if (it == mRpcServers.end()) {
        mRpcServers[serverUnitName] = std::move(serverAndServiceHolder);
    } else {
        oldServerAndServiceHolder = std::move(it->second);
        it->second = std::move(serverAndServiceHolder);
    }

    if (oldServerAndServiceHolder != nullptr && oldServerAndServiceHolder->server != nullptr) {
        unregisterGrpcServer(serverUnitName);
        oldServerAndServiceHolder->server->Shutdown();
        oldServerAndServiceHolder->server = nullptr;
    }
    if (serverAndServiceHolderPtr->server != nullptr) {
        registerGrpcServer(serverAndServiceHolderPtr->registerParams);
    }
}

void NativeSdvGatewayTestApp::startOrStopManagedGrpcServers(bool shouldStart) {
    std::lock_guard guard(mRpcServersMutex);
    for (const auto& kv : mRpcServers) {
        const std::string& serverUnitName = kv.first;
        RpcServerAndServiceHolder* serverAndServiceHolder = kv.second.get();

        if (serverAndServiceHolder->server != nullptr) {
            LOG(INFO) << "Unregister and stop managed gRPC Server " << serverUnitName;
            unregisterGrpcServer(serverUnitName);
            serverAndServiceHolder->server->Shutdown();
            serverAndServiceHolder->server = nullptr;
        } else {
            LOG(INFO) << "Managed gRPC Server " << serverUnitName << " not running";
        }

        if (shouldStart) {
            RpcServerHolder serverHolder =
                    createGrpcServer(serverUnitName, serverAndServiceHolder->service.get());
            if (serverHolder.server == nullptr) {
                LOG(INFO) << "Failed to start managed gRPC Server " << serverUnitName;
            } else {
                LOG(INFO) << "Start and register managed gRPC Server " << serverUnitName
                          << " on port: " << serverHolder.listeningPort;
                serverAndServiceHolder->registerParams.listeningPort = serverHolder.listeningPort;
                serverAndServiceHolder->server = std::move(serverHolder.server);
                registerGrpcServer(serverAndServiceHolder->registerParams);
            }
        }
    }
}

// Finds a specific RPC server, creates and returns the gRPC channel to it.
std::shared_ptr<grpc::Channel> NativeSdvGatewayTestApp::connectToGrpcServer(
        const ASDVGateway_FindRpcServerByNameParams_t& params) {
    if (!mClientInitialized) {
        LOG(ERROR) << "Initialized client required. Skipping connectToGrpcServer";
        return nullptr;
    }

    ASDVGateway_SocketAddress_t socketAddress;
    ASDVGateway_RpcCredentials_t* rpcCredentials = nullptr;
    StatusWithErrorMsg statusWithErrorMsg;
    ASDVGateway_Client_findRpcServerByName(mClient, &params, &socketAddress, &rpcCredentials,
                                           &statusWithErrorMsg);
    printStatus("ASDVGateway_Client_findRpcServerByName", statusWithErrorMsg);

    std::shared_ptr<grpc::Channel> channel;
    if (statusWithErrorMsg.statusCode == ASDVGateway_StatusCode_OK) {
        channel = createChannel(socketAddress, rpcCredentials);
    }
    // Release the RPC credentials now that they are not needed anymore.
    ASDVGateway_Client_deleteRpcCredentials(mClient, rpcCredentials);
    return channel;
}

// Creates a publication for publishing MirrorPositionAdjust proto messages and starts
// publishing messages in a thread.
void NativeSdvGatewayTestApp::createMirrorPositionAdjustPublicationAndPublishMessagesAsync() {
    auto publicationMetadata = createPublication(ASDVGateway_CreatePublicationParamsV2_t{
            .serviceUnitName = "mirror-position-adjust-impl-1",
            .unitType =
                    ASDVGateway_UnitType_t{
                            .sdvPackageName = "com.android.sdv.samples.gateway",
                            .serviceBundleName = "DtPublisher",
                            .unitTypeName = "MirrorPositionAdjust",
                    },
            .publisherUnitMetadata =
                    ASDVGateway_PublisherUnitMetadataV2_t{
                            .version = 1,
                            .messageSizeBytes = 64,
                            .messageCount = 16,
                            .topicName = "mirror-position-adjust-instances-car-monitor-app",
                    },
    });

    // Start a thread that publishes messages at regular intervals.
    if (!publicationMetadata.has_value()) {
        return;
    }
    mWriterThread = std::thread([this, publicationMetadata = publicationMetadata.value()]() {
        LOG(INFO) << "Publisher thread started";
        StatusWithErrorMsg statusWithErrorMsg;
        float intensityPercent = 0.0f;
        while (!isShutdownRequested()) {
            std::this_thread::sleep_for(3s);
            // Create message to publish.
            com::android::sdv::samples::gateway::MirrorPositionAdjust mirrorProto;
            mirrorProto.set_axis(
                    com::android::sdv::samples::gateway::MirrorPositionAdjust_Axis_AXIS_Y);
            mirrorProto.set_intensity(intensityPercent);
            intensityPercent += 0.01f;
            if (intensityPercent > 1.0f) {
                intensityPercent = 0.0f;
            }

            // Serialize the message to bytes. The serialized protobuf must be at most
            // "messageSizeBytes".
            std::vector<uint8_t> serializedMessage(publicationMetadata.messageSizeBytes);
            ArrayOutputStream aos =
                    ArrayOutputStream(serializedMessage.data(), mirrorProto.ByteSizeLong() + 1);
            auto codedOutputStream = CodedOutputStream(&aos);
            SerializeDelimitedToCodedStream(mirrorProto, &codedOutputStream);
            // Publish the serialized message. It is the responsibility of the subscriber to
            // deserialize it.
            ASDVGateway_Client_publishMessages(mClient, serializedMessage.data(),
                                               serializedMessage.size(),
                                               publicationMetadata.publicationId,
                                               &statusWithErrorMsg);
            printStatus("ASDVGateway_Client_publishMessages", statusWithErrorMsg);
        }
        LOG(INFO) << "Publisher thread done";
    });
}

// Creates a Data Tunnel publication and in case of success returns its metadata (that can be
// used to publish messages)
std::optional<ASDVGateway_PublicationMetadata_t> NativeSdvGatewayTestApp::createPublication(
        const ASDVGateway_CreatePublicationParamsV2_t& params) {
    if (!mClientInitialized) {
        LOG(ERROR) << "Initialized client required. Skipping createPublication";
        return std::nullopt;
    }

    ASDVGateway_PublicationMetadata_t metadata;
    StatusWithErrorMsg statusWithErrorMsg;
    ASDVGateway_Client_createPublicationV2(mClient, &params, &metadata, &statusWithErrorMsg);

    printStatus("ASDVGateway_Client_createPublication", statusWithErrorMsg);
    if (statusWithErrorMsg.statusCode == ASDVGateway_StatusCode_OK) {
        std::ostringstream oss;
        LOG(INFO) << "createdPublication { publicationId: " << metadata.publicationId
                  << ", messageSizeBytes: " << metadata.messageSizeBytes
                  << ", messageCount: " << metadata.messageCount << " }";

        return std::make_optional(metadata);
    }
    return std::nullopt;
}

// Subscribes to a Service Unit using its definition
void NativeSdvGatewayTestApp::subscribeWithServiceUnitDefinition(
        const ASDVGateway_ServiceUnitDefinition* serviceUnitDefinition) {
    // Dispatch the notification to the read Data Tunnel messages worker thread
    auto sendToConsumerQueue = [this](int32_t publicationId) {
        std::lock_guard guard(mPendingReadPublicationsIdsMutex);
        mPendingReadPublicationsIds.insert(publicationId);
        mPendingReadCondition.notify_all();
    };

    // Callback for receiving notifications for subscribed publications from the SDV Gateway
    // client. Applications should not do lengthy operations in the callback because that would
    // block the SDV Gateway client's dispatcher thread.
    SubscriptionNotificationCb notificationCb =
            [sendToConsumerQueue](const ASDVGateway_SubscriptionNotificationData_t& notification) {
                if (notification.notificationType ==
                    ASDVGateway_SubscriptionNotificationType_DataAvailable) {
                    sendToConsumerQueue(notification.publication.publicationId);
                } else {
                    LOG(INFO) << "unhandled tire notification" << notification.notificationType;
                }
            };

    StatusWithErrorMsg statusWithErrorMsg;
    ASDVGateway_ServiceUnitIdentifier_t serviceUnitIdentifier;
    ASDVGateway_ServiceUnitDefinition_getServiceUnitIdentifier(this->mClient, serviceUnitDefinition,
                                                               &serviceUnitIdentifier,
                                                               &statusWithErrorMsg);
    if (statusWithErrorMsg.statusCode != ASDVGateway_StatusCode_OK) {
        LOG(ERROR) << "Unable to get ServiceUnitIdentifier";
        return;
    }

    ASDVGateway_UnitType_t unitType;
    ASDVGateway_ServiceUnitDefinition_getUnitType(this->mClient, serviceUnitDefinition, &unitType,
                                                  &statusWithErrorMsg);
    if (statusWithErrorMsg.statusCode != ASDVGateway_StatusCode_OK) {
        LOG(ERROR) << "Unable to get unitType";
        return;
    }

    ASDVGateway_SubscribeToPublicationByNameParams_t params;
    SetField(params.sdvVmName, serviceUnitIdentifier.serviceFqin.sdvVmName,
             sizeof(params.sdvVmName));
    SetField(params.packageName, serviceUnitIdentifier.serviceFqin.packageName,
             sizeof(params.packageName));
    SetField(params.serviceBundleName, serviceUnitIdentifier.serviceFqin.serviceBundleName,
             sizeof(params.serviceBundleName));
    SetField(params.serviceUnitName, serviceUnitIdentifier.serviceUnitName,
             sizeof(params.serviceUnitName));

    auto pubMetadata = subscribeToPublicationByName(
            params,
            ASDVGateway_Subscriber_Options_t{
                    // Set the flag to read the last available message.
                    .flags = ASDVGATEWAY_SUBSCRIBER_OPTIONS_FLAG_FETCHLASTMESSAGE,
                    .minIntervalMs = 0,
            });

    if (!pubMetadata.has_value()) {
        return;
    }

    auto appMetadata = getApplicationMetadata(serviceUnitDefinition);
    if (!appMetadata.has_value()) {
        return;
    } else {
        LOG(INFO) << "Got app metadata of size: " << appMetadata->size();
    }

    auto callbackPtr = std::make_shared<SubscriptionNotificationCb>();
    *callbackPtr = std::move(notificationCb);

    ASDVGateway_Client_setNotificationCallbackForPublicationId(
            mClient, pubMetadata->publicationId,
            NativeSdvGatewayTestApp::SubscriptionNotificationCallback,
            reinterpret_cast<void*>(callbackPtr.get()), &statusWithErrorMsg);

    if (statusWithErrorMsg.statusCode != ASDVGateway_StatusCode_OK) {
        LOG(ERROR) << "Unable to set notification handler";
        return;
    }

    const auto unitTypeName = std::string(unitType.unitTypeName);

    SubscriptionMetadata metadata;
    metadata.appMetadata = appMetadata.value();
    metadata.pubMetadata = pubMetadata.value();
    metadata.callback = callbackPtr;
    metadata.unitTypeName = unitTypeName;

    mSubscriptionMetadataStore.emplace(pubMetadata->publicationId, std::move(metadata));
    LOG(INFO) << "subscribeWithServiceUnitDefinition successful for "
              << serviceUnitIdentifier.serviceUnitName;
}

// ApplicationMetadata contains the serialized FileDescriptorProto as a byte array and
// the size of the byte array. This function fetches the application metadata for a
// service unit definition and converts it into a byte vector.
std::optional<std::vector<uint8_t>> NativeSdvGatewayTestApp::getApplicationMetadata(
        const ASDVGateway_ServiceUnitDefinition* serviceUnitDefinition) {
    uint32_t valueHolderSize;
    ASDVGateway_Status_t outStatus;

    ASDVGateway_ServiceUnitDefinition_getValueHolderSizeBytes(mClient, serviceUnitDefinition,
                                                              &valueHolderSize, &outStatus);

    if (outStatus.statusCode != ASDVGateway_StatusCode_OK) {
        LOG(ERROR) << "Unable to get ValueHolderSizeBytes";
        return std::nullopt;
    }

    std::vector<uint8_t> valueHolder(valueHolderSize);
    ASDVGateway_ServiceUnitDefinition_getValueHolderBuffer(mClient, serviceUnitDefinition,
                                                           valueHolderSize, valueHolder.data(),
                                                           &outStatus);

    if (outStatus.statusCode != ASDVGateway_StatusCode_OK) {
        LOG(ERROR) << "Unable to get ValueHolderBuffer";
        return std::nullopt;
    }
    return std::make_optional(valueHolder);
}

// Subscribes to a Data Tunnel publication by name with the specified options, sets a callback
// to handle the notifications and returns the subscription metadata.
std::optional<ASDVGateway_PublicationMetadata_t>
NativeSdvGatewayTestApp::subscribeToPublicationByName(
        const ASDVGateway_SubscribeToPublicationByNameParams_t& params,
        const ASDVGateway_Subscriber_Options_t& options) {
    if (!mClientInitialized) {
        LOG(ERROR) << "Initialized client required. Skipping subscribeToPublicationByName";
        return std::nullopt;
    }

    ASDVGateway_PublicationMetadata_t metadata{};
    StatusWithErrorMsg statusWithErrorMsg;
    ASDVGateway_Client_subscribeToPublicationByName(mClient, &params, &options,
                                                    /*notificationCallback*/ NULL,
                                                    /* notificationCallbackUserData */ nullptr,
                                                    &metadata, &statusWithErrorMsg);

    printStatus("ASDVGateway_Client_subscribeToPublicationByName", statusWithErrorMsg);
    if (statusWithErrorMsg.statusCode != ASDVGateway_StatusCode_OK) {
        return std::nullopt;
    }

    LOG(INFO) << "subscribedTo{ publicationId: " << metadata.publicationId
              << ", messageSizeBytes: " << metadata.messageSizeBytes
              << ", messageCount: " << metadata.messageCount << " }";
    return std::make_optional(metadata);
}

//  Waits for all running threads to stop and releases the SDV Gateway client client.
void NativeSdvGatewayTestApp::shutdown() {
    mIsShutdownRequested = true;

    mConfigurationChangedCondition.notify_all();
    mPendingReadCondition.notify_all();

    if (mConfigurationThread.joinable()) {
        mConfigurationThread.join();
    }
    if (mWriterThread.joinable()) {
        mWriterThread.join();
    }
    if (mReaderThread.joinable()) {
        mReaderThread.join();
    }
    if (mClient != nullptr) {
        StatusWithErrorMsg statusWithErrorMsg;
        ASDVGateway_Client_delete(mClient, &statusWithErrorMsg);
        printStatus("ASDVGateway_Client_delete", statusWithErrorMsg);
        mClient = nullptr;
    }
}

bool NativeSdvGatewayTestApp::isShutdownRequested() {
    return mIsShutdownRequested;
}

void NativeSdvGatewayTestApp::clientNotificationCallback(
        ASDVGateway_ClientNotificationType_t notificationType, void* thiz) {
    LOG(INFO) << "Received ClientNotificationType: " << notificationType;
    static_cast<NativeSdvGatewayTestApp*>(thiz)->notifyConfigurationChanged(notificationType);
}

void NativeSdvGatewayTestApp::registerClientNotificationCallback() {
    if (mClient == nullptr) {
        LOG(ERROR) << "Missing client. Skipping registerClientNotificationCallback";
        return;
    }
    ASDVGateway_Status_t status;
    auto statusCode =
            ASDVGateway_Client_setClientNotificationCallback(mClient, clientNotificationCallback,
                                                             this, &status);
    if (statusCode != ASDVGateway_StatusCode_OK) {
        LOG(ERROR) << "Failed to set client notification callback " << status.errorMessage;
        return;
    }

    LOG(INFO) << "Registered client notification callback";
}

void NativeSdvGatewayTestApp::SubscriptionNotificationCallback(
        const ASDVGateway_SubscriptionNotificationData_t* notification, void* userData) {
    // The SDV Gateway client simply passes back the userData pointer without knowing if the
    // pointer is valid or not. We ensure the pointer is valid by keeping the memory it points
    // to valid while notifications can be fired. The SDV Gateway client is disposed before the
    // the memory it points to is deleted, causing all subscriptions to be unsubscribed and
    // ensuring that this method does not get called anymore.
    SubscriptionNotificationCb* cppCallback =
            reinterpret_cast<SubscriptionNotificationCb*>(userData);
    (*cppCallback)(*notification);
}

void NativeSdvGatewayTestApp::FetchServiceUnitsCallback(
        const ASDVGateway_ServiceUnitDefinition* serviceUnitDefinition, void* userData) {
    // The SDV Gateway client simply passes back the userData pointer without knowing if the
    // pointer is valid or not. We ensure the pointer is valid by keeping the memory it points
    // to valid while notifications can be fired.
    NativeSdvGatewayTestApp* testApp = reinterpret_cast<NativeSdvGatewayTestApp*>(userData);

    ASDVGateway_ServiceUnitIdentifier_t serviceUnitIdentifier;
    ASDVGateway_ServiceUnitDefinition_getServiceUnitIdentifier(testApp->mClient,
                                                               serviceUnitDefinition,
                                                               &serviceUnitIdentifier, nullptr);
    LOG(INFO) << "FetchServiceUnitsCallback for serviceUnitName: "
              << serviceUnitIdentifier.serviceUnitName;
}

void NativeSdvGatewayTestApp::ServiceUnitChangeListenerCallback(
        const ASDVGateway_ServiceUnitChangeEventType eventType,
        const ASDVGateway_ServiceUnitDefinition* serviceUnitDefinition, void* userData) {
    // The SDV Gateway client simply passes back the userData pointer without knowing if the
    // pointer is valid or not. We ensure the pointer is valid by keeping the memory it points
    // to valid while notifications can be fired.
    NativeSdvGatewayTestApp* testApp = reinterpret_cast<NativeSdvGatewayTestApp*>(userData);

    switch (eventType) {
        case ASDVGateway_ServiceUnitChangeEventType_REGISTERED:
            LOG(INFO) << "Received callback for ServiceUnit Registered";
            testApp->subscribeWithServiceUnitDefinition(serviceUnitDefinition);
            break;
        case ASDVGateway_ServiceUnitChangeEventType_UNREGISTERED:
            // TODO: b/384909350 Handle Unregistered event
            LOG(INFO) << "Received callback for ServiceUnit Unregistered";
            break;
        default:
            LOG(ERROR) << "Unknown ServiceUnitChange Event";
            break;
    }
}

void NativeSdvGatewayTestApp::notifyConfigurationChanged(
        ASDVGateway_ClientNotificationType_t notificationType) {
    std::lock_guard lg(mConfigurationChangedMutex);
    mConfigurationClientNotifications.push_back(notificationType);
    mConfigurationChangedCondition.notify_all();
}

void NativeSdvGatewayTestApp::handleConfigurationChanges() {
    LOG(INFO) << "Started handleConfigurationChanges";
    while (!isShutdownRequested()) {
        // Wait for a configuration change that needs to be handled.
        std::deque<ASDVGateway_ClientNotificationType_t> configurationClientNotifications;
        {
            std::unique_lock lk(mConfigurationChangedMutex);
            mConfigurationChangedCondition.wait(lk, [this]() {
                return !mConfigurationClientNotifications.empty() || isShutdownRequested();
            });
            std::swap(configurationClientNotifications, mConfigurationClientNotifications);
        }

        // Handle any pending ClientNotificationType.
        for (auto& configurationClientNotificationType : configurationClientNotifications) {
            switch (configurationClientNotificationType) {
                case ASDVGateway_ClientNotificationType_RootCertsChanged:
                    LOG(INFO) << "handleConfigurationChanges: Root Certs Changed";
                    updateRootCredentials();
                    break;
                case ASDVGateway_ClientNotificationType_RpcAvailabilityChanged:
                    LOG(INFO) << "handleConfigurationChanges: RPC Availability Changed to: "
                              << (ASDVGateway_Client_isRpcAvailable(mClient) ? "available"
                                                                             : "unavailable");
                    startOrStopManagedGrpcServers(
                            /* shouldStart= */
                            ASDVGateway_Client_isProcessBoundToSdvRpcNetworkInterface(mClient));
                    break;
                default:
                    LOG(INFO) << "handleConfigurationChanges: Unexpected "
                              << configurationClientNotificationType << " notification type";
                    break;
            }
        }
    }
    startOrStopManagedGrpcServers(/* shouldStart= */ false);
    LOG(INFO) << "Stopped handleConfigurationChanges";
}

void NativeSdvGatewayTestApp::updateRootCredentials() {
    ASDVGateway_RpcCredentials_t* rpcCredentials = nullptr;
    StatusWithErrorMsg statusWithErrorMsg;
    ASDVGateway_Client_rpcCredentials(mClient, &rpcCredentials, &statusWithErrorMsg);
    printStatus("ASDVGateway_Client_rpcCredentials", statusWithErrorMsg);
    if (statusWithErrorMsg.statusCode != ASDVGateway_StatusCode_OK) {
        return;
    }

    if (rpcCredentials == nullptr) {
        LOG(INFO) << "No RPC credentials found";
        return;
    }

    LOG(INFO) << "Updated RootCerts:  " << rpcCredentials->rootCertsPem;

    mRootCertificateCache->updateTrustStore(rpcCredentials->rootCertsPem);
    ASDVGateway_Client_deleteRpcCredentials(mClient, rpcCredentials);
}

}  // namespace android::sdv::samples::gateway
