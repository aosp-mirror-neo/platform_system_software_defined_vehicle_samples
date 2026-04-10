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

#include "libsdvgatewayclient.h"

#include <android-base/logging.h>
#include <grpcpp/grpcpp.h>
#include <sdv/logging.h>

#include <grpc_tls_credentials_manager.h>

#include <atomic>
#include <deque>
#include <functional>
#include <map>
#include <memory>
#include <string>
#include <thread>
#include <vector>

#include <cluster.grpc.pb.h>
#include <google/protobuf/descriptor.pb.h>

using android::sdv::grpc_tls_credentials::RootCertificateCache;

namespace android::sdv::samples::gateway {

// Callback for receiving notifications for a specific publication.
using SubscriptionNotificationCb =
        std::function<void(const ASDVGateway_SubscriptionNotificationData_t& notification)>;

struct SubscriptionMetadata {
    std::vector<uint8_t> appMetadata;
    ASDVGateway_PublicationMetadata_t pubMetadata;
    std::shared_ptr<SubscriptionNotificationCb> callback;
    std::string unitTypeName;
};

// Native C++ client demonstrating the interactions with the SDV Gateway client using the C API
// (and C++ API for gRPC services).
//
// Creating the SDV Gateway client and initializing the communication with the SDV Gateway must
// occur before trying to publish/subscribe to Data Tunnel publications and before creating or
// connecting to RPC servers.
class NativeSdvGatewayTestApp final {
public:
    NativeSdvGatewayTestApp();
    ~NativeSdvGatewayTestApp();

    // Initializes the communication with the SDV Gateway and also starts the reader thread.
    void initComms(const ASDVGateway_InitCommsParams_t& params);

    // Returns the value of the "x-sdv-fqin" header that must be set when connecting to RPC servers.
    std::string getSdvFqinHeader();

    // Reads the received data from a specific publication.
    void readUsingPublicationIds(std::set<int32_t> publicationIds);

    // Process Data Tunnel message available notification as long as the application is running. The
    // processing is done in a dedicated worker thread and involves repeating the steps:
    //
    // 1. Waits for notifications originating from the SDV Gateway Subscription callback.
    // 2. Calls a helper method to read messages from the Data Tunnel publisher, decodes the
    // protobuf and prints them to the logger.
    void readAndPrintMessages();

    // Fetches the current service units and prints the fetch result.
    void fetchServiceUnitChanges(ASDVGateway_UnitType_t unitType);

    // Registers a callback lister for service unit changes which notifies the application when the
    // state of a service unit changes registered or unregistered.
    void listenForServiceUnitChanges(ASDVGateway_UnitType_t unitType);

    // Creates a gRPC server running the provided service, and registers it with the SDV Gateway.
    // The gRPC server is automatically unregistered and shutdown when the RPC network interface is
    // unavailable, and re-created and re-registered when the network interface becomes available.
    void createManagedGrpcServer(const ASDVGateway_RegisterRpcServerParams_t& params,
                                 std::shared_ptr<grpc::Service> serviceImpl);

    // Finds a specific RPC server, creates and returns the gRPC channel to it.
    std::shared_ptr<grpc::Channel> connectToGrpcServer(
            const ASDVGateway_FindRpcServerByNameParams_t& params);

    // Creates a publication for publishing MirrorPositionAdjust proto messages and starts
    // publishing messages in a thread.
    void createMirrorPositionAdjustPublicationAndPublishMessagesAsync();

    // Creates a Data Tunnel publication and in case of success returns its metadata (that can be
    // used to publish messages).
    std::optional<ASDVGateway_PublicationMetadata_t> createPublication(
            const ASDVGateway_CreatePublicationParamsV2_t& params);

    // Subscribes to a Service Unit using its definition.
    void subscribeWithServiceUnitDefinition(
            const ASDVGateway_ServiceUnitDefinition* serviceUnitDefinition);

    // ApplicationMetadata contains the serialized FileDescriptorProto as a byte array and
    // the size of the byte array. This function fetches the application metadata for a
    // service unit definition and converts it into a byte vector.
    std::optional<std::vector<uint8_t>> getApplicationMetadata(
            const ASDVGateway_ServiceUnitDefinition* serviceUnitDefinition);

    // Subscribes to a Data Tunnel publication by name with the specified options, sets a callback
    // to handle the notifications and returns the subscription metadata.
    std::optional<ASDVGateway_PublicationMetadata_t> subscribeToPublicationByName(
            const ASDVGateway_SubscribeToPublicationByNameParams_t& params,
            const ASDVGateway_Subscriber_Options_t& options);

    //  Waits for all running threads to stop and releases the SDV Gateway client client.
    void shutdown();

private:
    // Holds an instance of a started gRPC server and the port it's listening on.
    struct RpcServerHolder {
        std::unique_ptr<grpc::Server> server;
        int listeningPort{0};
    };

    // Holds the parameters for starting a gRPC server, the underliying service, and the gRPC server
    // instance (if stated).
    struct RpcServerAndServiceHolder {
        ASDVGateway_RegisterRpcServerParams_t registerParams;
        std::vector<uint8_t> valueHolder;
        std::shared_ptr<grpc::Service> service;
        // gRPC server instance, nullptr indicates that the server is not running.
        std::unique_ptr<grpc::Server> server;
    };

    bool isShutdownRequested();
    static void clientNotificationCallback(ASDVGateway_ClientNotificationType_t notificationType,
                                           void* thiz);
    void notifyConfigurationChanged(ASDVGateway_ClientNotificationType_t notificationType);
    void handleConfigurationChanges();
    void registerClientNotificationCallback();

    // Creates a gRPC server running the provided service and return the server and listening port
    // of the server. This RPC server can't be discovered by any applications until it is
    // registered.
    RpcServerHolder createGrpcServer(std::string_view serverUnitName, grpc::Service* serviceImpl);
    // Registers a gRPC server with the SDV Gateway so that it can be discovered by other
    // SDV applications.
    void registerGrpcServer(const ASDVGateway_RegisterRpcServerParams_t& params);
    // Unregisters a gRPC service with the given name.
    void unregisterGrpcServer(std::string_view serviceUnitName);
    // Starts or stops all managed gRPC servers depending on the availability of the RPC network
    // interface.
    void startOrStopManagedGrpcServers(bool shouldStart);

    static void SubscriptionNotificationCallback(
            const ASDVGateway_SubscriptionNotificationData_t* notification, void* userData);
    static void FetchServiceUnitsCallback(
            const ASDVGateway_ServiceUnitDefinition* serviceUnitDefinition, void* userData);
    static void ServiceUnitChangeListenerCallback(
            const ASDVGateway_ServiceUnitChangeEventType eventType,
            const ASDVGateway_ServiceUnitDefinition* serviceUnitDefinition, void* userData);
    void updateRootCredentials();

    bool mClientInitialized = false;
    std::atomic_bool mIsShutdownRequested = false;

    std::string mSdvFqinHeader;
    ASDVGateway_ServiceUnitChangeByTypeListenerHandle* mListenerHandle = nullptr;
    ASDVGateway_Client* mClient = nullptr;

    // Data Tunnel subscribers with reading/processing dispatched to a dedicated thread.
    std::map<int32_t, SubscriptionMetadata> mSubscriptionMetadataStore;
    std::thread mReaderThread;
    std::set<int32_t> mPendingReadPublicationsIds;
    std::mutex mPendingReadPublicationsIdsMutex;
    std::condition_variable mPendingReadCondition;
    // Data Tunnel publish from dedicated thread.
    std::thread mWriterThread;

    // Map of service unit name to RPC servers.
    std::map<std::string, std::unique_ptr<RpcServerAndServiceHolder>> mRpcServers;
    std::mutex mRpcServersMutex;
    std::shared_ptr<RootCertificateCache> mRootCertificateCache;

    // Thread for reacting to configuration changes.
    std::thread mConfigurationThread;
    std::mutex mConfigurationChangedMutex;
    std::condition_variable mConfigurationChangedCondition;
    std::deque<ASDVGateway_ClientNotificationType_t> mConfigurationClientNotifications;
};
}  // namespace android::sdv::samples::gateway
