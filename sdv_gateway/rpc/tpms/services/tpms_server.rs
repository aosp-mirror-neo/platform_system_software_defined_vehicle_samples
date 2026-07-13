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

//!  Tpms Server

use com_android_sdv_samples_gateway_tpms_tpms_rpc::Interface as Tpms;
use log::info;
use protobuf::EnumOrUnknown;
use rand::prelude::SliceRandom;
use rand::{rng, prelude::*};
use sdv::comms::id::ServiceFqin;
use sdv::comms::ContextRef;
use sdv::mw::SdvComms;
use sdv_log::init_logger;
use sdv_mw_rs_com_android_sdv_samples_gateway_tpms_server::TpmsServer;
use stable_sample_tpms_proto::tpms::{
    LowTiresResponse, TirePosition, TpmsState, TpmsStateResponse,
};
use std::future;
use std::sync::Arc;
use std::sync::Mutex;

static LOG_TAG: &str = "tpms_server";

#[tokio::main]
async fn main() {
    init_logger(LOG_TAG).unwrap();

    let sdv_comms = SdvComms { context: create_context() };
    let _service = TpmsServer::new(Arc::new(sdv_comms), (Arc::new(TpmsImpl::new()),))
        .await
        .expect("Unable to register Tpms server");

    info!("Tpms server service bundle started.");

    future::pending::<()>().await;
}

struct TpmsStateCycler {
    current_tpms_state: TpmsState,
    iterator: Box<dyn Iterator<Item = TpmsState> + Send + Sync>,
}

impl TpmsStateCycler {
    fn new() -> Self {
        const TPMS_STATES: [TpmsState; 2] = [TpmsState::TPMS_STATE_LOW, TpmsState::TPMS_STATE_GOOD];

        Self {
            current_tpms_state: TpmsState::TPMS_STATE_UNKNOWN,
            iterator: Box::new(TPMS_STATES.iter().copied().cycle()),
        }
    }

    fn get(&self) -> TpmsState {
        self.current_tpms_state
    }

    fn next(&mut self) -> TpmsState {
        self.current_tpms_state = self.iterator.next().unwrap();
        self.current_tpms_state
    }
}

struct TpmsImpl {
    tpms_state_cycler: Mutex<TpmsStateCycler>,
}

impl TpmsImpl {
    fn new() -> Self {
        TpmsImpl { tpms_state_cycler: Mutex::new(TpmsStateCycler::new()) }
    }
}

#[async_trait::async_trait]
impl Tpms for TpmsImpl {
    async fn GetTpmsState(
        &self,
        _fqin: ServiceFqin,
        _request: &protobuf::well_known_types::empty::Empty,
    ) -> sdv::status::SdvResult<TpmsStateResponse> {
        let tpms_state = {
            let mut tpms_state_cycler = self.tpms_state_cycler.lock().unwrap();
            tpms_state_cycler.next()
        };

        // Create the response
        let response = TpmsStateResponse { tpms_state: tpms_state.into(), ..Default::default() };

        info!("Tpms server set tpms state to {:?}", tpms_state);

        Ok(response)
    }

    async fn GetLowTires(
        &self,
        _fqin: ServiceFqin,
        _request: &protobuf::well_known_types::empty::Empty,
    ) -> sdv::status::SdvResult<LowTiresResponse> {
        let tpms_state = {
            let tpms_state_cycler = self.tpms_state_cycler.lock().unwrap();
            tpms_state_cycler.get()
        };

        let mut tires = Vec::<TirePosition>::new();

        if let TpmsState::TPMS_STATE_LOW = tpms_state {
            let mut rng = rng();
            let mut all_tires = [
                TirePosition::TIRE_POSITION_FL,
                TirePosition::TIRE_POSITION_FR,
                TirePosition::TIRE_POSITION_RL,
                TirePosition::TIRE_POSITION_RR,
            ];
            all_tires.shuffle(&mut rng);
            let num_low_tires = rng.random_range(1..=all_tires.len());
            tires.extend_from_slice(&all_tires[0..num_low_tires]);
        }

        info!("Tpms server set {} low tires, being: ", tires.len());
        for tire in &tires {
            info!("Tpms server: {tire:?}");
        }

        let tires: Vec<EnumOrUnknown<TirePosition>> =
            tires.iter().map(|x| EnumOrUnknown::new(*x)).collect();

        // Create the response
        let response = LowTiresResponse { tires, ..Default::default() };

        Ok(response)
    }
}

fn create_context() -> ContextRef {
    let fqin = ServiceFqin::builder()
        .sdv_vm_name("vm")
        .sdv_package_name("com.android.sdv.samples.gateway")
        .service_bundle_name("TpmsServer")
        .service_instance_name("default")
        .build()
        .unwrap();

    ContextRef::create(fqin)
}
