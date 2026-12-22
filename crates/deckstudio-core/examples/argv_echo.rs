//! Test helper for `tests/runner.rs`: prints its arguments as one JSON array line, or
//! sleeps (`--sleep`) exits with a code (`--exit N`) or prints one `--long N` bytes line then `tail`. Never used by the app.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--sleep") => std::thread::sleep(std::time::Duration::from_secs(60)),
        Some("--long") => {
            let n = args.get(1).and_then(|c| c.parse().ok()).unwrap_or(0);
            println!("{}", "x".repeat(n));
            println!("tail");
        }
        Some("--exit") => {
            let code = args.get(1).and_then(|c| c.parse().ok()).unwrap_or(1);
            println!("about to exit");
            std::process::exit(code);
        }
        _ => println!("{}", serde_json::to_string(&args).unwrap_or_default()),
    }
}
