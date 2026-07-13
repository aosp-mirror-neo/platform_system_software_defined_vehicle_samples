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

//! Tracing instrumentation sample service.

use std::time::{Duration, Instant};

use android_sdv_samples_tracing::aidl::android::sdv::samples::tracing::ITracingSampleService::{
    BnTracingSampleService, ITracingSampleService,
};
use log::info;
use rand::distr::Distribution;
use sdv_log::init_logger;
use tracing::{info_span, instrument};

/// Service to demonstrate tracing instrumentation.
pub struct TracingSampleService;

impl binder::Interface for TracingSampleService {}

// `#[instrument]` automatically wraps a function in a tracing span and records any arguments.
// https://docs.rs/tracing-attributes/latest/tracing_attributes/attr.instrument.html
#[instrument]
/// Does some computation and returns the number of computed elements.
fn do_computations() -> usize {
    // Meaningless randomized work to load CPU.
    let mut rng = rand::rng();
    let dist = rand::distr::Uniform::try_from(1..1_000_000).unwrap();
    let mut gen_random = || dist.sample(&mut rng);

    let vec_size: usize = gen_random();
    let mut vec1 = Vec::new();
    vec1.resize_with(vec_size, &mut gen_random);
    let mut vec2 = Vec::new();
    vec2.resize_with(vec_size, &mut gen_random);
    let mut vec3 = Vec::new();
    vec3.extend(vec1.iter().zip(vec2.iter()).map(|iter| iter.0 * iter.1));
    let _: usize = vec3.iter().sum();

    vec_size
}

impl ITracingSampleService for TracingSampleService {
    #[instrument(skip(self))]
    fn doBusyWork(&self, duration_ms: i32) -> binder::Result<()> {
        info!("doBusyWork {duration_ms}");

        let busywork_duration = Duration::from_millis(duration_ms.try_into().unwrap());
        let now = Instant::now();

        while now.elapsed() < busywork_duration {
            let _iter_span = info_span!("doBusyWork iteration").entered();

            let elems_computed = do_computations();
            // Difference from the C++ sample:
            // In the C++ sample we use a counter but tracing doesn't support them, so we emit an event.
            tracing::info!(elements_computed = elems_computed);
        }
        Ok(())
    }

    #[instrument(skip(self))]
    fn eatMemory(&self, size: i32) -> binder::Result<()> {
        info!("eatMemory {size}");

        let mut vec: Vec<u8> = Vec::new();

        let alloc_span = info_span!("Vector allocations").entered();

        // Inefficient on purpose. Can you spot multiple allocations in the trace?
        #[allow(clippy::same_item_push)]
        for _ in 0..size {
            vec.push(0xcd);
        }

        alloc_span.exit();

        std::thread::sleep(Duration::from_millis(100));
        Ok(())
    }
}

fn main() {
    init_logger("tracing-sample-rust-server").expect("Failed to initialize logger");

    // Initialize the subscriber, panic if it fails.
    sdv_tracing::init_tracing();

    let service = TracingSampleService;
    let service_binder =
        BnTracingSampleService::new_binder(service, binder::BinderFeatures::default());

    binder::ProcessState::start_thread_pool();
    info!("Started server thread pool");

    binder::add_service("tracing-sample-service", service_binder.as_binder())
        .expect("Failed to register service");
    binder::ProcessState::join_thread_pool();

    info!("SDV tracing sample server quitting");
}
