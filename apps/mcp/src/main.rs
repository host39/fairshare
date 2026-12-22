//! Fairshare's MCP server for assistants on someone's computer. It speaks MCP over standard input
//! and output and calls a Fairshare server with a personal access token:
//!
//! ```sh
//! FAIRSHARE_URL=https://split.example.com FAIRSHARE_TOKEN=... fairshare-mcp
//! ```

mod config;
mod https;

use std::error::Error;
use std::process::ExitCode;
use std::sync::Arc;

use fairshare_mcp::FairshareMcp;
use rmcp::ServiceExt;
use rmcp::transport::stdio;

use crate::config::Config;
use crate::https::Https;

#[tokio::main]
async fn main() -> ExitCode {
    // Standard output carries the protocol, so the log goes to standard error.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error = %error, "mcp.stopped");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn Error + Send + Sync>> {
    let config = Config::load()?;
    if config.is_exposed() {
        tracing::warn!(
            "mcp.config.url.unencrypted: FAIRSHARE_URL uses http, so the token travels unencrypted"
        );
    }
    let server = Https::new(config.url)?;
    let tools = FairshareMcp::with_token(Arc::new(server), &config.token);
    let running = tools.serve(stdio()).await?;
    let stop = running.cancellation_token();
    let waiting = running.waiting();
    tokio::pin!(waiting);
    tokio::select! {
        ended = &mut waiting => {
            ended?;
        }
        _ = tokio::signal::ctrl_c() => stop.cancel(),
    }
    Ok(())
}
