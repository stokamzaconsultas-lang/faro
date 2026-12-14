//! Integraciones externas: Mercado Pago, tiendas online e iCal.

pub mod mercadopago;
pub mod tiendas;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};

use crate::Estado;

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/api/webhook/mp/{empresa}", post(mercadopago::webhook))
        .route("/ical/{profesional}", get(ical))
}

/// Feed iCal de un profesional. El id (uuid) funciona como token difícil de adivinar.
async fn ical(State(app): State<Estado>, Path(profesional): Path<String>) -> Response {
    let id = profesional.trim_end_matches(".ics");
    if uuid::Uuid::parse_str(id).is_err() {
        return StatusCode::NOT_FOUND.into_response();
    }
    match crate::agenda::ical(&app, id).await {
        Ok(cal) => ([(header::CONTENT_TYPE, "text/calendar; charset=utf-8")], cal).into_response(),
        Err(e) => {
            eprintln!("[ical] {e:#}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
