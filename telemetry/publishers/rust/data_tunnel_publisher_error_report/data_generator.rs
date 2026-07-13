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

use error_report_publisher_proto::error_report_publisher::{ErrorInfo, ErrorReportData, Severity};
use protobuf::Enum;
use rand::distr::{Alphanumeric, SampleString};
use rand::prelude::*;
use rand::seq::IteratorRandom;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug)]
pub(crate) struct ErrorReportDataGenerator {}

impl ErrorReportDataGenerator {
    pub(crate) fn new() -> Self {
        Self {}
    }

    pub(crate) fn generate(&mut self) -> ErrorReportData {
        let mut rng = rand::rng();

        let mut error_info = ErrorInfo::new();
        error_info.code = rng.random_range(-1000..=1000);
        error_info.severity = (*Severity::VALUES.iter().choose(&mut rng).unwrap()).into();

        let title_len = rng.random_range(0..=50);
        error_info.title = Alphanumeric.sample_string(&mut rng, title_len);

        let description_len = rng.random_range(0..=1_000_000);
        error_info.description = Alphanumeric.sample_string(&mut rng, description_len);

        let mut memory_dump = vec![0u8; rng.random_range(0..=2_000_000)];
        rng.fill(&mut memory_dump[..]);
        error_info.memory_dump = memory_dump;

        ErrorReportData {
            timestamp: u64::try_from(
                SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis(),
            )
            .unwrap(),
            error_info: Some(error_info).into(),
            ..Default::default()
        }
    }
}
