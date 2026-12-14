//! Meta: webhooks entrantes (WhatsApp, Instagram, Messenger) y envío de mensajes.

pub mod instagram;
pub mod whatsapp;

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Extension, Router};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::Value;
use sha2::Sha256;

use crate::{Estado, Fondo};

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/api/webhook/meta", get(verificar).post(recibir))
        .route("/api/webhook/instagram", get(verificar).post(recibir))
}

/// Mensaje entrante normalizado, venga del canal que venga.
#[derive(Clone, Debug, Default)]
pub struct Entrante {
    pub canal_tipo: String,
    /// phone_number_id (WA), id de la cuenta de IG o de la página.
    pub canal_externo: String,
    pub contacto_externo: String,
    pub nombre: Option<String>,
    pub telefono: Option<String>,
    pub meta_id: String,
    pub tipo: String,
    pub texto: Option<String>,
    pub media: Option<Value>,
    pub datos: Option<Value>,
    /// Mensaje enviado por el negocio desde la app oficial (no por Faro).
    pub eco: bool,
}

/// Comentario público en Instagram.
#[derive(Clone, Debug)]
pub struct Comentario {
    pub canal_externo: String,
    pub comentario_id: String,
    pub autor_id: String,
    pub autor_usuario: Option<String>,
    pub texto: String,
}

/// Cambio de estado de un mensaje enviado (entregado, leído, fallido).
#[derive(Clone, Debug)]
pub struct EstadoMensaje {
    pub meta_id: String,
    pub estado: String,
    pub error: Option<String>,
}

#[derive(Deserialize)]
struct Verificacion {
    #[serde(rename = "hub.mode")]
    modo: Option<String>,
    #[serde(rename = "hub.verify_token")]
    token: Option<String>,
    #[serde(rename = "hub.challenge")]
    desafio: Option<String>,
}

async fn verificar(State(app): State<Estado>, Query(q): Query<Verificacion>) -> impl IntoResponse {
    let esperado = app.cfg.meta_verify_token.as_deref();
    if q.modo.as_deref() == Some("subscribe") && esperado.is_some() && q.token.as_deref() == esperado {
        (StatusCode::OK, q.desafio.unwrap_or_default())
    } else {
        (StatusCode::FORBIDDEN, String::new())
    }
}

/// Valida X-Hub-Signature-256 con el secreto de la app de Meta o el de Instagram.
fn firma_valida(app: &Estado, headers: &HeaderMap, cuerpo: &[u8]) -> bool {
    let secretos: Vec<&str> = [app.cfg.meta_app_secret.as_deref(), app.cfg.instagram_app_secret.as_deref()].into_iter().flatten().collect();
    if secretos.is_empty() {
        eprintln!("[webhook] ATENCIÓN: sin META_APP_SECRET, no se valida la firma");
        return true;
    }
    let Some(firma) = headers.get("x-hub-signature-256").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("sha256=")) else {
        return false;
    };
    let Ok(firma) = hex::decode(firma) else { return false };
    secretos.iter().any(|s| {
        let mut mac = Hmac::<Sha256>::new_from_slice(s.as_bytes()).expect("hmac");
        mac.update(cuerpo);
        mac.verify_slice(&firma).is_ok()
    })
}

async fn recibir(State(app): State<Estado>, Extension(fondo): Extension<Fondo>, headers: HeaderMap, cuerpo: Bytes) -> StatusCode {
    if !firma_valida(&app, &headers, &cuerpo) {
        eprintln!("[webhook] firma inválida");
        return StatusCode::UNAUTHORIZED;
    }
    let Ok(v) = serde_json::from_slice::<Value>(&cuerpo) else {
        return StatusCode::BAD_REQUEST;
    };
    let (entrantes, comentarios, estados) = match v["object"].as_str() {
        Some("whatsapp_business_account") => whatsapp::parsear(&v),
        Some("instagram") => instagram::parsear(&v, "instagram"),
        Some("page") => instagram::parsear(&v, "messenger"),
        _ => (vec![], vec![], vec![]),
    };
    for e in estados {
        crate::motor::actualizar_estado(&app, e).await;
    }
    for e in entrantes {
        if let Err(err) = crate::motor::recibir(&app, &fondo, e).await {
            eprintln!("[webhook] {err:#}");
        }
    }
    for c in comentarios {
        let app = app.clone();
        fondo.lanzar(async move {
            if let Err(err) = crate::motor::comentario(&app, c).await {
                eprintln!("[comentario] {err:#}");
            }
        });
    }
    StatusCode::OK
}
