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

//! Library for SDV sample server and client.

use anyhow::{anyhow, Ok, Result};
use rand::distr::{Distribution, StandardUniform};
use rand::prelude::*;
use std::fmt;

/// The RPC method identifier to randomly deal ro-cham-beau.
pub static SINGLE_ACTION_METHOD_ID: &str = "getPlayerAction";
/// The RPC method identifier to produce a stream of randomly dealt ro-cham-beau.
pub static STREAMING_ACTIONS_METHOD_ID: &str = "getPlayerActions";

#[allow(missing_docs)] // Self explanatory
pub enum Rochambeau {
    Rock,
    Paper,
    Scissors,
}

impl fmt::Display for Rochambeau {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Rochambeau::Rock => write!(f, "ROCK"),
            Rochambeau::Paper => write!(f, "PAPER"),
            Rochambeau::Scissors => write!(f, "SCISSORS"),
        }
    }
}

impl Distribution<Rochambeau> for StandardUniform {
    fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> Rochambeau {
        match rng.random::<u64>() % 3 {
            0 => Rochambeau::Rock,
            1 => Rochambeau::Paper,
            2 => Rochambeau::Scissors,
            _ => panic!(),
        }
    }
}

impl From<Rochambeau> for Vec<u8> {
    fn from(r: Rochambeau) -> Self {
        match r {
            Rochambeau::Rock => vec![0],
            Rochambeau::Paper => vec![1],
            Rochambeau::Scissors => vec![2],
        }
    }
}

impl TryFrom<Vec<u8>> for Rochambeau {
    type Error = anyhow::Error;
    fn try_from(value: Vec<u8>) -> Result<Self> {
        match value.as_slice() {
            [0] => Ok(Rochambeau::Rock),
            [1] => Ok(Rochambeau::Paper),
            [2] => Ok(Rochambeau::Scissors),
            _ => Err(anyhow!("Failed parsing Rochambeau")),
        }
    }
}
