//! Deterministic OTLP/Datadog load generation for soak and benchmark runs.

use pandion_core::Signal;

/// Generate an OTLP/JSON payload with `records` records for `signal`.
#[must_use]
pub fn otlp_json(signal: Signal, records: usize) -> Vec<u8> {
    match signal {
        Signal::Traces => otlp_traces(records),
        Signal::Metrics => otlp_metrics(records),
        Signal::Logs => otlp_logs(records),
    }
}

fn otlp_traces(records: usize) -> Vec<u8> {
    let mut spans = String::with_capacity(records * 220);
    for index in 0..records {
        if index > 0 {
            spans.push(',');
        }
        spans.push_str(&format!(
            r#"{{"traceId":"0102030405060708090a0b0c0d0e0f10","spanId":"{:016x}","name":"op-{index}","kind":"SPAN_KIND_SERVER","startTimeUnixNano":"{}","endTimeUnixNano":"{}","attributes":[{{"key":"http.method","value":{{"stringValue":"GET"}}}},{{"key":"http.status","value":{{"intValue":"200"}}}}],"status":{{"code":"STATUS_CODE_OK"}}}}"#,
            100 + index,
            1_700_000_000_000_000_000u64 + index as u64,
            1_700_000_000_000_000_000u64 + index as u64 + 5_000_000
        ));
    }
    format!(
        r#"{{"resourceSpans":[{{"resource":{{"attributes":[{{"key":"service.name","value":{{"stringValue":"loadgen"}}}}]}},"scopeSpans":[{{"scope":{{"name":"harness","version":"1"}},"spans":[{spans}]}}]}}]}}"#
    )
    .into_bytes()
}

fn otlp_logs(records: usize) -> Vec<u8> {
    let mut logs = String::with_capacity(records * 160);
    for index in 0..records {
        if index > 0 {
            logs.push(',');
        }
        logs.push_str(&format!(
            r#"{{"timeUnixNano":"{}","observedTimeUnixNano":"{}","severityNumber":"SEVERITY_NUMBER_INFO","severityText":"INFO","body":{{"stringValue":"log line {index}"}},"attributes":[{{"key":"service.name","value":{{"stringValue":"loadgen"}}}}]}}"#,
            1_700_000_000_000_000_000u64 + index as u64,
            1_700_000_000_000_000_000u64 + index as u64
        ));
    }
    format!(r#"{{"resourceLogs":[{{"scopeLogs":[{{"logRecords":[{logs}]}}]}}]}}"#).into_bytes()
}

fn otlp_metrics(records: usize) -> Vec<u8> {
    let mut metrics = String::with_capacity(records * 130);
    for index in 0..records {
        if index > 0 {
            metrics.push(',');
        }
        metrics.push_str(&format!(
            r#"{{"name":"metric.{index}","unit":"1","sum":{{"aggregationTemporality":"AGGREGATION_TEMPORALITY_CUMULATIVE","isMonotonic":true,"dataPoints":[{{"startTimeUnixNano":"1","timeUnixNano":"2","asInt":"{index}","attributes":[{{"key":"service.name","value":{{"stringValue":"loadgen"}}}}]}}]}}}}"#,
        ));
    }
    format!(r#"{{"resourceMetrics":[{{"scopeMetrics":[{{"metrics":[{metrics}]}}]}}]}}"#)
        .into_bytes()
}

/// Generate a Datadog/JSON payload with `records` records for `signal`.
#[must_use]
pub fn datadog_json(signal: Signal, records: usize) -> Vec<u8> {
    match signal {
        Signal::Traces => datadog_traces(records),
        Signal::Metrics => datadog_metrics(records),
        Signal::Logs => datadog_logs(records),
    }
}

fn datadog_traces(records: usize) -> Vec<u8> {
    let mut spans = String::with_capacity(records * 140);
    for index in 0..records {
        if index > 0 {
            spans.push(',');
        }
        spans.push_str(&format!(
            r#"{{"trace_id":{},"span_id":{},"name":"op-{index}","service":"loadgen","resource":"res","start":{},"duration":1000,"meta":{{"http.method":"GET"}}}}"#,
            1000 + index,
            2000 + index,
            1_700_000_000_000_000_000u64 + index as u64
        ));
    }
    format!("[{spans}]").into_bytes()
}

fn datadog_logs(records: usize) -> Vec<u8> {
    let mut logs = String::with_capacity(records * 100);
    for index in 0..records {
        if index > 0 {
            logs.push(',');
        }
        logs.push_str(&format!(
            r#"{{"message":"log line {index}","status":"info","service":"loadgen","hostname":"h","timestamp":1700000000000}}"#
        ));
    }
    format!("[{logs}]").into_bytes()
}

fn datadog_metrics(records: usize) -> Vec<u8> {
    let mut series = String::with_capacity(records * 120);
    for index in 0..records {
        if index > 0 {
            series.push(',');
        }
        series.push_str(&format!(
            r#"{{"metric":"metric.{index}","type":3,"tags":["service:loadgen"],"points":[[1700000000.0,1.5]]}}"#
        ));
    }
    format!(r#"{{"series":[{series}]}}"#).into_bytes()
}

#[cfg(test)]
mod tests {
    use pandion_parse_datadog::{Compression, DatadogFormat, DatadogLimits};
    use pandion_parse_otlp::{ParseLimits, WireFormat};

    use super::*;

    #[test]
    fn generated_payloads_parse() {
        let otlp_limits = ParseLimits::default();
        let dd_limits = DatadogLimits::default();
        for signal in Signal::ALL {
            let payload = otlp_json(signal, 3);
            let batches =
                pandion_parse_otlp::parse(signal, WireFormat::Json, &payload, &otlp_limits)
                    .expect("otlp load");
            assert_eq!(batches.iter().map(|b| b.num_rows()).sum::<usize>(), 3);

            let payload = datadog_json(signal, 3);
            let batches = match signal {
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
            }
            .expect("datadog load");
            assert_eq!(batches.len(), 1);
        }
    }
}
