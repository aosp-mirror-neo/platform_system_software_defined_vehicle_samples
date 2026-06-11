// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

#include <android-base/logging.h>

#include <chrono>
#include <cstdint>
#include <cstring>
#include <future>
#include <iostream>
#include <optional>
#include <thread>

#include <sdv/context.hpp>
#include <sdv/dt_publisher.hpp>
#include <sdv/dt_subscriber.hpp>
#include <sdv/identity.hpp>
#include <sdv/sd_common.hpp>
#include <sdv/sd_registration.hpp>

static const char kFqinStr[] = "vm-cdc:com.android.sdv.samples.Sample/default";
static const char kUnitTypeStr[] = "com.android.sdv.samples.SampleBundle1#HelloWorldTopic";
static const char kUnitNameStr[] = "testpub";
static const uint32_t kPubVersionNum = 12;
static const uint32_t kPubMessageSize = 128;
static const uint32_t kPubMessageCount = 16;

using namespace sdv_comms;

struct SingleMessage {
    uint8_t data[kPubMessageSize];

    SingleMessage() { memset(data, 0, sizeof(data)); }
};

void PopulateSampleMessage(SingleMessage* buf) {
    for (uint8_t i = 0; i < sizeof(*buf); i++) {
        buf->data[i] = i % 256;
    }
}

using OptionalMessage = std::optional<SingleMessage>;

static auto CreateSamplePublisher(const ctx::Context& context) {
    // Unit type for new publisher.
    auto unit_type = sd::UnitType::FromString(kUnitTypeStr);
    CHECK(unit_type.has_value());

    // Metadata for new publisher.
    auto pub_md = sd::PublisherUnitMetadata::Create();
    CHECK(pub_md.IsValid());
    CHECK(pub_md.SetVersion(kPubVersionNum).isOk());
    CHECK(pub_md.SetMessageSize(kPubMessageSize).isOk());
    CHECK(pub_md.SetMessageCount(kPubMessageCount).isOk());

    // Set up Unit Registration Args required by Publisher::Create
    auto unit_reg_args = sd::UnitRegistrationArgs::Create();
    CHECK(unit_reg_args.SetUnitName(kUnitNameStr).isOk());
    CHECK(unit_reg_args.SetUnitType(unit_type.value()).isOk());
    CHECK(unit_reg_args.SetPublisherUnitMetadata(pub_md).isOk());

    // Note unit_reg_args ownership passed to Publisher.
    auto pub_result = dt::Publisher::Create(context, std::move(unit_reg_args));
    CHECK(pub_result.has_value());

    // Build unit_id for the publisher so we can return that as well.
    auto service_id = context.GetSelfIdentity();
    CHECK(service_id.has_value());
    auto unit_id = id::UnitIdentifier::Create(service_id.value(), kUnitNameStr);
    CHECK(unit_id.has_value());

    return std::make_pair(std::move(pub_result.value()), unit_id.value());
}

// Returns a pair with the polling thread and a future for the result of the read.
auto SetupReadByPollingThread(dt::Subscriber& sub) {
    auto poll_promise = std::promise<OptionalMessage>();
    auto poll_future = poll_promise.get_future();
    auto poll_thread = std::thread([&sub, poll_promise = std::move(poll_promise)]() mutable {
        while (true) {
            auto avail_result = sub.AvailableToRead();
            if (!avail_result.has_value()) {
                return poll_promise.set_value(std::nullopt);
            }
            if (avail_result.value() > 0) {
                break;
            }
            std::this_thread::sleep_for(std::chrono::milliseconds(100));
        }
        SingleMessage buffer;
        auto read_result = sub.ReadMessages(&buffer.data, sizeof(buffer.data));
        if (!read_result.has_value() || read_result.value() != 1) {
            poll_promise.set_value(std::nullopt);
        } else {
            poll_promise.set_value(buffer);
        }
    });

    return std::make_pair(std::move(poll_thread), std::move(poll_future));
}

std::future<OptionalMessage> SetupReadOnNotifyHandler(dt::Subscriber& sub) {
    // Wrap promise in shared_ptr for copyability, required by std::function.
    auto notify_promise = std::make_shared<std::promise<OptionalMessage>>();
    sub.SetNotificationHandler(
            [&sub, notify_promise](std::optional<dt::Subscriber::NotificationType> notice) {
                if (!notice || *notice != dt::Subscriber::NotificationType::DataAvailable) {
                    notify_promise->set_value(std::nullopt);
                    return sdv::SdvStatusCode::kOk;
                }
                // Construct the destination buffer
                SingleMessage read_buffer;
                auto read_result = sub.ReadMessages(&read_buffer.data, sizeof(read_buffer.data));
                if (!read_result.has_value() || (read_result.value() != 1)) {
                    // Write empty result on bad read.
                    notify_promise->set_value(std::nullopt);
                } else {
                    notify_promise->set_value(read_buffer);
                }
                return sdv::SdvStatusCode::kOk;
            });

    return notify_promise->get_future();
}

int main(int /* argc */, char** /* argv */) {
    // Create a test context.
    auto fqin_result = id::ServiceFqin::FromString(kFqinStr);
    CHECK(fqin_result.has_value());
    auto context_result = ctx::Context::Create(fqin_result.value());
    CHECK(context_result.has_value());
    auto context = context_result.value();
    CHECK(context.IsValid());

    std::cout << "Creating sample Publisher";
    auto [publisher, pub_unit_id] = CreateSamplePublisher(context);

    // Common options for subscribers.
    auto sub_create_options = dt::Subscriber::CreateOptions{.fetch_last_message = false};

    std::cout << "Creating Subscriber and starting thread to poll for messages.";
    auto sub_polling = dt::Subscriber::Create(context, pub_unit_id, sub_create_options);
    CHECK(sub_polling.has_value());
    auto [poll_thread, poll_future] = SetupReadByPollingThread(sub_polling.value());

    std::cout << "Creating Subscriber with notification handler for event-driven reads.";
    auto sub_notified = dt::Subscriber::Create(context, pub_unit_id, sub_create_options);
    CHECK(sub_notified.has_value());
    auto notify_future = SetupReadOnNotifyHandler(sub_notified.value());

    // Set up a separate thread to wait a while then write to the publisher.
    std::cout << "Starting thread to sleep 10s then write a message to the Publisher";
    SingleMessage write_buffer;
    PopulateSampleMessage(&write_buffer);
    SdvResult<uint32_t> write_result;
    auto pub_thread = std::thread([&]() {
        std::this_thread::sleep_for(std::chrono::seconds(10));
        write_result = publisher.WriteMessages(&write_buffer.data, sizeof(write_buffer.data));
    });

    // Calculate deadline by which reads should have completed
    auto deadline = std::chrono::system_clock::now() + std::chrono::seconds(11);

    std::cout << "Waiting for polling read to complete...";
    CHECK(poll_future.wait_until(deadline) == std::future_status::ready);
    std::cout << "Waiting  for notification-driven read to complete...";
    CHECK(notify_future.wait_until(deadline) == std::future_status::ready);

    std::cout << "Checking poll read result.";
    auto poll_result = poll_future.get();
    CHECK((bool)poll_result);
    CHECK(memcmp(poll_result->data, write_buffer.data, sizeof(write_buffer.data)) == 0);

    std::cout << "Checking notified read result.";
    auto notify_result = notify_future.get();
    CHECK((bool)notify_result);
    CHECK(memcmp(notify_result->data, write_buffer.data, sizeof(write_buffer.data)) == 0);

    std::cout << "Joining write thread...";
    pub_thread.join();
    std::cout << "Joining poll thread...";
    poll_thread.join();
}
