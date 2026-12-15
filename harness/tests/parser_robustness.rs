//! Deterministic malformed-input robustness checks for every parser.

use pandion_core::Signal;
use pandion_parse_datadog::{Compression, DatadogFormat, DatadogLimits};
use pandion_parse_otlp::{ParseLimits, WireFormat};

fn next(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state
}

#[test]
fn random_bytes_never_panic() {
    let otlp_limits = ParseLimits {
        max_input_bytes: 4096,
        max_records_per_batch: 16,
        max_batch_bytes: 4096,
        max_attributes_per_record: 8,
    };
    let dd_limits = DatadogLimits {
        max_input_bytes: 4096,
        max_decompressed_bytes: 8192,
        max_records_per_batch: 16,
        max_batch_bytes: 4096,
        max_attributes_per_record: 8,
    };
    let mut state = 0x1234_5678_9abc_def0u64;
    for case in 0..300u64 {
        let len = (next(&mut state) % 256) as usize;
        let mut bytes = Vec::with_capacity(len);
        for _ in 0..len {
            bytes.push((next(&mut state) & 0xff) as u8);
        }
        for signal in Signal::ALL {
            let _ = pandion_parse_otlp::parse(signal, WireFormat::Protobuf, &bytes, &otlp_limits);
            let _ = pandion_parse_otlp::parse(signal, WireFormat::Json, &bytes, &otlp_limits);
        }
        let format = if case % 2 == 0 {
            DatadogFormat::Json
        } else {
            DatadogFormat::MsgPack
        };
        let compression = match case % 3 {
            0 => Compression::None,
            1 => Compression::Gzip,
            _ => Compression::Deflate,
        };
        let _ = pandion_parse_datadog::parse_traces(&bytes, format, compression, &dd_limits);
        let _ = pandion_parse_datadog::parse_metrics(&bytes, format, compression, &dd_limits);
        let _ = pandion_parse_datadog::parse_logs(&bytes, format, compression, &dd_limits);
    }
}

#[test]
fn malformed_structured_payloads_are_rejected() {
    let otlp_limits = ParseLimits::default();
    let dd_limits = DatadogLimits::default();
    assert!(
        pandion_parse_otlp::parse(
            Signal::Traces,
            WireFormat::Json,
            b"{\"resourceSpans\": [",
            &otlp_limits
        )
        .is_err()
    );
    assert!(
        pandion_parse_otlp::parse(
            Signal::Traces,
            WireFormat::Protobuf,
            &[0xff, 0xff, 0xff],
            &otlp_limits
        )
        .is_err()
    );
    assert!(
        pandion_parse_datadog::parse_traces(
            b"[[{bad}]]",
            DatadogFormat::Json,
            Compression::None,
            &dd_limits
        )
        .is_err()
    );
    assert!(
        pandion_parse_datadog::parse_logs(
            &[0xc1, 0xff],
            DatadogFormat::MsgPack,
            Compression::None,
            &dd_limits
        )
        .is_err()
    );
    assert!(
        pandion_parse_datadog::parse_metrics(
            b"not gzip",
            DatadogFormat::Json,
            Compression::Gzip,
            &dd_limits
        )
        .is_err()
    );
}
