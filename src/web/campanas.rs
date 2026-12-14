//! Campañas masivas por WhatsApp con plantillas aprobadas.

use std::collections::HashMap;

use axum::extract::{Form, Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use chrono::Utc;
use maud::{Markup, html};
use serde_json::{Value, json};

use super::ui::{self, lineas};
use super::{auditar, exigir_admin};
use crate::auth::Sesion;
use crate::error::{AppError, Res};
use crate::{Estado, agenda, motor};

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/e/{eid}/campanas", get(lista).post(crear))
        .route("/e/{eid}/campanas/{id}/cancelar", post(cancelar))
}

async fn lista(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>) -> Res<Markup> {
    exigir_admin(&s, &eid)?;
    let empresa = motor::empresa(&app, &eid).await?;
    let campanas: Vec<Value> = app.db.tabla("campanas").eq("empresa_id", &eid).orden("creada", true).limite(50).lista().await?;
    let plantillas: Vec<Value> = app.db.tabla("plantillas_meta").select("canal_id,nombre,idioma,estado,componentes,canales(nombre)").eq("empresa_id", &eid).eq("estado", "APPROVED").lista().await?;
    let etiquetas: Vec<Value> = app.db.tabla("contactos").select("etiquetas").eq("empresa_id", &eid).neq("etiquetas", "{}").limite(2000).lista().await?;
    let mut todas: Vec<String> = etiquetas.iter().flat_map(|e| e["etiquetas"].as_array().cloned().unwrap_or_default()).filter_map(|x| x.as_str().map(str::to_string)).collect();
    todas.sort();
    todas.dedup();
    let tz = empresa.tz();

    Ok(ui::pagina(
        &s,
        Some(&eid),
        "campanas",
        "Campañas",
        html! {
            div class="alerta aviso" { "Las campañas usan plantillas de marketing aprobadas por Meta (que se cobran por mensaje) y solo se envían a contactos que no pidieron la baja. Si alguien responde BAJA, deja de recibirlas." }
            @if plantillas.is_empty() {
                (ui::vacio("No hay plantillas aprobadas. Creálas en el Administrador de WhatsApp de Meta y traelas desde Canales."))
            } @else {
                details class="bloque" open {
                    summary { "Nueva campaña" }
                    form class="cuerpo" method="post" action={ "/e/" (eid) "/campanas" } {
                        div class="columnas" {
                            label { "Nombre" input name="nombre" required placeholder="Promo invierno"; }
                            label { "Plantilla" select name="plantilla" required {
                                @for p in &plantillas {
                                    option value={ (p["canal_id"].as_str().unwrap_or("")) "|" (p["nombre"].as_str().unwrap_or("")) "|" (p["idioma"].as_str().unwrap_or("")) } {
                                        (p["nombre"].as_str().unwrap_or("")) " (" (p["idioma"].as_str().unwrap_or("")) ") — " (p["canales"]["nombre"].as_str().unwrap_or(""))
                                    }
                                }
                            } }
                        }
                        label { "Variables de la plantilla" span class="ayuda" { "Una por línea, en orden ({{1}}, {{2}}…). Podés usar {nombre}." } textarea name="variables" {} }
                        label { "Enviar a contactos con estas etiquetas (vacío = todos)" span class="ayuda" { "Separadas por coma. Existentes: " (todas.join(", ")) } input name="etiquetas"; }
                        label { "Programar para (vacío = ahora)" input type="datetime-local" name="programada"; }
                        div { button class="btn primario" onclick="return confirm('¿Confirmás el envío de la campaña?')" { "Crear campaña" } }
                    }
                }
            }
            @if !campanas.is_empty() {
                div class="tabla-envoltorio" { table {
                    thead { tr { th { "Campaña" } th { "Estado" } th { "Progreso" } th { "Programada" } th {} } }
                    tbody { @for c in &campanas { tr {
                        td { b { (c["nombre"].as_str().unwrap_or("")) } br; small class="suave" { (c["plantilla"].as_str().unwrap_or("")) } }
                        td { (ui::chip(c["estado"].as_str().unwrap_or(""), match c["estado"].as_str() { Some("terminada") => "ok", Some("enviando") => "info", Some("cancelada") => "error", _ => "aviso" })) }
                        td { (c["enviados"]) " / " (c["total"]) @if c["fallidos"].as_i64().unwrap_or(0) > 0 { " · " span style="color:var(--error)" { (c["fallidos"]) " fallidos" } } }
                        td { small { (c["programada_para"].as_str().and_then(|x| x.parse().ok()).map(|x| ui::fecha_hora(x, tz)).unwrap_or_default()) } }
                        td { @if c["estado"] == "programada" || c["estado"] == "enviando" {
                            form method="post" action={ "/e/" (eid) "/campanas/" (c["id"].as_str().unwrap_or("")) "/cancelar" } { button class="btn chico peligro" { "Cancelar" } }
                        } }
                    } } }
                } }
            }
        },
    ))
}

async fn crear(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): Form<HashMap<String, String>>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let t = |k: &str| f.get(k).map(|v| v.trim().to_string()).unwrap_or_default();
    let partes: Vec<String> = t("plantilla").split('|').map(str::to_string).collect();
    let [canal, plantilla, idioma] = partes.as_slice() else {
        return Err(AppError::invalido("Elegí una plantilla."));
    };
    let empresa = motor::empresa(&app, &eid).await?;
    let programada = if t("programada").is_empty() { Utc::now() } else { agenda::parsear_local(&empresa, &t("programada"))? };
    let etiquetas: Vec<String> = t("etiquetas").split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect();
    let c: Value = app
        .db
        .tabla("campanas")
        .insertar(json!({
            "empresa_id": eid, "canal_id": canal, "nombre": t("nombre"), "plantilla": plantilla, "idioma": idioma,
            "variables": lineas(&t("variables")), "segmento": { "etiquetas": etiquetas },
            "estado": "programada", "programada_para": programada.to_rfc3339()
        }))
        .await?;
    auditar(&app, &s, Some(&eid), "crear", "campana", c["id"].as_str().unwrap_or_default(), json!({ "plantilla": plantilla })).await;
    Ok(Redirect::to(&format!("/e/{eid}/campanas")).into_response())
}

async fn cancelar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    app.db.tabla("campanas").eq("id", &id).eq("empresa_id", &eid).actualizar(json!({ "estado": "cancelada" })).await?;
    Ok(Redirect::to(&format!("/e/{eid}/campanas")).into_response())
}
