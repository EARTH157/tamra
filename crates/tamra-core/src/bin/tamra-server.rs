//! Standalone CLI for Tamra 2.0 Rust Core:
//! - `tamra-server serve --port 8765 --token dev` (local HTTP/SSE API for UI dev)
//! - `tamra-server mcp` (read-only stdio JSON-RPC MCP server)
//! - `tamra-server selfcheck` (prints JSON capabilities & version)

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use clap::{Parser, Subcommand};
use serde_json::json;
use tamra_core::{build_router_with_ui, run_stdio_mcp, HttpState, TamraCore};
use uuid::Uuid;

#[derive(Parser)]
#[command(name = "tamra-server", version, about = "Tamra 2.0 Rust Core Server & MCP CLI")]
struct Cli {
    /// Override data directory (defaults to $TAMRA_DATA_DIR or ./.tamra-data).
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the local token-gated HTTP/SSE core API on 127.0.0.1.
    Serve {
        #[arg(long, default_value_t = 8765)]
        port: u16,
        #[arg(long, default_value = "dev")]
        token: String,
        #[arg(long)]
        mcp_token: Option<String>,
        /// Optional built UI directory (e.g. `ui-v2/dist`) served on `/`.
        #[arg(long)]
        ui_dir: Option<PathBuf>,
    },
    /// Run the read-only stdio JSON-RPC MCP server (`list_projects`, `search`).
    Mcp,
    /// Print core capabilities and version as JSON, then exit.
    Selfcheck,
}

fn resolve_data_dir(arg: Option<PathBuf>) -> PathBuf {
    if let Some(p) = arg {
        return p;
    }
    if let Ok(env_p) = std::env::var("TAMRA_DATA_DIR") {
        if !env_p.trim().is_empty() {
            return PathBuf::from(env_p);
        }
    }
    PathBuf::from(".tamra-data")
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "tamra=info,info".into()),
        )
        .init();

    let cli = Cli::parse();
    let data_dir = resolve_data_dir(cli.data_dir);

    match cli.command {
        Commands::Selfcheck => {
            let store = match tamra_store::Store::open_in_memory() {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("selfcheck failed: {e}");
                    std::process::exit(1);
                }
            };
            match store.capabilities() {
                Ok(caps) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "ok": true,
                            "version": env!("CARGO_PKG_VERSION"),
                            "engine": "rust-core",
                            "sqlite_version": caps.sqlite_version,
                            "vec_version": caps.vec_version,
                            "fts5_trigram": caps.fts5_trigram,
                        }))
                        .unwrap()
                    );
                }
                Err(e) => {
                    eprintln!("selfcheck capabilities failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Commands::Mcp => {
            let core = match TamraCore::open(&data_dir) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("failed to open Tamra core: {e}");
                    std::process::exit(1);
                }
            };
            if let Err(e) = run_stdio_mcp(&core) {
                eprintln!("MCP stdio loop error: {e}");
                std::process::exit(1);
            }
        }
        Commands::Serve {
            port,
            token,
            mcp_token,
            ui_dir,
        } => {
            let core = match TamraCore::open(&data_dir) {
                Ok(c) => Arc::new(c),
                Err(e) => {
                    eprintln!("failed to open Tamra core: {e}");
                    std::process::exit(1);
                }
            };
            let ui_token = if token.trim().is_empty() {
                Uuid::new_v4().to_string()
            } else {
                token
            };
            let app = build_router_with_ui(
                HttpState {
                    core,
                    ui_token,
                    mcp_token,
                },
                ui_dir,
            );
            let addr = SocketAddr::from(([127, 0, 0, 1], port));
            tracing::info!(%addr, "tamra-server listening");
            let listener = match tokio::net::TcpListener::bind(addr).await {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("failed to bind {addr}: {e}");
                    std::process::exit(1);
                }
            };
            if let Err(e) = axum::serve(listener, app).await {
                eprintln!("server error: {e}");
                std::process::exit(1);
            }
        }
    }
}
