use std::env;
use std::io;
use std::process;

use ulori_browser_engine::{launch_plan_lines, status_lines, write_status_report};

fn main() {
    if let Err(error) = run() {
        eprintln!("ulori-browser-engine: {error}");
        process::exit(1);
    }
}

fn run() -> io::Result<()> {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("probe") | None => {
            for line in status_lines() {
                println!("{line}");
            }
            let _ = write_status_report("/var/lib/ulori/browser-engine-status.txt");
            Ok(())
        }
        Some("launch") => {
            let url = args
                .next()
                .unwrap_or_else(|| "https://example.com/".to_string());
            for line in launch_plan_lines(&url) {
                println!("{line}");
            }
            Ok(())
        }
        Some("help") | Some("--help") | Some("-h") => {
            print_usage();
            Ok(())
        }
        Some(command) => {
            print_usage();
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("unknown command {command}"),
            ))
        }
    }
}

fn print_usage() {
    println!("usage: ulori-browser-engine [probe|launch <url>]");
}
