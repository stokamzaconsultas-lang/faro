//! Servidor local de desarrollo: `cargo run --bin dev` → http://localhost:3000

use axum::extract::Request;
use axum::middleware::{self, Next};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let app = faro::App::desde_env()?;
    let router = faro::router(app).layer(middleware::from_fn(|mut req: Request, next: Next| async move {
        req.extensions_mut().insert(faro::Fondo::Local);
        next.run(req).await
    }));
    let puerto = std::env::var("PORT").unwrap_or_else(|_| "3000".into());
    let oyente = tokio::net::TcpListener::bind(format!("0.0.0.0:{puerto}")).await?;
    println!("Faro en http://localhost:{puerto}");
    axum::serve(oyente, router).await?;
    Ok(())
}
