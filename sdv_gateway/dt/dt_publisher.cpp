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

#include <string>
#include <thread>

#include <google/protobuf/descriptor.pb.h>
#include <mirror.pb.h>
#include <sdv/dt_publisher.hpp>
#include <sdv/dt_subscriber.hpp>
#include <sdv/identity.hpp>
#include <sdv/sd_common.hpp>
#include <sdv/sd_registration.hpp>
#include <sdv/sdv_comms.hpp>
#include <tire.pb.h>

using namespace sdv_comms;
using namespace google::protobuf::util;

using ArrayOutputStream = google::protobuf::io::ArrayOutputStream;
using CodedOutputStream = google::protobuf::io::CodedOutputStream;
using google::protobuf::Message;

namespace android::sdv::samples::tire::publisher {
namespace {

static const char kFqinStr[] = "vm-cdc:android.sdv.samples.gateway.DtPublisher/default";
static const char kMirrorUnitTypeStr[] =
        "android.sdv.samples.gateway.DtPublisher#MirrorPositionAdjust";
static const char kTireUnitTypeStr[] = "android.sdv.samples.gateway.DtPublisher#TirePressure";
static const char kMirrorUnitNameStr[] = "mirror";
static const char kTireUnitNameStr[] = "tire";
static const uint32_t kPubVersionNum = 12;
static const uint32_t kPubMessageSize = 64;
static const uint32_t kPubMessageCount = 16;
}  // namespace

static auto CreateSamplePublisher(SdvComms& sdvComms, std::string unitTypeStr, std::string unitName,
                                  std::string serializedDescriptor) {
    // Unit type for new publisher.
    auto unitType = sd::UnitType::FromString(unitTypeStr);
    CHECK(unitType.has_value());

    // Metadata for new publisher.
    auto publisherMetadata = sd::PublisherUnitMetadata::Create();
    CHECK(publisherMetadata.IsValid());
    CHECK(publisherMetadata.SetVersion(kPubVersionNum).isOk());
    CHECK(publisherMetadata.SetMessageSize(kPubMessageSize).isOk());
    CHECK(publisherMetadata.SetMessageCount(kPubMessageCount).isOk());

    // Set up Unit Registration Args required by Publisher::Create
    auto unitRegArgs = sd::UnitRegistrationArgs::Create();
    CHECK(unitRegArgs.SetUnitName(unitName).isOk());
    CHECK(unitRegArgs.SetUnitType(unitType.value()).isOk());
    CHECK(unitRegArgs.SetPublisherUnitMetadata(publisherMetadata).isOk());
    CHECK(unitRegArgs
                  .SetApplicationMetadata(reinterpret_cast<const uint8_t*>(
                                                  serializedDescriptor.data()),
                                          serializedDescriptor.size())
                  .isOk());

    // Note unitRegArgs ownership passed to Publisher
    auto pubResult = sdvComms.CreatePublisher(std::move(unitRegArgs));
    CHECK(pubResult.has_value());

    // Build unitIdentifier for the publisher so we can return that as well
    auto serviceId = sdvComms.GetSelfIdentity();
    CHECK(serviceId.has_value());
    auto unitIdentifier = id::UnitIdentifier::Create(serviceId.value(), unitName);
    CHECK(unitIdentifier.has_value());

    return std::make_pair(std::move(pubResult.value()), unitIdentifier.value());
}

void serializeAndPublishMessage(std::unique_ptr<Message> message, dt::Publisher* publisher) {
    const auto payloadSize = message->ByteSizeLong() + 1;
    std::vector<int8_t> serializedMessage(kPubMessageSize);
    ArrayOutputStream array_os = ArrayOutputStream(&serializedMessage[0], payloadSize);
    auto codedOutputStream = CodedOutputStream(&array_os);

    SerializeDelimitedToCodedStream(*message, &codedOutputStream);

    // Publish the message
    SdvResult<uint32_t> writeResult =
            publisher->WriteMessages(serializedMessage.data(), kPubMessageSize);
    if (writeResult) {
        LOG(INFO) << "Wrote a message of size " << serializedMessage.size();
        std::string messageString;
        google::protobuf::TextFormat::PrintToString(*message, &messageString);
        LOG(INFO) << "Published message: " << messageString;
    } else {
        LOG(ERROR) << "Something went wrong while publishing message.";
    }
}

std::string getSerializedDescriptorProto(const google::protobuf::Descriptor* descriptor) {
    google::protobuf::FileDescriptorProto fileDescriptorProto;
    std::string serializedDescriptorString;
    descriptor->file()->CopyTo(&fileDescriptorProto);
    if (!fileDescriptorProto.SerializeToString(&serializedDescriptorString)) {
        LOG(ERROR) << "Unable to serialize file descriptor proto";
    }
    return serializedDescriptorString;
}

}  // namespace android::sdv::samples::tire::publisher

int main(int /* argc */, char** /* argv */) {
    using namespace android::sdv::samples::tire::publisher;

    const auto fqinResult = id::ServiceFqin::FromString(kFqinStr);
    CHECK(fqinResult.has_value());
    auto sdvCommsResult = GetSdvComms(fqinResult.value());
    CHECK(sdvCommsResult.has_value());
    SdvComms& sdvComms = sdvCommsResult.value();

    LOG(INFO) << "Creating TirePressure Publisher";

    std::string serializedTireFileDescriptorProto = getSerializedDescriptorProto(
            com::android::sdv::samples::gateway::TirePressure::descriptor());
    auto [tirePublisher, tirePubUnitId] =
            CreateSamplePublisher(sdvComms, kTireUnitTypeStr, kTireUnitNameStr,
                                  serializedTireFileDescriptorProto);
    LOG(INFO) << "TirePressure Publisher created!";

    LOG(INFO) << "Creating MirrorPositionAdjust Publisher";
    std::string serializedMirrorFileDescriptorProto = getSerializedDescriptorProto(
            com::android::sdv::samples::gateway::MirrorPositionAdjust::descriptor());
    auto [mirrorPublisher, mirrorPubUnitId] =
            CreateSamplePublisher(sdvComms, kMirrorUnitTypeStr, kMirrorUnitNameStr,
                                  serializedMirrorFileDescriptorProto);
    LOG(INFO) << "MirrorPositionAdjust Publisher created!";

    uint32_t pressureValue = 32;
    // Seed the random number generator
    std::srand(std::time(0));

    // Forever loop to keep publishing messages to the queue when the test service is running
    while (true) {
        // Publish tire pressure info
        auto tireProto = std::make_unique<com::android::sdv::samples::gateway::TirePressure>(
                com::android::sdv::samples::gateway::TirePressure());
        // Generate a random number between 30 and 50 (inclusive)
        // Explanation of the calculation:
        // - std::rand() % 21:  Produces a random number between 0 and 20.
        // - 30 + ... : Adds 30 to shift the range to 30-50.
        pressureValue = 30 + (std::rand() % 21);

        tireProto->set_pressure(pressureValue);
        if (pressureValue % 2 == 0) {
            tireProto->set_location(
                    com::android::sdv::samples::gateway::TirePressure_Location_FRONT_LEFT);
        } else {
            tireProto->set_location(
                    com::android::sdv::samples::gateway::TirePressure_Location_FRONT_RIGHT);
        }
        serializeAndPublishMessage(std::move(tireProto), tirePublisher.get());

        std::this_thread::sleep_for(std::chrono::seconds(3));

        // Publish mirror position adjust info
        auto mirrorProto =
                std::make_unique<com::android::sdv::samples::gateway::MirrorPositionAdjust>(
                        com::android::sdv::samples::gateway::MirrorPositionAdjust());
        mirrorProto->set_axis(
                com::android::sdv::samples::gateway::MirrorPositionAdjust_Axis_AXIS_X);
        const float randomIntensity = (float)(rand()) / (float)(RAND_MAX);
        mirrorProto->set_intensity(randomIntensity);
        serializeAndPublishMessage(std::move(mirrorProto), mirrorPublisher.get());

        std::this_thread::sleep_for(std::chrono::seconds(3));
    }
    return EXIT_SUCCESS;
}
