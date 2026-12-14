//! Mejora continua: bandeja de aprendizaje y escenarios de prueba.

use std::collections::HashMap;

use axum::extract::{Form, Path, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use chrono::Utc;
use maud::{Markup, html};
use serde_json::{Value, json};

use super::ui::{self, lineas};
use super::{auditar, exigir_admin};
use crate::auth::Sesion;
use crate::error::{AppError, Res};
use crate::ia::claude;
use crate::modelos::Bot;
use crate::{Estado, motor};

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/e/{eid}/aprendizaje", get(pagina))
        .route("/e/{eid}/aprendizaje/{id}/responder", post(responder))
        .route("/e/{eid}/aprendizaje/{id}/descartar", post(descartar))
        .route("/e/{eid}/escenarios", post(crear_escenario))
        .route("/e/{eid}/escenarios/{id}/correr", post(correr))
        .route("/e/{eid}/escenarios/{id}/borrar", post(borrar_escenario))
}

async fn pagina(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>) -> Res<Markup> {
    exigir_admin(&s, &eid)?;
    let pendientes: Vec<Value> = app.db.tabla("aprendizaje").select("*,bots(nombre)").eq("empresa_id", &eid).eq("estado", "pendiente").orden("creada", true).limite(100).lista().await?;
    let escenarios: Vec<Value> = app.db.tabla("escenarios").select("*,bots(nombre)").eq("empresa_id", &eid).orden("nombre", false).lista().await?;
    let bots: Vec<Bot> = app.db.tabla("bots").eq("empresa_id", &eid).lista().await?;
    let malas = app.db.tabla("mensajes").eq("empresa_id", &eid).eq("calificacion", -1).contar().await?;
    let s_ = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();

    Ok(ui::pagina(
        &s,
        Some(&eid),
        "aprendizaje",
        "Aprendizaje",
        html! {
            h2 { "Preguntas que el bot no supo responder" }
            p class="ayuda" { "Escribí la respuesta una vez y se agrega a la información del bot: la próxima vez la sabe." }
            @if pendientes.is_empty() { (ui::vacio("No hay preguntas pendientes 🎉")) }
            div class="pila" { @for p in &pendientes {
                form class="tarjeta pila" hx-post={ "/e/" (eid) "/aprendizaje/" (s_(p, "id")) "/responder" } hx-target="this" hx-swap="outerHTML" style="margin:0" {
                    div class="fila entre" {
                        b { "❓ " (s_(p, "pregunta")) }
                        small class="suave" { (p["bots"]["nombre"].as_str().unwrap_or("")) }
                    }
                    textarea name="respuesta" placeholder="La respuesta correcta…" required {}
                    div class="fila" {
                        button class="btn chico primario" { "Enseñar al bot" }
                        button type="button" class="btn chico" hx-post={ "/e/" (eid) "/aprendizaje/" (s_(p, "id")) "/descartar" } hx-target="closest form" hx-swap="outerHTML" { "Descartar" }
                        @if let Some(c) = p["conversacion_id"].as_str() { a class="btn chico" href={ "/e/" (eid) "/bandeja?c=" (c) } { "Ver chat" } }
                    }
                }
            } }
            @if malas > 0 { p class="ayuda" { "Hay " (malas) " respuestas marcadas como malas en la bandeja: revisalas para ajustar instrucciones o información." } }

            h2 style="margin-top:28px" { "Escenarios de prueba" }
            p class="ayuda" { "Guardá situaciones típicas y qué debería pasar. Después de cada cambio en el bot, corrélos para verificar que nada se rompió (usa IA y consume un poco de crédito)." }
            div class="pila" { @for e in &escenarios {
                @let r = &e["ultimo_resultado"];
                div class="tarjeta" style="margin:0" {
                    div class="fila entre" {
                        b { (s_(e, "nombre")) } small class="suave" { (e["bots"]["nombre"].as_str().unwrap_or("")) }
                    }
                    small class="suave" { "Cliente: " (e["mensajes"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" → ")).unwrap_or_default()) }
                    br; small { "Esperado: " (s_(e, "criterio")) }
                    div id={ "res-" (s_(e, "id")) } { @if !r.is_null() { (resultado_html(r)) } }
                    div class="fila" style="margin-top:8px" {
                        button class="btn chico primario" hx-post={ "/e/" (eid) "/escenarios/" (s_(e, "id")) "/correr" } hx-target={ "#res-" (s_(e, "id")) } hx-indicator="this" { "▶ Correr" }
                        button class="btn chico peligro" hx-post={ "/e/" (eid) "/escenarios/" (s_(e, "id")) "/borrar" } hx-confirm="¿Borrar escenario?" { "Borrar" }
                    }
                }
            } }
            details class="bloque" style="margin-top:12px" {
                summary { "Nuevo escenario" }
                form class="cuerpo" method="post" action={ "/e/" (eid) "/escenarios" } {
                    div class="columnas" {
                        label { "Nombre" input name="nombre" required placeholder="Pide turno un feriado"; }
                        label { "Bot" select name="bot_id" { @for b in &bots { option value=(b.id) { (b.nombre) } } } }
                    }
                    label { "Mensajes del cliente (uno por línea, en orden)" textarea name="mensajes" required placeholder="Hola\nQuiero turno para el 25 de diciembre" {} }
                    label { "¿Qué debería pasar?" textarea name="criterio" required placeholder="Le explica que ese día está cerrado y ofrece otra fecha" {} }
                    div { button class="btn" { "Guardar escenario" } }
                }
            }
        },
    ))
}

fn resultado_html(r: &Value) -> Markup {
    let ok = r["aprobado"].as_bool().unwrap_or(false);
    html! {
        div class={ "alerta " @if ok { "ok" } @else { "error" } } style="margin:8px 0 0" {
            b { @if ok { "✓ Aprobado" } @else { "✗ No cumple" } } " — " (r["explicacion"].as_str().unwrap_or(""))
            details { summary { "Ver conversación" } pre style="white-space:pre-wrap;font-size:.85rem" { (r["transcripcion"].as_str().unwrap_or("")) } }
        }
    }
}

async fn responder(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>, Form(f): Form<HashMap<String, String>>) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let respuesta = f.get("respuesta").map(|x| x.trim().to_string()).unwrap_or_default();
    if respuesta.is_empty() {
        return Err(AppError::invalido("Escribí la respuesta."));
    }
    let p: Value = app.db.tabla("aprendizaje").eq("id", &id).eq("empresa_id", &eid).uno().await?.ok_or_else(AppError::no_encontrado)?;
    if let Some(bot_id) = p["bot_id"].as_str() {
        let bot = motor::bot(&app, bot_id).await?;
        let mut info = bot.info_negocio.clone();
        if !info.contains("## Preguntas frecuentes") {
            info.push_str("\n\n## Preguntas frecuentes");
        }
        info.push_str(&format!("\nP: {}\nR: {respuesta}", p["pregunta"].as_str().unwrap_or_default()));
        app.db.tabla("bots").eq("id", bot_id).actualizar(json!({ "info_negocio": info })).await?;
    }
    app.db.tabla("aprendizaje").eq("id", &id).actualizar(json!({ "respuesta": respuesta, "estado": "respondida" })).await?;
    auditar(&app, &s, Some(&eid), "enseñar", "aprendizaje", &id, json!({})).await;
    Ok(Html(ui::aviso_ok("Listo, el bot ya lo sabe.").into_string()))
}

async fn descartar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    app.db.tabla("aprendizaje").eq("id", &id).eq("empresa_id", &eid).actualizar(json!({ "estado": "descartada" })).await?;
    Ok(Html(String::new()))
}

async fn crear_escenario(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): Form<HashMap<String, String>>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let t = |k: &str| f.get(k).map(|v| v.trim().to_string()).unwrap_or_default();
    app.db
        .tabla("escenarios")
        .insertar_varios(json!({ "empresa_id": eid, "bot_id": t("bot_id"), "nombre": t("nombre"), "mensajes": lineas(&t("mensajes")), "criterio": t("criterio") }))
        .await?;
    Ok(Redirect::to(&format!("/e/{eid}/aprendizaje")).into_response())
}

async fn borrar_escenario(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    app.db.tabla("escenarios").eq("id", &id).eq("empresa_id", &eid).borrar().await?;
    Ok(([("HX-Redirect", format!("/e/{eid}/aprendizaje"))], "").into_response())
}

/// Corre un escenario: conversación de prueba aislada + evaluación con IA.
async fn correr(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let e: Value = app.db.tabla("escenarios").eq("id", &id).eq("empresa_id", &eid).uno().await?.ok_or_else(AppError::no_encontrado)?;
    let bot = motor::bot(&app, e["bot_id"].as_str().unwrap_or_default()).await?;
    // Usuario ficticio por escenario para no pisar el probador de nadie.
    let conv = motor::conversacion_prueba(&app, &bot, &format!("escenario-{id}"), true).await?;
    for m in Bot::lista(&e["mensajes"]) {
        motor::probar(&app, &conv, &m).await?;
    }
    let transcripcion = motor::transcripcion(&app, &conv.id, 100).await?;
    let veredicto = claude::texto(
        &app,
        &eid,
        Some(&bot.id),
        claude::HAIKU,
        "Evaluás si un chatbot de atención cumplió lo esperado en una prueba. Respondé SOLO un JSON: {\"aprobado\": true|false, \"explicacion\": \"una oración\"}.",
        &format!("Lo esperado: {}\n\nConversación:\n{transcripcion}", e["criterio"].as_str().unwrap_or_default()),
        500,
    )
    .await?;
    let v: Value = serde_json::from_str(veredicto.trim().trim_start_matches("```json").trim_end_matches("```").trim()).unwrap_or(json!({ "aprobado": false, "explicacion": veredicto }));
    let resultado = json!({ "aprobado": v["aprobado"], "explicacion": v["explicacion"], "transcripcion": transcripcion });
    app.db.tabla("escenarios").eq("id", &id).actualizar(json!({ "ultimo_resultado": resultado, "ultima_corrida": Utc::now().to_rfc3339() })).await?;
    // Limpieza de la conversación de prueba del escenario.
    app.db.tabla("conversaciones").eq("id", &conv.id).borrar().await.ok();
    Ok(Html(resultado_html(&resultado).into_string()))
}
