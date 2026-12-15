//! Constant-memory soak harness: fixed per-core buffers + RSS/allocator sampling.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use pandion_runtime::{CorePool, PoolConfig, Shutdown};

/// Soak configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoakConfig {
    pub duration: Duration,
    pub warmup: Duration,
    pub cores: usize,
    pub batch_bytes: usize,
    pub slots_per_core: usize,
    pub sample_interval: Duration,
}

impl Default for SoakConfig {
    fn default() -> Self {
        Self {
            duration: Duration::from_secs(30),
            warmup: Duration::from_secs(5),
            cores: 2,
            batch_bytes: 4096,
            slots_per_core: 8,
            sample_interval: Duration::from_millis(200),
        }
    }
}

/// Bounded-memory soak report (no per-sample history stored).
#[derive(Debug, Clone, PartialEq)]
pub struct SoakReport {
    pub elapsed_secs: f64,
    pub cores: usize,
    pub batches: u64,
    pub bytes: u64,
    pub samples: u64,
    pub rss_start_bytes: u64,
    pub rss_end_bytes: u64,
    pub rss_max_bytes: u64,
    pub rss_slope_bytes_per_hour: f64,
    pub alloc_live_bytes: usize,
    pub alloc_peak_bytes: usize,
}

impl SoakReport {
    #[must_use]
    pub fn to_json(&self) -> String {
        format!(
            concat!(
                "{{\"elapsed_secs\":{:.3},\"cores\":{},\"batches\":{},\"bytes\":{},",
                "\"samples\":{},\"rss_start_bytes\":{},\"rss_end_bytes\":{},",
                "\"rss_max_bytes\":{},\"rss_slope_bytes_per_hour\":{:.2},",
                "\"alloc_live_bytes\":{},\"alloc_peak_bytes\":{}}}"
            ),
            self.elapsed_secs,
            self.cores,
            self.batches,
            self.bytes,
            self.samples,
            self.rss_start_bytes,
            self.rss_end_bytes,
            self.rss_max_bytes,
            self.rss_slope_bytes_per_hour,
            self.alloc_live_bytes,
            self.alloc_peak_bytes
        )
    }
}

/// Current process RSS in bytes (Linux `/proc/self/status`; 0 if unavailable).
#[must_use]
pub fn rss_bytes() -> u64 {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let mut parts = rest.split_whitespace();
            if let Some(kib) = parts.next().and_then(|v| v.parse::<u64>().ok()) {
                return kib * 1024;
            }
        }
    }
    0
}

async fn core_work(
    batch_bytes: usize,
    slots_per_core: usize,
    batches: Arc<AtomicU64>,
    bytes: Arc<AtomicU64>,
    mut shutdown: Shutdown,
) {
    let slots = slots_per_core.max(1);
    let size = batch_bytes.max(1);
    let mut buffers: Vec<Vec<u8>> = (0..slots).map(|_| vec![0u8; size]).collect();
    let mut counter: u64 = 0;
    loop {
        let slot = (counter as usize) % slots;
        let buffer = &mut buffers[slot];
        let seed = (counter & 0xff) as u8;
        for byte in buffer.iter_mut().step_by(127) {
            *byte = seed;
        }
        let checksum: u64 = buffer.iter().map(|byte| u64::from(*byte)).sum();
        batches.fetch_add(1, Ordering::Relaxed);
        bytes.fetch_add(size as u64, Ordering::Relaxed);
        counter = counter.wrapping_add(checksum | 1);
        tokio::select! {
            biased;
            () = shutdown.cancelled() => break,
            () = tokio::task::yield_now() => {}
        }
    }
}

/// Run a fixed-memory multi-core soak and return the report.
#[must_use]
pub fn run(config: &SoakConfig) -> SoakReport {
    let batches = Arc::new(AtomicU64::new(0));
    let bytes = Arc::new(AtomicU64::new(0));
    let batch_bytes = config.batch_bytes;
    let slots = config.slots_per_core;
    let made_batches = Arc::clone(&batches);
    let made_bytes = Arc::clone(&bytes);

    let pool = CorePool::spawn(PoolConfig::new(config.cores), move |_id, shutdown| {
        let batches = Arc::clone(&made_batches);
        let bytes = Arc::clone(&made_bytes);
        core_work(batch_bytes, slots, batches, bytes, shutdown)
    })
    .expect("spawn soak pool");

    let started = Instant::now();
    let mut last_sample = started;
    let mut samples: u64 = 0;
    let mut rss_start = 0u64;
    let mut rss_end = 0u64;
    let mut rss_max = 0u64;
    let mut sum_x = 0.0f64;
    let mut sum_y = 0.0f64;
    let mut sum_xx = 0.0f64;
    let mut sum_xy = 0.0f64;

    while started.elapsed() < config.duration {
        let now = Instant::now();
        if now.duration_since(last_sample) >= config.sample_interval {
            last_sample = now;
            let elapsed = now.duration_since(started).as_secs_f64();
            let rss = rss_bytes();
            rss_max = rss_max.max(rss);
            if elapsed >= config.warmup.as_secs_f64() {
                if samples == 0 {
                    rss_start = rss;
                }
                rss_end = rss;
                samples += 1;
                sum_x += elapsed;
                sum_y += rss as f64;
                sum_xx += elapsed * elapsed;
                sum_xy += elapsed * rss as f64;
            }
        }
        std::thread::sleep(config.sample_interval.min(Duration::from_millis(50)));
    }

    pool.request_shutdown();
    let _ = pool.join();
    let elapsed_secs = started.elapsed().as_secs_f64();
    let denominator = (samples as f64) * sum_xx - sum_x * sum_x;
    let rss_slope_bytes_per_hour = if samples >= 2 && denominator.abs() > f64::EPSILON {
        let slope_per_sec = ((samples as f64) * sum_xy - sum_x * sum_y) / denominator;
        slope_per_sec * 3600.0
    } else {
        0.0
    };
    let stats = alloc_probe::stats();
    SoakReport {
        elapsed_secs,
        cores: config.cores,
        batches: batches.load(Ordering::Relaxed),
        bytes: bytes.load(Ordering::Relaxed),
        samples,
        rss_start_bytes: rss_start,
        rss_end_bytes: rss_end,
        rss_max_bytes: rss_max,
        rss_slope_bytes_per_hour,
        alloc_live_bytes: stats.live_bytes,
        alloc_peak_bytes: stats.peak_bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_soak_produces_report() {
        let config = SoakConfig {
            duration: Duration::from_millis(150),
            warmup: Duration::from_millis(10),
            cores: 1,
            batch_bytes: 256,
            slots_per_core: 2,
            sample_interval: Duration::from_millis(20),
        };
        let report = run(&config);
        assert_eq!(report.cores, 1);
        assert!(report.batches > 0);
        assert!(report.bytes > 0);
        assert!(report.samples > 0);
        let json = report.to_json();
        assert!(json.starts_with('{') && json.ends_with('}'));
        assert!(json.contains("\"cores\":1"));
    }
}
