use std::time::Duration;

use pandion_harness::soak::{SoakConfig, run};

#[global_allocator]
static GLOBAL: alloc_probe::CountingAlloc = alloc_probe::CountingAlloc;

fn main() {
    let mut config = SoakConfig::default();
    let mut json_only = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--duration-secs" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    config.duration = Duration::from_secs(value);
                }
            }
            "--warmup-secs" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    config.warmup = Duration::from_secs(value);
                }
            }
            "--cores" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    config.cores = value;
                }
            }
            "--json" => json_only = true,
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }
    let report = run(&config);
    if json_only {
        println!("{}", report.to_json());
    } else {
        println!("soak {}", report.to_json());
    }
}
