use lsp_server::Connection;
use tracing::info;
use tracing_subscriber::EnvFilter;

use winc_json_lsp::server::JsonLanguageServer;

const USAGE: &str = "\
winc-json-lsp - Lightweight pure-Rust JSON / JSONC Language Server

USAGE:
    winc-json-lsp [OPTIONS]

OPTIONS:
        --stdio       Communicate over stdio (default)
    -V, --version     Print version information
    -h, --help        Print help information";

fn parse_args() {
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--stdio" => {}
            "-V" | "--version" => {
                println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            other => {
                eprintln!("Unknown argument: {other}\n\n{USAGE}");
                std::process::exit(2);
            }
        }
    }
}

fn main() {
    parse_args();

    // Initialize logging. Set RUST_LOG=debug for verbose output.
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("winc_json_lsp=info")),
        )
        .with_writer(std::io::stderr)
        .init();

    info!(
        "{} v{} starting",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION")
    );

    let (connection, io_threads) = Connection::stdio();

    let server = JsonLanguageServer::new(connection);
    server.run();
    drop(server);

    io_threads.join().unwrap();
}
