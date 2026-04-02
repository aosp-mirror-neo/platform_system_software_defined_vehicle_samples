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

//! Rust tracing API sample for SDV.
//! Provides an overview of the `tracing` crate: https://docs.rs/tracing/latest/tracing
//! Official examples: https://github.com/tokio-rs/tracing/tree/master/examples

use tracing::{debug, error, event, info, span, trace, warn, Level};

use tracing_subscriber_sdv_sample::SimpleSubscriber;

// Demonstrates basic event and span usage.
// An event represents a moment in time when something has occurred, similar to a log entry.
// A span represents a period of time with a beginning and an end. Spans may be nested and may
// contain events.
fn events_and_spans_demo() {
    let power_level = 8999;

    // An event may record fields as `name = value`. You can also pass a variable to record it as a
    // field - the variable name will become the field name.
    // The last argument is a message (recorded as a "message" field).
    // https://docs.rs/tracing/latest/tracing/#events
    event!(Level::INFO, foo = "bar", power_level, "This is a {} message", "formattable");

    // Just like events, spans may also record fields - they go at the end of the macro.
    // https://docs.rs/tracing/latest/tracing/#spans
    let span = span!(Level::TRACE, "Span name", baz = "quux");

    // `enter()` enters a span and returns a RAII guard that will exit the span when dropped.
    let _span_guard = span.enter();

    // Or you can call `entered()` to make a span that is already entered.
    let _entered_span = span!(Level::TRACE, "Entered span").entered();

    // Tracing offers shorthand verbosity macros with similar syntax to log crate.
    // https://docs.rs/tracing/latest/tracing/#shorthand-macros
    trace!("test {} log {}", "VERBOSE", mul_by_100_instrumented(42));
    debug!("test {} log", "DEBUG");
    info!("test {} log", "INFO");
    warn!("test {} log", "WARNING");
    error!("test {} log", "ERROR");
}

// Demonstrates a simple instrumented function.
// Functions can be annotated with #[instrument] to create and enter a span each time they are
// called. Function parameters are included as span fields.
// https://docs.rs/tracing-attributes/latest/tracing_attributes/attr.instrument.html
#[tracing::instrument]
fn mul_by_100_instrumented(num: i32) -> i32 {
    let result = num * 100;
    event!(Level::INFO, num, result);
    result
}

#[derive(Debug)]
struct UserGreeter {
    user: String,
}

impl UserGreeter {
    fn new(user: &str) -> Self {
        Self { user: user.to_string() }
    }

    // By default, instrumenting a class method add `self` as a field to span.
    #[tracing::instrument]
    fn make_greeting(&self) -> String {
        format!("Hello {}", self.user)
    }

    // You can skip `self` with `skip(self)` and add fields to record with `fields()`.
    // Skipping fields: https://docs.rs/tracing-attributes/latest/tracing_attributes/attr.instrument.html#skipping-fields
    // Adding fields: https://docs.rs/tracing-attributes/latest/tracing_attributes/attr.instrument.html#adding-fields
    #[tracing::instrument(skip(self), fields(user = self.user))]
    fn make_farewell(&self) -> String {
        format!("Bye {}", self.user)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Sets ATrace subscriber.
    sdv_tracing::try_init_tracing()?;

    events_and_spans_demo();

    {
        let local_subscriber = SimpleSubscriber::new();
        // Sets a subscriber for the duration of the returned guard only.
        // https://docs.rs/tracing/latest/tracing/subscriber/fn.set_default.html
        let _guard = tracing::subscriber::set_default(local_subscriber);
        mul_by_100_instrumented(555);

        // Sets a subscriber for the duration of the passed closure.
        // https://docs.rs/tracing/latest/tracing/subscriber/fn.with_default.html
        //
        // In this closure we use a no-op subscriber that discards all the events.
        // https://docs.rs/tracing/latest/tracing/subscriber/struct.NoSubscriber.html
        tracing::subscriber::with_default(tracing::subscriber::NoSubscriber::default(), || {
            info!("This event will be lost");
        });
    }

    {
        let _span = span!(Level::INFO, "Class demo").entered();
        let greeter = UserGreeter::new("sdv_user");
        greeter.make_greeting();
        greeter.make_farewell();
    }

    Ok(())
}
