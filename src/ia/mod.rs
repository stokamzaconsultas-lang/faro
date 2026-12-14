//! Inteligencia: Claude (respuestas y herramientas), voz (Groq/ElevenLabs) y tareas auxiliares.

pub mod claude;
pub mod herramientas;
pub mod mcp;
pub mod prompt;
pub mod turno;
pub mod voz;

use serde_json::{Value, json};

use crate::Estado;

/// Registra un consumo para métricas y topes de gasto.
pub async fn registrar_uso(app: &Estado, empresa: &str, bot: Option<&str>, proveedor: &str, modelo: &str, detalle: Value, costo: f64) {
    let r = app
        .db
        .tabla("uso")
        .insertar_varios(json!({
            "empresa_id": empresa, "bot_id": bot, "proveedor": proveedor,
            "modelo": modelo, "detalle": detalle, "costo_usd": costo
        }))
        .await;
    if let Err(e) = r {
        eprintln!("[uso] {e:#}");
    }
}
