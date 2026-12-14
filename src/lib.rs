//! Faro: plataforma de chatbots multiempresa para WhatsApp e Instagram.

pub mod agenda;
pub mod auth;
pub mod config;
pub mod cron;
pub mod db;
pub mod error;
pub mod externos;
pub mod ia;
pub mod meta;
pub mod modelos;
pub mod motor;
pub mod notificar;
pub mod web;

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use axum::Router;

pub use config::Config;
pub use db::Db;

pub const NOMBRE: &str = "Faro";

/// Estado compartido por todas las rutas.
pub struct App {
    pub cfg: Config,
    pub http: reqwest::Client,
    pub db: Db,
    pub auth: auth::Cache,
}

pub type Estado = Arc<App>;

impl App {
    pub fn desde_env() -> Result<Estado> {
        let cfg = Config::desde_env()?;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(90))
            .connect_timeout(Duration::from_secs(10))
            .build()?;
        let db = Db::new(http.clone(), &cfg.supabase_url, &cfg.supabase_secret_key);
        Ok(Arc::new(Self { cfg, http, db, auth: auth::Cache::default() }))
    }

    /// Al arrancar en Vercel, guarda la URL de producción en ajustes (la usa el cron de Supabase).
    pub async fn registrar_url_publica(&self) {
        let Some(url) = self.cfg.url_publica.clone() else { return };
        if std::env::var("VERCEL_ENV").ok().as_deref() != Some("production") {
            return;
        }
        let fila: Option<serde_json::Value> = self.db.tabla("ajustes").select("valor").eq("clave", "url_publica").uno().await.ok().flatten();
        let guardada = fila.and_then(|f| f["valor"].as_str().map(str::to_string));
        // Si alguien la fijó a mano (dominio propio), se respeta.
        if guardada.is_none() {
            let r = self.db.tabla("ajustes").eq("clave", "url_publica").actualizar(serde_json::json!({ "valor": url })).await;
            if let Err(e) = r {
                eprintln!("[ajustes] {e:#}");
            }
        }
    }

    /// URL pública del deploy: la de la tabla ajustes manda; si no, la del entorno.
    pub async fn url_publica(&self) -> Option<String> {
        let v: Option<serde_json::Value> = self
            .db
            .tabla("ajustes")
            .select("valor")
            .eq("clave", "url_publica")
            .uno()
            .await
            .ok()
            .flatten();
        v.and_then(|v| v["valor"].as_str().map(|s| s.trim_end_matches('/').to_string()))
            .or_else(|| self.cfg.url_publica.clone())
    }
}

/// Trabajo en segundo plano que sigue corriendo después de responder.
/// En Vercel usa `wait_until`; en local, `tokio::spawn`.
#[derive(Clone)]
pub enum Fondo {
    Vercel(vercel_runtime::AppState),
    Local,
}

impl Fondo {
    pub fn lanzar<F>(&self, tarea: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        match self {
            Fondo::Vercel(estado) => estado.wait_until(tarea),
            Fondo::Local => {
                tokio::spawn(tarea);
            }
        }
    }
}

pub fn router(app: Estado) -> Router {
    web::rutas(app.clone()).merge(meta::rutas()).merge(cron::rutas()).merge(externos::rutas()).with_state(app)
}
