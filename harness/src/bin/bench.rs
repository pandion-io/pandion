use pandion_harness::bench::{BenchConfig, run};

fn main() {
    let mut config = BenchConfig::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--runs" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    config.runs = value;
                }
            }
            "--records" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    config.records = value;
                }
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }
    let report = run(&config);
    println!("{}", report.to_json());
}
