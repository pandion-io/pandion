#![no_main]
use libfuzzer_sys::fuzz_target;
use pandion_parse_datadog::{Compression, DatadogFormat, DatadogLimits};

fuzz_target!(|data: &[u8]| {
    if data.len() < 3 {
        return;
    }
    let format = if data[0] % 2 == 0 {
        DatadogFormat::Json
    } else {
        DatadogFormat::MsgPack
    };
    let compression = match data[1] % 3 {
        0 => Compression::None,
        1 => Compression::Gzip,
        _ => Compression::Deflate,
    };
    let limits = DatadogLimits {
        max_input_bytes: 64 * 1024,
        max_decompressed_bytes: 128 * 1024,
        max_records_per_batch: 100,
        max_batch_bytes: 64 * 1024,
        max_attributes_per_record: 32,
    };
    let payload = &data[3..];
    let _ = match data[2] % 3 {
        0 => pandion_parse_datadog::parse_traces(payload, format, compression, &limits),
        1 => pandion_parse_datadog::parse_metrics(payload, format, compression, &limits),
        _ => pandion_parse_datadog::parse_logs(payload, format, compression, &limits),
    };
});
