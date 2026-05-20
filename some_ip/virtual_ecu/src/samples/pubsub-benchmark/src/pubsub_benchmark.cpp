// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

#include "pubsub_benchmark.h"

#include "group_message_benchmark.h"
#include "simulated_distribution_benchmark.h"
#include "vsomeip_ids.h" // SOME/IP Service/Event/Method IDs
#include "vsomeip_log.h" // LOG_I, LOG_E macros
#include "vsomeip_virtual_ecu.h"

#include <netinet/in.h> // ntohl

#include <atomic>  // std::atomic_bool methods
#include <chrono>  // std::chrono::milliseconds
#include <cstdint> // uint*_t, int*_t types
#include <cstring> // memcpy
#include <map>     // For std::map
#include <memory>  // std::shared_ptr, std::make_shared
#include <random>  // std::mt19937, std::discrete_distribution
#include <thread>
#include <vector>

#include <vsomeip/vsomeip.hpp> // vsomeip core types (runtime, app, message, etc.)

// These will be used for the inflow test, not needed for now
constexpr vsomeip::service_t sdvServiceId = 0x0010;
constexpr vsomeip::instance_t sdvInstanceId = 0x0001;

constexpr vsomeip::method_t simpleOutflowMethodId = 5000;
constexpr vsomeip::method_t adasOutflowMethodId = 5001;
constexpr vsomeip::method_t simulatedDistributionOutflowMethodId = 5002;
constexpr vsomeip::method_t groupMessageOutflowMethodId = 5003;
constexpr vsomeip::method_t inflowMethodId = 6000;
constexpr vsomeip::method_t stopMethodId = 7000;

constexpr vsomeip::event_t kInflowEvent = 10;
constexpr vsomeip::eventgroup_t kInflowEventGroup = 0x432;

namespace virtual_ecu {

PubSubBenchmarkService::PubSubBenchmarkService()
    : AbstractService(SomeIpIdentifier{.serviceId = PUBSUB_BENCH_SERVICE_ID,
                                       .instanceId = PUBSUB_BENCH_INSTANCE_ID,
                                       .major = 1,
                                       .minor = 0}),
      stop(false), outflow_test_in_progress(false),
      inflow_test_in_progress(false), simulated_outflow_test_in_progress(false),
      group_message_benchmark_in_progress(false) {}

PubSubBenchmarkService::~PubSubBenchmarkService() {}

void PubSubBenchmarkService::onVsomeipAvailabilityChange(
    std::shared_ptr<vsomeip::runtime>, std::shared_ptr<vsomeip::application>,
    vsomeip::service_t service, vsomeip::instance_t instance,
    bool is_available) {
  if (service == sdvServiceId && instance == sdvInstanceId) {
    if (is_available) {
      LOG_I("SDV Counterpart is now online!");
    } else {
      LOG_I("SDV Counterpart is now offline!");
    }
  }
}

void PubSubBenchmarkService::onVsomeipMessage(
    std::shared_ptr<vsomeip::runtime>, std::shared_ptr<vsomeip::application>,
    const std::shared_ptr<vsomeip::message> &) {
  LOG_I("Received Message!");
}

void PubSubBenchmarkService::onVsomeipRequest(
    std::shared_ptr<vsomeip::runtime> runtime,
    std::shared_ptr<vsomeip::application> app,
    const std::shared_ptr<vsomeip::message> &msg) {
  auto methodId = msg->get_method();

  LOG_I("Received request for method ID: %u", methodId);

  switch (methodId) {
  case simpleOutflowMethodId:
  case adasOutflowMethodId:
    handleOutflowRequest(runtime, app, msg);
    break;
  case simulatedDistributionOutflowMethodId:
    handleSimulatedDistributionOutflowRequest(runtime, app, msg);
    break;
  case groupMessageOutflowMethodId:
    handleGroupMessageBenchmarkRequest(runtime, app, msg);
    break;
  case inflowMethodId:
    handleInflowRequest(runtime, app, msg);
    break;
  case stopMethodId:
    handleStopRequest(runtime, app, msg);
    break;
  default:
    LOG_E("Received request for unknown method ID: %u", methodId);
    break;
  }
}

void PubSubBenchmarkService::sendResponseOk(
    std::shared_ptr<vsomeip::runtime> runtime,
    std::shared_ptr<vsomeip::application> app,
    const std::shared_ptr<vsomeip::message> &msg) {
  std::shared_ptr<vsomeip::message> resp = runtime->create_response(msg);
  std::shared_ptr<vsomeip::payload> resp_pl = runtime->create_payload();
  std::vector<vsomeip::byte_t> response_payload;
  resp_pl->set_data(response_payload);
  resp->set_payload(resp_pl);
  app->send(resp);
}

OutflowTestParams
PubSubBenchmarkService::parseOutflowParams(const vsomeip::payload &payload) {
  OutflowTestParams params;
  const vsomeip::byte_t *data = payload.get_data();
  vsomeip::length_t len = payload.get_length();

  if (len < 12) {
    LOG_E("Received outflow request with insufficient payload size: %u", len);
    return params;
  }

  memcpy(&params.interval_ms, data, 4);
  params.interval_ms = ntohl(params.interval_ms);

  memcpy(&params.num_bursts, &data[4], 4);
  params.num_bursts = ntohl(params.num_bursts);

  memcpy(&params.msg_per_burst, &data[8], 4);
  params.msg_per_burst = ntohl(params.msg_per_burst);

  // Copy the rest of the payload
  if (len > 12) {
    params.outflow_payload.insert(params.outflow_payload.begin(), &data[12],
                                  &data[len]);
  }

  return params;
}

void PubSubBenchmarkService::handleOutflowRequest(
    std::shared_ptr<vsomeip::runtime> runtime,
    std::shared_ptr<vsomeip::application> app,
    const std::shared_ptr<vsomeip::message> &msg) {
  auto payload = msg->get_payload();
  if (!payload) {
    LOG_E("Received outflow request with no payload.");
    // Consider sending an error response
    sendResponseOk(runtime, app, msg); // Sending OK for consistency for now
    return;
  }

  OutflowTestParams params = parseOutflowParams(*payload);

  LOG_I("Received request to start outflow test with interval %u ms for %u "
        "bursts and %u "
        "messages per burst, with payload size %zu",
        params.interval_ms, params.num_bursts, params.msg_per_burst,
        params.outflow_payload.size());

  if (outflow_test_in_progress.load()) {
    LOG_E("Outflow test already in progress, ignoring request");
    // Consider sending an error response
    sendResponseOk(runtime, app, msg); // Sending OK for consistency for now
    return;
  }
  sendResponseOk(runtime, app, msg); // Send response before starting thread

  stop.store(false);
  outflow_test_in_progress.store(true);

  std::thread outflow_thread(&PubSubBenchmarkService::start_outflow_test, this,
                             runtime, app, params.interval_ms,
                             params.num_bursts, params.msg_per_burst,
                             msg->get_method(), params.outflow_payload);
  outflow_thread.detach();
}

void PubSubBenchmarkService::handleInflowRequest(
    std::shared_ptr<vsomeip::runtime> runtime,
    std::shared_ptr<vsomeip::application> app,
    const std::shared_ptr<vsomeip::message> &msg) {
  SomeIpIdentifier publishingService{.serviceId = sdvServiceId,
                                     .instanceId = sdvInstanceId,
                                     .major = 1,
                                     .minor = 0};
  if (!inflow_test_in_progress.load()) {
    LOG_I("Starting inflow test: Subscribing to service %04x:%04x event %u "
          "group %u",
          publishingService.serviceId, publishingService.instanceId,
          kInflowEvent, kInflowEventGroup);
    inflow_test_in_progress.store(true);
    subscribe(app, publishingService, kInflowEventGroup, kInflowEvent);
  } else {
    LOG_I("Inflow test already in progress, ignoring request");
  }
  sendResponseOk(runtime, app, msg);
}

void PubSubBenchmarkService::handleStopRequest(
    std::shared_ptr<vsomeip::runtime> runtime,
    std::shared_ptr<vsomeip::application> app,
    const std::shared_ptr<vsomeip::message> &msg) {
  LOG_I("Received stop request.");
  stop.store(true);

  if (outflow_test_in_progress.load()) {
    LOG_I("Stopping outflow test.");
    outflow_test_in_progress.store(false);
  }

  if (simulated_outflow_test_in_progress.load()) {
    LOG_I("Stopping simulated distribution outflow test.");
    // The running thread will check 'stop' and exit.
    // Setting simulated_outflow_test_in_progress to false is done by the thread
    // itself upon exit.
  }

  if (inflow_test_in_progress.load()) {
    LOG_I("Stopping inflow test: Unsubscribing.");
    SomeIpIdentifier publishingService{.serviceId = sdvServiceId,
                                       .instanceId = sdvInstanceId,
                                       .major = 1,
                                       .minor = 0};
    unsubscribe(app, publishingService, kInflowEventGroup);
    inflow_test_in_progress.store(false);
  }

  sendResponseOk(runtime, app, msg);
}

std::vector<SomeIpIdentifier>
PubSubBenchmarkService::getRequestedServices() const {
  SomeIpIdentifier service;
  service.serviceId = sdvServiceId;
  service.instanceId = sdvInstanceId;
  service.major = 1;
  service.minor = 0;
  return {service};
}

void PubSubBenchmarkService::start_outflow_test(
    std::shared_ptr<vsomeip::runtime> runtime,
    std::shared_ptr<vsomeip::application> app, uint32_t interval_ms,
    uint32_t num_bursts, uint32_t msg_per_burst, uint16_t methodId,
    std::vector<uint8_t> outflow_payload) {
  LOG_I("Starting Outflow Test");
  if (num_bursts == 0) {
    LOG_I("Provided number of bursts is 0, Outflow Test will run indefinitely");
  }

  if (msg_per_burst == 0) {
    LOG_I("Provided number of messages per burst is 0, using a default value "
          "of 1 instead");
    msg_per_burst = 1;
  }

  std::shared_ptr<vsomeip::payload> payload = runtime->create_payload();
  payload->set_data(std::move(outflow_payload));

  uint16_t eventId;
  switch (methodId) {
  case simpleOutflowMethodId:
    eventId = PUBSUB_SIMPLE_BENCH_SERVICE_EVENT;
    break;
  case adasOutflowMethodId:
    eventId = PUBSUB_ADAS_BENCH_SERVICE_EVENT;
    break;
  default:
    LOG_E("Unsupported method ID for outflow test: %u", methodId);
    outflow_test_in_progress.store(false); // Signal completion
    return;
  }

  for (uint32_t i = 0; !stop.load() && ((num_bursts == 0) || (i < num_bursts));
       ++i) {
    for (uint32_t j = 0; j < msg_per_burst; ++j) {
      // Check stop flag more frequently if msg_per_burst is large
      if (stop.load())
        break;
      app->notify(getServiceId(), getInstanceId(), eventId, payload, true);
    }
    if (interval_ms != 0 && !stop.load()) { // Check stop flag before sleeping
      std::this_thread::sleep_for(std::chrono::milliseconds(interval_ms));
    }
  }
  outflow_test_in_progress.store(false); // Signal completion
  LOG_I("Finished Outflow Test Thread");
}

void PubSubBenchmarkService::handleSimulatedDistributionOutflowRequest(
    std::shared_ptr<vsomeip::runtime> runtime,
    std::shared_ptr<vsomeip::application> app,
    const std::shared_ptr<vsomeip::message> &msg) {
  if (simulated_outflow_test_in_progress.load()) {
    LOG_I("Simulated distribution test already in progress. Ignoring request.");
    // Send OK response even if ignored, as per original logic
    sendResponseOk(runtime, app, msg);
    return;
  }

  auto payload = msg->get_payload();
  if (!payload) {
    LOG_E("Received simulated distribution request with no payload.");
    // Consider sending an error response
    sendResponseOk(runtime, app, msg); // Sending OK for consistency for now
    return;
  }

  uint32_t message_count = 0;
  std::vector<uint32_t> message_ids;
  std::vector<float> probabilities;

  if (!parse_simulated_distribution_payload(*payload, message_count,
                                            message_ids, probabilities)) {
    LOG_E("Failed to parse simulated distribution payload.");
    // Consider sending an error response
    sendResponseOk(runtime, app, msg); // Sending OK for consistency for now
    return;
  }

  if (message_ids.empty()) {
    LOG_I("Received request with empty distribution. No test started.");
    sendResponseOk(runtime, app, msg);
    return;
  }

  LOG_I("Received valid request to start simulated distribution outflow test "
        "with %zu "
        "entries and total message count of %u.",
        message_ids.size(), message_count);
  for (size_t i = 0; i < message_ids.size(); ++i) {
    LOG_I("  Event ID: %d, Probability: %.4f", message_ids[i],
          probabilities[i]);
  }
  sendResponseOk(runtime, app, msg); // Send response before starting thread

  stop.store(false); // Ensure the global stop flag is false for the new test
  simulated_outflow_test_in_progress.store(true);

  // Start the simulation thread, ensure start_simulated_outflow_test is
  // declared in header
  std::thread sim_thread(&PubSubBenchmarkService::start_simulated_outflow_test,
                         this, runtime, app, message_count,
                         std::move(message_ids), std::move(probabilities));
  sim_thread.detach();

  LOG_I("Simulated distribution outflow test thread started.");
}

void PubSubBenchmarkService::start_simulated_outflow_test(
    std::shared_ptr<vsomeip::runtime> runtime,
    std::shared_ptr<vsomeip::application> app, uint32_t message_count,
    std::vector<uint32_t> message_ids, std::vector<float> probabilities) {
  LOG_I("Starting Simulated Distribution Outflow Test Thread");

  if (probabilities.empty() || message_ids.empty() ||
      probabilities.size() != message_ids.size()) {
    LOG_E("Cannot start simulation: Invalid distribution data (empty or "
          "mismatched "
          "sizes).");
    simulated_outflow_test_in_progress.store(false); // Ensure state is correct
    return;
  }

  std::mt19937 gen{}; // Default seed (deterministic)
  std::discrete_distribution<> distribution;

  distribution =
      std::discrete_distribution<>(probabilities.begin(), probabilities.end());
  std::shared_ptr<vsomeip::payload> payload = runtime->create_payload();
  std::vector<vsomeip::byte_t> payload_data;

  std::map<uint32_t, uint64_t>
      per_type_counters; // Stores counter per message_type_id
  uint32_t total_messages_sent = 0;

  while (total_messages_sent < message_count && !stop.load()) {
      auto start_time = std::chrono::high_resolution_clock::now();
      int index = distribution(gen);
      uint32_t chosen_message_type_id = message_ids[index];
      uint32_t selected_event_id =
              PUBSUB_SIMULATED_DISTRIBUTION_BENCH_SERVICE_EVENT_START + chosen_message_type_id - 1;
      uint64_t counter = per_type_counters[chosen_message_type_id]++;
      switch (chosen_message_type_id) {
          case 1:
              payload_data = create_single_primitive_field_event_payload(counter);
              break;
          case 2:
              payload_data = create_several_primitive_fields_payload(counter);
              break;
          case 3:
              payload_data = create_multiple_primitive_fields_payload(counter);
              break;
          case 4:
              payload_data = create_mixed_fields_small_payload(counter);
              break;
          case 5:
              payload_data = create_mixed_fields_medium_payload(counter);
              break;
          case 6:
              payload_data = create_mixed_fields_large_payload(counter);
              break;
          case 7:
              payload_data = create_mixed_fields_huge_payload(counter);
              break;
          default:
              LOG_E("Unknown message_type_id %u selected for simulated distribution. "
                    "Skipping.",
                    chosen_message_type_id);
              continue;
      }

    payload->set_data(payload_data);

    // LOG_I("Notify for event_id %u (type %u), type_counter %lu, total_sent
    // %u/%u", selected_event_id,
    //      chosen_message_type_id, counter, total_messages_sent + 1,
    //      message_count);
    app->notify(getServiceId(), getInstanceId(),
                static_cast<vsomeip::event_t>(selected_event_id), payload,
                true // Force transmission (flush) - adjust if needed
    );
    ++total_messages_sent;
    // We slow down the publishing by a factor specified below. This delay
    // should give time to process the binder
    // transactions and free space in the binder buffer.
    const double slowdown_factor = 0.05;
    auto end_time = std::chrono::high_resolution_clock::now();
    auto publishing_duration = end_time - start_time;
    auto sleep_duration = publishing_duration * slowdown_factor;
    std::this_thread::sleep_for(sleep_duration);
  }

  simulated_outflow_test_in_progress.store(false); // Signal completion
  LOG_I("Finished Simulated Distribution Outflow Test Thread");
}

void PubSubBenchmarkService::handleGroupMessageBenchmarkRequest(
    std::shared_ptr<vsomeip::runtime> runtime,
    std::shared_ptr<vsomeip::application> app,
    const std::shared_ptr<vsomeip::message> &msg) {
  if (group_message_benchmark_in_progress.load()) {
    LOG_I("Group message benchmark already in progress. Ignoring request.");
    sendResponseOk(runtime, app, msg);
    return;
  }

  auto payload = msg->get_payload();
  if (!payload || payload->get_length() < 5) {
    LOG_E("Received group message benchmark request with invalid payload.");
    // Sending OK for now.
    sendResponseOk(runtime, app, msg);
    return;
  }

  uint32_t message_count;
  memcpy(&message_count, payload->get_data(), sizeof(message_count));
  message_count = ntohl(message_count);

  bool use_group_message;
  memcpy(&use_group_message, payload->get_data() + 4,
         sizeof(use_group_message));

  LOG_I("Received request to start group message benchmark with message_count: "
        "%u, "
        "use_group_message: %d",
        message_count, use_group_message);
  sendResponseOk(runtime, app, msg);

  stop.store(false);
  group_message_benchmark_in_progress.store(true);

  std::thread benchmark_thread(
      &PubSubBenchmarkService::start_group_message_benchmark, this, runtime,
      app, message_count, use_group_message);
  benchmark_thread.detach();
}

void PubSubBenchmarkService::start_group_message_benchmark(
    std::shared_ptr<vsomeip::runtime> runtime,
    std::shared_ptr<vsomeip::application> app, uint32_t message_count,
    bool use_group_message) {
  LOG_I("Starting Group Message Benchmark Thread");

  if (message_count == 0) {
    LOG_I("Provided message count is 0, benchmark will not send any messages.");
    group_message_benchmark_in_progress.store(false);
    return;
  }

  std::shared_ptr<vsomeip::payload> payload = runtime->create_payload();
  std::vector<vsomeip::byte_t> payload_data;
  uint32_t timestamp = 0;
  vsomeip::event_t event_id = use_group_message
                                  ? PUBSUB_GROUP_MESSAGE_BENCH_SERVICE_EVENT
                                  : PUBSUB_COMBINED_MESSAGE_BENCH_SERVICE_EVENT;

  for (uint32_t i = 0; i < message_count && !stop.load(); ++i) {
    payload_data = create_group_message_payload(timestamp++);
    payload->set_data(payload_data);
    app->notify(getServiceId(), getInstanceId(), event_id, payload, true);
    std::this_thread::sleep_for(std::chrono::milliseconds(5));
  }

  group_message_benchmark_in_progress.store(false);
  LOG_I("Finished Group Message Benchmark Thread");
}

std::vector<vsomeip::method_t> PubSubBenchmarkService::getMethods() const {
  return {simpleOutflowMethodId,
          adasOutflowMethodId,
          simulatedDistributionOutflowMethodId,
          groupMessageOutflowMethodId,
          inflowMethodId,
          stopMethodId};
}

EventMap PubSubBenchmarkService::getEvents() const {
  EventMap events;
  const std::set<vsomeip::eventgroup_t> pubsub_simple_eventgroup = {
      PUBSUB_SIMPLE_BENCH_SERVICE_EVENTGROUP};
  const std::set<vsomeip::eventgroup_t> pubsub_adas_eventgroup = {
      PUBSUB_ADAS_BENCH_SERVICE_EVENTGROUP};
  const std::set<vsomeip::eventgroup_t> pubsub_group_message_eventgroup = {
      PUBSUB_GROUP_MESSAGE_BENCH_SERVICE_EVENTGROUP};
  const std::set<vsomeip::eventgroup_t> pubsub_combined_message_eventgroup = {
      PUBSUB_COMBINED_MESSAGE_BENCH_SERVICE_EVENTGROUP};
  const std::set<vsomeip::eventgroup_t> pubsub_simulated_eventgroup = {
      PUBSUB_SIMULATED_DISTRIBUTION_BENCH_SERVICE_EVENTGROUP};

  events[PUBSUB_SIMPLE_BENCH_SERVICE_EVENT] = pubsub_simple_eventgroup;
  events[PUBSUB_ADAS_BENCH_SERVICE_EVENT] = pubsub_adas_eventgroup;
  events[PUBSUB_GROUP_MESSAGE_BENCH_SERVICE_EVENT] =
      pubsub_group_message_eventgroup;
  events[PUBSUB_COMBINED_MESSAGE_BENCH_SERVICE_EVENT] =
      pubsub_combined_message_eventgroup;

  // Define the range of event IDs for simulated distribution
  for (vsomeip::event_t i =
           PUBSUB_SIMULATED_DISTRIBUTION_BENCH_SERVICE_EVENT_START;
       i <= PUBSUB_SIMULATED_DISTRIBUTION_BENCH_SERVICE_EVENT_END; ++i) {
    events[i] = pubsub_simulated_eventgroup;
  }

  return events;
}

void PubSubBenchmarkService::onStop(std::shared_ptr<vsomeip::application> app) {
  LOG_I("PubSubBenchmarkService::onStop called.");
  stop.store(true);
  AbstractService::onStop(app);
  // Threads will detect stop flag and set their respective '_in_progress' flags
  // to false. Unsubscribe for inflow test is handled in handleStopRequest or
  // here if needed.
  if (inflow_test_in_progress.load()) {
    LOG_I("Ensuring inflow test is stopped and unsubscribed during onStop.");
    SomeIpIdentifier publishingService{.serviceId = sdvServiceId,
                                       .instanceId = sdvInstanceId,
                                       .major = 1,
                                       .minor = 0};
    unsubscribe(app, publishingService, kInflowEventGroup);
    inflow_test_in_progress.store(false);
  }
}
} // namespace virtual_ecu

using namespace virtual_ecu;

int main() {
  VirtualEcuBase ecu = VirtualEcuBase(
      {std::make_shared<PubSubBenchmarkService>()}, PUBSUB_BENCH_SERVICE_NAME);
  ecu.start();
  return 0;
}