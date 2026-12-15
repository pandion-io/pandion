#![no_main]
use libfuzzer_sys::fuzz_target;
use pandion_parse_otlp::{ParseLimits, WireFormat};

fuzz_target!(|data: &[u8]| {
    if data.len() < 2 {
        return;
    }
    let signal = match data[0] % 3 {
        0 => pandion_core::Signal::Traces,
        1 => pandion_core::Signal::Metrics,
        _ => pandion_core::Signal::Logs,
    };
    let format = if data[1] % 2 == 0 {
        WireFormat::Protobuf
    } else {
        WireFormat::Json
    };
    let limits = ParseLimits {
        max_input_bytes: 64 * 1024,
        max_records_per_batch: 100,
        max_batch_bytes: 64 * 1024,
        max_attributes_per_record: 32,
    };
    let _ = pandion_parse_otlp::parse(signal, format, &data[2..], &limits);
});
