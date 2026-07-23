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
#include <android-base/stringprintf.h>
#include <binder/ProcessState.h>

#include <algorithm>
#include <charconv>
#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <cstring>
#include <future>
#include <iostream>
#include <limits>
#include <memory>
#include <mutex>
#include <optional>
#include <queue>
#include <random>
#include <string>
#include <string_view>
#include <vector>

#include <sdv/dt_publisher.hpp>
#include <sdv/dt_subscriber.hpp>
#include <sdv/identity.hpp>
#include <sdv/sd_common.hpp>
#include <sdv/sd_listener.hpp>
#include <sdv/sd_registration.hpp>
#include <sdv/sdv_comms.hpp>

using namespace sdv_comms;
using namespace sdv;

namespace {

// Magic bytes that are included into each message. They are used to perform simple
// message validation to make sure that we receive the correct message and not just
// random data.
constexpr uint8_t kMessageHeader[4] = {0xFE, 0xED, 0xC0, 0xDE};

constexpr std::string_view kPackageName = "google.sdv.comms";
constexpr std::string_view kBundleName = "CommsClientApp";

constexpr std::string_view kPingUnitTypeStr = "google.sdv.comms.PingUnitType";
constexpr std::string_view kPongUnitTypeStr = "google.sdv.comms.PongUnitType";

std::string GetRandomSuffix() {
    std::random_device rd;
    std::mt19937 gen(rd());
    std::uniform_int_distribution<uint32_t> distrib(100000, 999999);
    return std::to_string(distrib(gen));
}

sd::UnitType GetPingUnitType() {
    auto res = sd::UnitType::FromString(std::string(kPingUnitTypeStr));
    CHECK(res.has_value()) << "Failed to parse PingUnitType: " << res.error().getMessage();
    return res.value();
}

sd::UnitType GetPongUnitType() {
    auto res = sd::UnitType::FromString(std::string(kPongUnitTypeStr));
    CHECK(res.has_value()) << "Failed to parse PongUnitType: " << res.error().getMessage();
    return res.value();
}

SdvComms& GetSdvCommsOrCrash(const id::ServiceFqin& fqin) {
    sdv::SdvResult<std::reference_wrapper<SdvComms>> res = GetSdvComms(fqin);
    if (!res.has_value()) {
        LOG(FATAL) << "Failed to initialize SdvComms for " << fqin.ToString() << ": "
                   << res.error().toString() << ": " << res.error().getMessage();
    }
    return res.value().get();
}

namespace args {

struct Args {
    uint32_t quantity = 1000;
    uint32_t message_size = 1024;
    std::string topic = "pingpongtopic";
};

bool HasValueArgument(int i, int argc) {
    return i + 1 < argc;
}

Args ParseArgs(int argc, char** argv) {
    Args args;
    for (int i = 2; i < argc; i++) {
        std::string arg = argv[i];
        if (arg == "--quantity" || arg == "-q") {
            if (!HasValueArgument(i, argc)) {
                LOG(FATAL) << "Missing value for --quantity";
            }
            std::string val_str = argv[++i];
            uint32_t val = 0;
            auto [ptr, ec] = std::from_chars(val_str.data(), val_str.data() + val_str.size(), val);
            if (ec != std::errc()) {
                LOG(FATAL) << "Invalid number for --quantity: " << val_str;
            }
            args.quantity = val;
        } else if (arg == "--message_size" || arg == "-m") {
            if (!HasValueArgument(i, argc)) {
                LOG(FATAL) << "Missing value for --message_size";
            }
            std::string val_str = argv[++i];
            uint32_t val = 0;
            auto [ptr, ec] = std::from_chars(val_str.data(), val_str.data() + val_str.size(), val);
            if (ec != std::errc()) {
                LOG(FATAL) << "Invalid number for --message_size: " << val_str;
            }
            // The message size must be at least the header size and 4-byte aligned to avoid
            // alignment related issues.
            if (val < sizeof(kMessageHeader) || val % 4 != 0) {
                LOG(FATAL) << "Message size must be at least " << sizeof(kMessageHeader)
                           << " bytes and divisible by 4. Got: " << val;
            }
            args.message_size = val;
        } else if (arg == "--topic" || arg == "-t") {
            if (!HasValueArgument(i, argc)) {
                LOG(FATAL) << "Missing value for --topic";
            }
            args.topic = argv[++i];
        } else {
            LOG(FATAL) << "Unknown argument: " << arg;
        }
    }
    return args;
}

}  // namespace args

void PrepareMessage(uint8_t* message_bytes, size_t message_len) {
    CHECK(message_len >= sizeof(kMessageHeader) && message_len % 4 == 0);
    std::memcpy(message_bytes, kMessageHeader, sizeof(kMessageHeader));
}

SdvStatus ValidateMessage(const uint8_t* message_bytes, size_t message_len) {
    CHECK(message_len >= sizeof(kMessageHeader) && message_len % 4 == 0);
    if (std::memcmp(message_bytes, kMessageHeader, sizeof(kMessageHeader)) != 0) {
        return SdvStatus(SdvStatusCode::kInternal, "Invalid message header!");
    }
    return SdvStatus(SdvStatusCode::kOk);
}

class BlockingReader {
public:
    explicit BlockingReader(dt::Subscriber& subscriber) : subscriber_(subscriber) {
        subscriber_.SetNotificationHandler(
                [this](std::optional<dt::Subscriber::NotificationType> type) {
                    if (type && *type == dt::Subscriber::NotificationType::DataAvailable) {
                        std::unique_lock<std::mutex> lock(mutex_);
                        data_available_ = true;
                        cv_.notify_one();
                    }
                    return SdvStatusCode::kOk;
                });
    }

    ~BlockingReader() { subscriber_.ClearNotificationHandler(); }

    SdvResult<uint32_t> ReadMessage(void* buffer, uint32_t size) {
        std::unique_lock<std::mutex> lock(mutex_);

        auto avail = subscriber_.AvailableToRead();
        if (!avail.has_value()) {
            return android::base::unexpected(avail.error());
        }

        while (avail.value() == 0) {
            data_available_ = false;
            cv_.wait(lock, [this] { return data_available_; });

            avail = subscriber_.AvailableToRead();
            if (!avail.has_value()) {
                return android::base::unexpected(avail.error());
            }
        }

        return subscriber_.ReadMessages(buffer, size);
    }

private:
    dt::Subscriber& subscriber_;
    std::mutex mutex_;
    std::condition_variable cv_;
    bool data_available_ = false;
};

id::ServiceFqin MakeServiceFqin(std::string_view package_name, std::string_view bundle_name,
                                std::string_view instance_name) {
    std::string fqin_str = "vm-name:" + std::string(package_name) + "." + std::string(bundle_name) +
            "/" + std::string(instance_name);
    auto res = id::ServiceFqin::FromString(fqin_str);
    if (!res.has_value()) {
        LOG(FATAL) << "Failed to parse ServiceFqin from " << fqin_str << ": "
                   << res.error().toString() << ": " << res.error().getMessage();
    }
    return res.value();
}

std::unique_ptr<dt::Publisher> CreatePublisher(SdvComms& sdv_comms, std::string_view unit_name,
                                               const sd::UnitType& unit_type, uint32_t message_size,
                                               std::string_view topic) {
    auto pub_md = sd::PublisherUnitMetadata::Create();
    if (!pub_md.IsValid()) {
        LOG(FATAL) << "Failed to create PublisherUnitMetadata";
    }
    pub_md.SetVersion(1);
    pub_md.SetMessageSize(message_size);
    pub_md.SetMessageCount(2);
    auto topic_status = pub_md.SetTopic(std::string(topic));
    if (!topic_status.isOk()) {
        LOG(FATAL) << "Failed to set topic to " << topic << ": " << topic_status.toString();
    }
    std::cout << "Successfully set topic in PublisherUnitMetadata to: " << pub_md.GetTopic()
              << std::endl;

    auto unit_reg_args = sd::UnitRegistrationArgs::Create();
    if (!unit_reg_args.IsValid()) {
        LOG(FATAL) << "Failed to create UnitRegistrationArgs";
    }
    unit_reg_args.SetServiceUnitName(std::string(unit_name));
    unit_reg_args.SetUnitType(unit_type);
    unit_reg_args.SetPublisherUnitMetadata(pub_md);

    auto pub_res = sdv_comms.CreatePublisher(std::move(unit_reg_args));
    if (!pub_res.has_value()) {
        LOG(FATAL) << "Failed to create publisher: " << pub_res.error().toString() << ": "
                   << pub_res.error().getMessage();
    }
    return std::move(pub_res.value());
}

std::unique_ptr<dt::Subscriber> DiscoverAndSubscribeByTopic(SdvComms& sdv_comms,
                                                            const sd::UnitType& unit_type,
                                                            std::string_view topic) {
    auto promise = std::make_shared<std::promise<sd::ServiceUnitDefinition>>();
    auto future = promise->get_future();

    auto listener_result = sdv_comms.CreateServiceUnitChangeListenerByTopic(
            unit_type, std::string(topic),
            [promise](std::optional<sd::ServiceUnitChangeEvent> event) mutable {
                if (event && event->event_type == sd::ServiceUnitChangeEvent::Type::Registered) {
                    promise->set_value(event->unit_definition);
                }
                return SdvStatusCode::kOk;
            });

    if (!listener_result.has_value()) {
        LOG(FATAL) << "Failed to create ServiceUnitChangeListener: "
                   << listener_result.error().toString() << ": "
                   << listener_result.error().getMessage();
    }

    if (future.wait_for(std::chrono::seconds(30)) != std::future_status::ready) {
        listener_result.value()->Stop();
        LOG(FATAL) << "Timed out waiting for topic registration on: " << topic;
    }

    listener_result.value()->Stop();

    auto sud = future.get();
    dt::Subscriber::CreateOptions options{.fetch_last_message = false};
    auto sub_res = sdv_comms.CreateSubscriber(sud.unit_identifier, options);
    if (!sub_res.has_value()) {
        LOG(FATAL) << "Failed to create subscriber: " << sub_res.error().toString() << ": "
                   << sub_res.error().getMessage();
    }
    return std::move(sub_res.value());
}

std::string DoPingPongClient(const args::Args& args) {
    const std::string suffix = GetRandomSuffix();
    const std::string instance_name = "ping-pong-client-" + suffix;
    auto fqin = MakeServiceFqin(kPackageName, kBundleName, instance_name);
    auto& sdv_comms = GetSdvCommsOrCrash(fqin);

    const std::string client_unit_name = "ping-pong-client-unit-" + suffix;

    auto client_start_time = std::chrono::steady_clock::now();

    auto ping_publisher = CreatePublisher(sdv_comms, client_unit_name, GetPingUnitType(),
                                          args.message_size, args.topic + "-ping");

    auto pong_subscriber =
            DiscoverAndSubscribeByTopic(sdv_comms, GetPongUnitType(), args.topic + "-pong");

    uint64_t total_round_trip_time_usec = 0;
    uint64_t min_round_trip_time_usec = std::numeric_limits<uint64_t>::max();
    uint64_t max_round_trip_time_usec = 0;
    uint32_t messages_processed = 0;

    std::vector<uint8_t> ping_buff(args.message_size);
    std::vector<uint8_t> pong_buff(args.message_size);

    BlockingReader reader(*pong_subscriber);

    uint32_t quantity = args.quantity;
    for (uint32_t counter = 0; counter < quantity; ++counter) {
        PrepareMessage(ping_buff.data(), ping_buff.size());
        auto start_time = std::chrono::steady_clock::now();

        auto write_res = ping_publisher->WriteMessages(ping_buff.data(), ping_buff.size());
        if (!write_res.has_value() || write_res.value() != 1) {
            LOG(FATAL) << "publisher->WriteMessages() failed";
        }

        auto read_res = reader.ReadMessage(pong_buff.data(), pong_buff.size());
        if (!read_res.has_value()) {
            LOG(FATAL) << "reader.ReadMessage() failed: " << read_res.error().toString() << ": "
                       << read_res.error().getMessage();
        }
        if (read_res.value() != 1) {
            LOG(FATAL) << "pong_subscriber returned unexpected count: " << read_res.value();
        }

        uint64_t duration_usec =
                static_cast<uint64_t>(std::chrono::duration_cast<std::chrono::microseconds>(
                                              std::chrono::steady_clock::now() - start_time)
                                              .count());

        auto val_status = ValidateMessage(pong_buff.data(), pong_buff.size());
        if (!val_status.isOk()) {
            LOG(FATAL) << "ValidateMessage failed: " << val_status.toString();
        }

        total_round_trip_time_usec += duration_usec;
        min_round_trip_time_usec = std::min(min_round_trip_time_usec, duration_usec);
        max_round_trip_time_usec = std::max(max_round_trip_time_usec, duration_usec);
        messages_processed++;
    }

    uint64_t total_transmitted_bytes = (uint64_t)messages_processed * args.message_size;
    uint64_t avg_round_trip_time_usec = total_round_trip_time_usec / messages_processed;
    uint32_t total_duration_msec = std::chrono::duration_cast<std::chrono::milliseconds>(
                                           std::chrono::steady_clock::now() - client_start_time)
                                           .count();

    std::string json_result =
            android::base::StringPrintf("{\"total_duration_msec\":%u,"
                                        "\"message_size\":%u,"
                                        "\"messages_processed\":%u,"
                                        "\"min_round_trip_time_usec\":%llu,"
                                        "\"max_round_trip_time_usec\":%llu,"
                                        "\"avg_round_trip_time_usec\":%llu,"
                                        "\"total_round_trip_time_usec\":%llu,"
                                        "\"total_transmitted_bytes\":%llu}",
                                        total_duration_msec, args.message_size, messages_processed,
                                        (unsigned long long)min_round_trip_time_usec,
                                        (unsigned long long)max_round_trip_time_usec,
                                        (unsigned long long)avg_round_trip_time_usec,
                                        (unsigned long long)total_round_trip_time_usec,
                                        (unsigned long long)total_transmitted_bytes);

    return json_result;
}

std::string DoPingPongServer(const args::Args& args) {
    const std::string suffix = GetRandomSuffix();
    const std::string instance_name = "ping-pong-server-" + suffix;
    auto fqin = MakeServiceFqin(kPackageName, kBundleName, instance_name);
    auto& sdv_comms = GetSdvCommsOrCrash(fqin);

    auto server_start_time = std::chrono::steady_clock::now();

    auto ping_subscriber =
            DiscoverAndSubscribeByTopic(sdv_comms, GetPingUnitType(), args.topic + "-ping");

    auto md = ping_subscriber->GetMetadata();
    uint32_t message_size = md.GetMessageSize();
    if (message_size != args.message_size) {
        LOG(FATAL) << "Client message size " << message_size
                   << " does not match server expected message size " << args.message_size;
    }

    const std::string server_unit_name = "ping-pong-server-unit-" + suffix;
    auto pong_publisher = CreatePublisher(sdv_comms, server_unit_name, GetPongUnitType(),
                                          message_size, args.topic + "-pong");

    uint32_t messages_processed = 0;
    std::vector<uint8_t> buffer(message_size);

    BlockingReader reader(*ping_subscriber);

    while (messages_processed < args.quantity) {
        auto read_res = reader.ReadMessage(buffer.data(), buffer.size());
        if (!read_res.has_value()) {
            break;
        }
        if (read_res.value() != 1) {
            LOG(FATAL) << "ping_subscriber returned unexpected count: " << read_res.value();
        }

        auto write_res = pong_publisher->WriteMessages(buffer.data(), buffer.size());
        if (!write_res.has_value() || write_res.value() != 1) {
            LOG(FATAL) << "pong_publisher->WriteMessages() failed";
        }

        messages_processed++;
    }

    uint32_t total_duration_msec = std::chrono::duration_cast<std::chrono::milliseconds>(
                                           std::chrono::steady_clock::now() - server_start_time)
                                           .count();

    std::string json_result = android::base::StringPrintf("{\"total_duration_msec\":%u,"
                                                          "\"messages_processed\":%u}",
                                                          total_duration_msec, messages_processed);

    return json_result;
}

}  // namespace

int main(int argc, char** argv) {
    android::ProcessState::self()->startThreadPool();
    if (argc < 2) {
        std::cerr << "Usage: sdv_comms_client_cpp [client|server] [args...]" << std::endl;
        return 1;
    }

    std::string mode = argv[1];
    auto args = args::ParseArgs(argc, argv);
    if (mode == "client") {
        auto result = DoPingPongClient(args);
        std::cout << "{\"Status\":\"Ok\",\"Result\":" << result << "}" << std::endl;
    } else if (mode == "server") {
        auto result = DoPingPongServer(args);
        std::cout << "{\"Status\":\"Ok\",\"Result\":" << result << "}" << std::endl;
    } else {
        std::cerr << "Unknown mode: " << mode << std::endl;
        return 1;
    }

    return 0;
}
