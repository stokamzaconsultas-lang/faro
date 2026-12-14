//! Mercado Pago: links de pago (Checkout Pro) y confirmación por webhook.

use anyhow::{Result, anyhow};
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::Utc;
use serde_json::{Value, json};

use crate::Estado;
use crate::modelos::Empresa;

async fn token(app: &Estado, empresa: &str) -> Result<Option<String>> {
    let integ: Option<Value> = app.db.tabla("integraciones").eq("empresa_id", empresa).eq("tipo", "mercadopago").eq("activa", true).uno().await?;
    match integ.and_then(|i| i["secreto_id"].as_str().map(str::to_string)) {
        Some(id) => app.db.leer_secreto(&id).await,
        None => Ok(None),
    }
}

/// Registra el pago pendiente y devuelve el link. `None` si la empresa no configuró Mercado Pago.
pub async fn crear_cobro(app: &Estado, empresa: &Empresa, contacto: Option<&str>, concepto: &str, monto: f64, ref_tipo: &str, ref_id: &str) -> Result<Option<String>> {
    let Some(tk) = token(app, &empresa.id).await? else {
        return Ok(None);
    };
    let pago: Value = app
        .db
        .tabla("pagos")
        .insertar(json!({
            "empresa_id": empresa.id, "contacto_id": contacto, "concepto": concepto, "referencia_tipo": ref_tipo,
            "referencia_id": ref_id, "monto": monto, "moneda": empresa.moneda
        }))
        .await?;
    let pago_id = pago["id"].as_str().unwrap_or_default().to_string();
    let url = app.url_publica().await.ok_or_else(|| anyhow!("falta configurar la URL pública (ajustes → url_publica)"))?;
    let vence = (Utc::now() + chrono::Duration::hours(2)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let pref: Value = app
        .http
        .post("https://api.mercadopago.com/checkout/preferences")
        .bearer_auth(&tk)
        .json(&json!({
            "items": [{ "title": concepto, "quantity": 1, "unit_price": (monto * 100.0).round() / 100.0, "currency_id": empresa.moneda }],
            "external_reference": pago_id,
            "notification_url": format!("{url}/api/webhook/mp/{}", empresa.id),
            "expires": true,
            "expiration_date_to": vence,
            "statement_descriptor": empresa.nombre.chars().take(22).collect::<String>()
        }))
        .send()
        .await?
        .json()
        .await?;
    let link = pref["init_point"].as_str().ok_or_else(|| anyhow!("Mercado Pago: {}", pref["message"].as_str().unwrap_or("error al crear el link")))?;
    app.db.tabla("pagos").eq("id", &pago_id).actualizar(json!({ "preferencia_id": pref["id"], "link": link })).await?;
    if ref_tipo == "turno" {
        app.db.tabla("turnos").eq("id", ref_id).actualizar(json!({ "pago_id": pago_id })).await?;
    } else if ref_tipo == "pedido" {
        app.db.tabla("pedidos").eq("id", ref_id).actualizar(json!({ "pago_id": pago_id })).await?;
    }
    Ok(Some(link.to_string()))
}

/// Notificación de Mercado Pago. Se consulta el pago a la API (fuente de verdad) antes de confirmar.
pub async fn webhook(State(app): State<Estado>, Path(empresa): Path<String>, Query(q): Query<Value>, cuerpo: Option<Json<Value>>) -> StatusCode {
    let cuerpo = cuerpo.map(|c| c.0).unwrap_or_default();
    let tipo = cuerpo["type"].as_str().or(q["type"].as_str()).or(q["topic"].as_str()).unwrap_or_default().to_string();
    let id = cuerpo["data"]["id"].as_str().map(str::to_string).or_else(|| cuerpo["data"]["id"].as_i64().map(|n| n.to_string())).or(q["data.id"].as_str().map(str::to_string)).or(q["id"].as_str().map(str::to_string));
    if tipo != "payment" {
        return StatusCode::OK;
    }
    let Some(id) = id else { return StatusCode::OK };
    if let Err(e) = confirmar(&app, &empresa, &id).await {
        eprintln!("[mercadopago] {e:#}");
    }
    StatusCode::OK
}

async fn confirmar(app: &Estado, empresa_id: &str, pago_mp: &str) -> Result<()> {
    let tk = token(app, empresa_id).await?.ok_or_else(|| anyhow!("sin token de Mercado Pago"))?;
    let p: Value = app.http.get(format!("https://api.mercadopago.com/v1/payments/{pago_mp}")).bearer_auth(tk).send().await?.json().await?;
    let referencia = p["external_reference"].as_str().unwrap_or_default();
    let estado = match p["status"].as_str().unwrap_or_default() {
        "approved" => "aprobado",
        "rejected" | "cancelled" => "rechazado",
        _ => return Ok(()),
    };
    let pago: Value = app.db.tabla("pagos").eq("id", referencia).eq("empresa_id", empresa_id).uno().await?.ok_or_else(|| anyhow!("pago {referencia} inexistente"))?;
    if pago["estado"] == "aprobado" {
        return Ok(());
    }
    app.db.tabla("pagos").eq("id", referencia).actualizar(json!({ "estado": estado, "externo_id": pago_mp })).await?;
    if estado != "aprobado" {
        return Ok(());
    }
    let ref_id = pago["referencia_id"].as_str().unwrap_or_default();
    let contacto = pago["contacto_id"].as_str().unwrap_or_default();
    let texto = match pago["referencia_tipo"].as_str() {
        Some("turno") => {
            app.db.tabla("turnos").eq("id", ref_id).eq("estado", "pendiente_pago").actualizar(json!({ "estado": "confirmado" })).await?;
            "¡Recibimos tu pago! Tu turno quedó confirmado ✅"
        }
        Some("pedido") => {
            app.db.tabla("pedidos").eq("id", ref_id).eq("estado", "nuevo").actualizar(json!({ "estado": "confirmado" })).await?;
            "¡Recibimos tu pago! Ya estamos con tu pedido ✅"
        }
        _ => "¡Recibimos tu pago! ✅",
    };
    if !contacto.is_empty() {
        let _ = crate::motor::enviar_proactivo(app, empresa_id, contacto, texto, "pago", vec![]).await;
    }
    crate::notificar::evento(app, empresa_id, "pago.aprobado", json!({ "pago": pago })).await;
    Ok(())
}
