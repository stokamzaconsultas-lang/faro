//! Configuración leída de variables de entorno (en local, del archivo .env).

use anyhow::{Context, Result};

#[derive(Clone, Debug)]
pub struct Config {
    pub supabase_url: String,
    pub supabase_publishable_key: String,
    pub supabase_secret_key: String,
    pub anthropic_api_key: Option<String>,
    pub groq_api_key: Option<String>,
    pub elevenlabs_api_key: Option<String>,
    pub resend_api_key: Option<String>,
    pub email_remitente: String,
    pub meta_app_secret: Option<String>,
    pub instagram_app_secret: Option<String>,
    pub meta_verify_token: Option<String>,
    pub graph_version: String,
    /// URL pública del deploy (para links en avisos y webhooks de pago). Se puede pisar desde la tabla ajustes.
    pub url_publica: Option<String>,
}

fn opcional(nombre: &str) -> Option<String> {
    std::env::var(nombre).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn requerida(nombre: &str) -> Result<String> {
    opcional(nombre).with_context(|| format!("falta la variable de entorno {nombre}"))
}

impl Config {
    pub fn desde_env() -> Result<Self> {
        let _ = dotenvy::dotenv();
        let url_vercel = opcional("VERCEL_PROJECT_PRODUCTION_URL").map(|h| format!("https://{h}"));
        Ok(Self {
            supabase_url: requerida("SUPABASE_URL")?.trim_end_matches('/').to_string(),
            supabase_publishable_key: requerida("SUPABASE_PUBLISHABLE_KEY")?,
            supabase_secret_key: requerida("SUPABASE_SECRET_KEY")?,
            anthropic_api_key: opcional("ANTHROPIC_API_KEY"),
            groq_api_key: opcional("GROQ_API_KEY"),
            elevenlabs_api_key: opcional("ELEVENLABS_API_KEY"),
            resend_api_key: opcional("RESEND_API_KEY"),
            email_remitente: opcional("EMAIL_REMITENTE").unwrap_or_else(|| "Faro <onboarding@resend.dev>".into()),
            meta_app_secret: opcional("META_APP_SECRET"),
            instagram_app_secret: opcional("INSTAGRAM_APP_SECRET"),
            meta_verify_token: opcional("META_VERIFY_TOKEN"),
            graph_version: opcional("META_GRAPH_VERSION").unwrap_or_else(|| "v23.0".into()),
            url_publica: opcional("URL_PUBLICA").or(url_vercel),
        })
    }
}
