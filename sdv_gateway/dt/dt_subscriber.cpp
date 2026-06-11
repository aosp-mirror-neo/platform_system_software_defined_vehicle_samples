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
#include "google/protobuf/util/delimited_message_util.h"

#include <android-base/logging.h>
#include <google/protobuf/text_format.h>
#include <sdv/ctx.h>
#include <sdv/unit_discovery.h>

#include <iostream>
#include <memory>
#include <thread>

#include <mirror.pb.h>
#include <sdv/context.hpp>
#include <sdv/dt_publisher.hpp>
#include <sdv/dt_subscriber.hpp>
#include <sdv/identity.hpp>
#include <sdv/sd_common.hpp>
#include <sdv/sd_registration.hpp>
#include <sdv/sdv_comms.hpp>
#include <tire.pb.h>

using namespace sdv_comms;
using namespace google::protobuf::util;
using ArrayInputStream = google::protobuf::io::ArrayInputStream;
using CodedInputStream = google::protobuf::io::CodedInputStream;

namespace android::sdv::samples::tire::subscriber {
namespace {

static const char kFqinStr[] = "vm-cdc:com.android.sdv.samples.gateway.DtSubscriber/default";
static const std::string kMirrorPublicationName =
        "com.android.sdv.samples.libsdvgateway.MirrorPositionAdjust";
static const std::string kTirePublicationName =
        "com.android.sdv.samples.libsdvgateway.TirePressure";
static const char kMirrorUnitTypeStr[] =
        "com.android.sdv.samples.gateway.DtPublisher#MirrorPositionAdjust";
static const char kTireUnitTypeStr[] = "com.android.sdv.samples.gateway.DtPublisher#TirePressure";
}  // namespace

// TODO(b/515461422): Update this method to take an SdvComms reference instead of Context once
// the rest of this sample is using SdvComms and Context is no longer part of the public interface.
static auto getServiceUnitDefinitionsForUnitType(const ctx::Context& context,
                                                 std::string unitTypeStr) {
    auto sdvComms = CreateSdvComms(context);

    auto unitType = sd::UnitType::FromString(unitTypeStr);
    SdvResult<std::vector<sdv_comms::sd::ServiceUnitDefinition>> serviceUnitDefinitionsResult =
            sdvComms->ListUnitsByType(unitType.value());
    std::vector<sdv_comms::sd::ServiceUnitDefinition> serviceUnitDefinitions =
            serviceUnitDefinitionsResult.value();
    LOG(INFO) << "Found the definitions for " << unitType.value().unit_type_name() << " "
              << serviceUnitDefinitions.size();

    return serviceUnitDefinitions;
}

template <typename T>
static void printMessage(const std::string publicationName, std::vector<std::byte> message,
                         size_t payloadSize) {
    ArrayInputStream arrayInputStream(&message[0], payloadSize);
    CodedInputStream codedInputStream(&arrayInputStream);
    T deserializedMessage;
    if (!ParseDelimitedFromCodedStream(&deserializedMessage, &codedInputStream,
                                       /*clean_eof=*/nullptr)) {
        LOG(INFO) << "Failed to deserialize message";
    }
    std::string messageString;
    google::protobuf::TextFormat::PrintToString(deserializedMessage, &messageString);
    LOG(INFO) << "Message for publication name: " << publicationName
              << " read from data tunnel: " << messageString;
}

static void AddTirePressureMessageNotificationHandler(std::shared_ptr<dt::Subscriber> subscriber,
                                                      int messageSize) {
    subscriber->SetNotificationHandler([subscriber,
                                        messageSize](std::optional<dt::Subscriber::NotificationType>
                                                             notice) {
        if (!notice || *notice != dt::Subscriber::NotificationType::DataAvailable) {
            LOG(INFO) << "There is no data available :(";
            return ::sdv::SdvStatusCode::kAborted;
        }

        std::vector<std::byte> serializedMessage;
        serializedMessage.resize(messageSize);
        const auto readResult = subscriber->ReadMessages(serializedMessage.data(), messageSize);
        if (!readResult.has_value() || (readResult.value() != 1)) {
            // Write empty result on bad read.
            LOG(INFO) << "Bad read just happened for TirePressure";
        } else {
            printMessage<com::android::sdv::samples::gateway::TirePressure>(kTirePublicationName,
                                                                            serializedMessage,
                                                                            messageSize);
        }
        return ::sdv::SdvStatusCode::kOk;
    });
}

static void AddMirrorAdjustMessageNotificationHandler(std::shared_ptr<dt::Subscriber> subscriber,
                                                      int messageSize) {
    subscriber->SetNotificationHandler(
            [subscriber, messageSize](std::optional<dt::Subscriber::NotificationType> notice) {
                if (!notice || *notice != dt::Subscriber::NotificationType::DataAvailable) {
                    LOG(INFO) << "There is no data available :(";
                    return ::sdv::SdvStatusCode::kAborted;
                }

                std::vector<std::byte> serializedMessage;
                serializedMessage.resize(messageSize);
                const auto readResult =
                        subscriber->ReadMessages(serializedMessage.data(), messageSize);
                if (!readResult.has_value() || (readResult.value() != 1)) {
                    // Write empty result on bad read.
                    LOG(INFO) << "Bad read just happened for MirrorPositionAdjust";
                } else {
                    printMessage<com::android::sdv::samples::gateway::
                                         MirrorPositionAdjust>(kMirrorPublicationName,
                                                               serializedMessage, messageSize);
                }
                return ::sdv::SdvStatusCode::kOk;
            });
}

}  // namespace android::sdv::samples::tire::subscriber

int main(int /* argc */, char** /* argv */) {
    using namespace android::sdv::samples::tire::subscriber;

    // Create a test context
    const auto fqinResult = id::ServiceFqin::FromString(kFqinStr);
    CHECK(fqinResult.has_value());
    const ctx::Context context = ctx::Context::Create(fqinResult.value()).value();
    CHECK(context.IsValid());

    // Get service unit definitions for TirePressure unit type
    auto tireServiceUnitDefinitions =
            getServiceUnitDefinitionsForUnitType(context, kTireUnitTypeStr);
    if (tireServiceUnitDefinitions.empty()) {
        LOG(ERROR) << "Couldn't find any services to connect to for TirePressure.";
    }
    // Subscribe to TirePressure publication
    for (int i = 0; i < tireServiceUnitDefinitions.size(); ++i) {
        auto subCreateOptions = dt::Subscriber::CreateOptions{.fetch_last_message = false};
        auto serviceUnitDefinition = tireServiceUnitDefinitions[i];
        auto unitIdentifier = serviceUnitDefinition.unit_identifier;
        auto metadata =
                std::get<sdv_comms::sd::PublisherUnitMetadata>(serviceUnitDefinition.unit_metadata);

        auto subNotified = dt::Subscriber::Create(context, unitIdentifier, subCreateOptions);
        auto tireSubscriber = std::make_shared<dt::Subscriber>(std::move(subNotified.value()));

        // Read TirePressure message
        AddTirePressureMessageNotificationHandler(tireSubscriber, metadata.GetMessageSize());
    }

    // Get service unit definitions for MirrorPositionAdjust unit type
    auto mirrorServiceUnitDefinitions =
            getServiceUnitDefinitionsForUnitType(context, kMirrorUnitTypeStr);
    if (mirrorServiceUnitDefinitions.empty()) {
        LOG(ERROR) << "Couldn't find any services to connect to for MirrorPositionAdjust.";
    }

    // Subscribe to MirrorPositionAdjust publication
    for (int i = 0; i < mirrorServiceUnitDefinitions.size(); ++i) {
        auto subCreateOptions = dt::Subscriber::CreateOptions{.fetch_last_message = false};
        auto serviceUnitDefinition = mirrorServiceUnitDefinitions[i];
        auto unitIdentifier = serviceUnitDefinition.unit_identifier;
        auto metadata =
                std::get<sdv_comms::sd::PublisherUnitMetadata>(serviceUnitDefinition.unit_metadata);

        auto subNotified = dt::Subscriber::Create(context, unitIdentifier, subCreateOptions);
        auto mirrorSubscribers = std::make_shared<dt::Subscriber>(std::move(subNotified.value()));

        // Read MirrorPositionAdjust message
        AddMirrorAdjustMessageNotificationHandler(mirrorSubscribers, metadata.GetMessageSize());
    }

    // Sleep indefinitely to keep the subscriber alive.
    // This allows them to continue receiving notifications, reading messages
    while (true) {
        std::this_thread::sleep_for(std::chrono::seconds(2));
    }

    return EXIT_SUCCESS;
}
