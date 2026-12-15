//! Parse throughput bench harness: deterministic payloads, min-of-N, noise band.

use std::time::Instant;

use pandion_core::Signal;
use pandion_parse_datadog::{Compression, DatadogFormat, DatadogLimits};
use pandion_parse_otlp::{ParseLimits, WireFormat};

use crate::load;

/// Bench configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchConfig {
    pub runs: usize,
    pub records: usize,
    pub warmup_runs: usize,
}

impl Default for BenchConfig {
    fn default() -> Self {
        Self {
            runs: 5,
            records: 100,
            warmup_runs: 1,
        }
    }
}

/// One benchmark case result.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchCase {
    pub name: &'static str,
    pub signal: Signal,
    pub records: usize,
    pub runs: usize,
    pub min_ns: u128,
    pub median_ns: u128,
    pub records_per_sec: f64,
}

/// Aggregate bench report.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchReport {
    pub config: BenchConfig,
    pub cases: Vec<BenchCase>,
}

impl BenchReport {
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = format!(
            "{{\"runs\":{},\"records\":{},\"cases\":[",
            self.config.runs, self.config.records
        );
        for (index, case) in self.cases.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"name\":\"{}\",\"signal\":\"{}\",\"records\":{},\"min_ns\":{},\"median_ns\":{},\"records_per_sec\":{:.1}}}",
                case.name,
                case.signal.as_str(),
                case.records,
                case.min_ns,
                case.median_ns,
                case.records_per_sec
            ));
        }
        out.push_str("]}");
        out
    }
}

fn measure(
    name: &'static str,
    signal: Signal,
    records: usize,
    config: &BenchConfig,
    mut parse: impl FnMut() -> usize,
) -> BenchCase {
    for _ in 0..config.warmup_runs.max(1) {
        std::hint::black_box(parse());
    }
    let runs = config.runs.max(1);
    let mut times = Vec::with_capacity(runs);
    for _ in 0..runs {
        let started = Instant::now();
        let parsed = parse();
        let elapsed = started.elapsed().as_nanos();
        assert!(parsed > 0, "case {name} parsed no records");
        times.push(elapsed);
    }
    times.sort_unstable();
    let min_ns = times[0];
    let median_ns = times[times.len() / 2];
    let records_per_sec = if min_ns > 0 {
        (records as f64) / (min_ns as f64 / 1_000_000_000.0)
    } else {
        0.0
    };
    BenchCase {
        name,
        signal,
        records,
        runs,
        min_ns,
        median_ns,
        records_per_sec,
    }
}

/// Run all six parser cases (OTLP JSON + Datadog JSON × traces/metrics/logs).
#[must_use]
pub fn run(config: &BenchConfig) -> BenchReport {
    let otlp_limits = ParseLimits::default();
    let dd_limits = DatadogLimits::default();
    let mut cases = Vec::new();
    for signal in Signal::ALL {
        let name = match signal {
            Signal::Traces => "otlp-traces",
            Signal::Metrics => "otlp-metrics",
            Signal::Logs => "otlp-logs",
        };
        let payload = load::otlp_json(signal, config.records);
        cases.push(measure(name, signal, config.records, config, || {
            pandion_parse_otlp::parse(signal, WireFormat::Json, &payload, &otlp_limits)
                .map_or(0, |batches| batches.iter().map(|b| b.num_rows()).sum())
        }));
    }
    for signal in Signal::ALL {
        let name = match signal {
            Signal::Traces => "datadog-traces",
            Signal::Metrics => "datadog-metrics",
            Signal::Logs => "datadog-logs",
        };
        let payload = load::datadog_json(signal, config.records);
        cases.push(measure(name, signal, config.records, config, || {
            let result = match signal {
                Signal::Traces => pandion_parse_datadog::parse_traces(
                    &payload,
                    DatadogFormat::Json,
                    Compression::None,
                    &dd_limits,
                ),
                Signal::Metrics => pandion_parse_datadog::parse_metrics(
                    &payload,
                    DatadogFormat::Json,
                    Compression::None,
                    &dd_limits,
                ),
                Signal::Logs => pandion_parse_datadog::parse_logs(
                    &payload,
                    DatadogFormat::Json,
                    Compression::None,
                    &dd_limits,
                ),
            };
            result.map_or(0, |batches| batches.iter().map(|b| b.num_rows()).sum())
        }));
    }
    BenchReport {
        config: *config,
        cases,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_runs_cases() {
        let config = BenchConfig {
            runs: 2,
            records: 4,
            warmup_runs: 1,
        };
        let report = run(&config);
        assert_eq!(report.cases.len(), 6);
        assert!(report.to_json().contains("otlp-traces"));
        assert!(report.cases.iter().all(|case| case.records_per_sec > 0.0));
    }
}
