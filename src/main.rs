use std::env;
use std::net::SocketAddr;

use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

use vitifield_rs::config::AppConfig;
use vitifield_rs::db::Database;
use vitifield_rs::{build_app, build_http_client, mcp};

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().collect();
    let mcp_stdio = args.iter().any(|a| a == "--mcp-stdio");

    let cfg = AppConfig::from_env();
    let db = Database::open(&cfg.db_path).expect("Falha ao inicializar banco SQLite");

    if mcp_stdio {
        let http = build_http_client();
        if let Err(e) = mcp::run_stdio_server(db, http, cfg).await {
            eprintln!("Erro no servidor MCP stdio: {e}");
            std::process::exit(1);
        }
        return;
    }

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();

    let addr: SocketAddr = format!("{}:{}", cfg.host, cfg.port)
        .parse()
        .expect("Endereco host:port invalido");
    let app = build_app(db, cfg.clone());

    tracing::info!(
        "VitiField Pro (Rust/Axum) rodando em http://{} | WebGIS: / | API: /api/v1/health | MCP HTTP: POST /mcp",
        addr
    );

    let listener = TcpListener::bind(addr).await.expect("Falha ao abrir porta TCP");
    axum::serve(listener, app).await.expect("Erro no servidor Axum");
}
