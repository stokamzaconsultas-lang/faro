//! Canales (WhatsApp, Instagram, Messenger) y plantillas de WhatsApp.

use std::collections::HashMap;

use axum::extract::{Form, Path, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use maud::{Markup, html};
use serde_json::{Value, json};

use super::ui;
use super::{auditar, exigir_admin};
use crate::auth::Sesion;
use crate::error::{AppError, Res};
use crate::modelos::{Bot, Canal};
use crate::{Estado, motor};

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/e/{eid}/canales", get(lista).post(crear))
        .route("/e/{eid}/canales/{id}", post(actualizar))
        .route("/e/{eid}/canales/{id}/borrar", post(borrar))
        .route("/e/{eid}/canales/{id}/sincronizar", post(sincronizar))
        .route("/e/{eid}/canales/{id}/probar", post(probar))
        .route("/e/{eid}/plantillas/{pid}/uso", post(uso_plantilla))
}

type F = Form<HashMap<String, String>>;

fn t(f: &HashMap<String, String>, k: &str) -> String {
    f.get(k).map(|v| v.trim().to_string()).unwrap_or_default()
}

pub const USOS: &[(&str, &str)] = &[
    ("", "—"),
    ("recordatorio", "Recordatorio de turno (nombre, servicio, fecha, hora)"),
    ("lista_espera", "Turno liberado (fecha, hora)"),
    ("seguimiento", "Seguimiento de lead (nombre)"),
    ("encuesta", "Encuesta (empresa)"),
    ("pago", "Pago recibido"),
    ("aviso_encargado", "Aviso al encargado (título, detalle)"),
    ("campana", "Campañas"),
];

async fn lista(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>) -> Res<Markup> {
    exigir_admin(&s, &eid)?;
    let canales: Vec<Canal> = app.db.tabla("canales").eq("empresa_id", &eid).orden("creado", false).lista().await?;
    let bots: Vec<Bot> = app.db.tabla("bots").eq("empresa_id", &eid).lista().await?;
    let plantillas: Vec<Value> = app.db.tabla("plantillas_meta").eq("empresa_id", &eid).orden("nombre", false).lista().await?;
    let url = app.url_publica().await.unwrap_or_else(|| "https://TU-DOMINIO.vercel.app".into());
    let verify = app.cfg.meta_verify_token.clone().unwrap_or_else(|| "(configurá META_VERIFY_TOKEN)".into());

    let selector_bot = |actual: Option<&str>| {
        html! {
            select name="bot_id" {
                option value="" { "Sin bot (lo atiende el equipo)" }
                @for b in &bots { option value=(b.id) selected[actual == Some(b.id.as_str())] { (b.nombre) } }
            }
        }
    };

    Ok(ui::pagina(
        &s,
        Some(&eid),
        "canales",
        "Canales",
        html! {
            div class="tarjeta alerta aviso" {
                b { "Datos para configurar en Meta (Webhooks)" }
                p style="margin:6px 0 0" { "URL de devolución de llamada: " code { (url) "/api/webhook/meta" } }
                p style="margin:4px 0 0" { "Token de verificación: " code { (verify) } }
                p style="margin:4px 0 0" class="ayuda" { "Suscribí el campo " code { "messages" } " (WhatsApp) y " code { "messages" } ", " code { "comments" } " (Instagram)." }
            }
            @for c in &canales {
                div class="tarjeta" {
                    form hx-post={ "/e/" (eid) "/canales/" (c.id) } hx-target="#avisos" class="pila" {
                        div class="fila entre" {
                            h2 style="margin:0" { (match c.tipo.as_str() { "whatsapp" => "🟢 WhatsApp", "instagram" => "🟣 Instagram", "messenger" => "🔵 Messenger", o => o }) " · " (c.nombre) }
                            @if c.activo { (ui::chip("activo", "ok")) } @else { (ui::chip("pausado", "error")) }
                        }
                        small class="suave" { "ID: " code { (c.id_externo) } @if let Some(w) = c.datos["waba_id"].as_str() { " · WABA: " code { (w) } } @if c.token_id.is_some() { " · token guardado ✓" } }
                        div class="columnas" {
                            label { "Nombre" input name="nombre" value=(c.nombre); }
                            label { "Bot que responde" (selector_bot(c.bot_id.as_deref())) }
                            label { "Reemplazar token (opcional)" input type="password" name="token" autocomplete="off" placeholder="Dejar vacío para mantener el actual"; }
                            @if c.tipo == "whatsapp" { label { "WABA ID" input name="waba_id" value=(c.datos["waba_id"].as_str().unwrap_or("")); } }
                        }
                        label class="check" { input type="checkbox" name="activo" checked[c.activo]; span { "Canal activo" } }
                        div class="fila" {
                            button class="btn primario" { "Guardar" }
                            @if c.tipo == "whatsapp" {
                                button type="button" class="btn" hx-post={ "/e/" (eid) "/canales/" (c.id) "/sincronizar" } hx-target="#avisos" { "Traer plantillas de Meta" }
                            }
                            button type="button" class="btn peligro" hx-post={ "/e/" (eid) "/canales/" (c.id) "/borrar" } hx-confirm="¿Borrar este canal? Los chats quedan guardados." { "Borrar" }
                        }
                    }
                    @if c.tipo == "whatsapp" {
                        form hx-post={ "/e/" (eid) "/canales/" (c.id) "/probar" } hx-target="#avisos" class="fila" style="margin-top:10px" {
                            input name="numero" placeholder="Probar: tu número con código de país (ej. 5491155556666)" style="flex:1";
                            button class="btn" { "Enviar hello_world" }
                        }
                    }
                }
            }
            @if canales.is_empty() { (ui::vacio("Todavía no conectaste canales.")) }

            div class="tarjeta" {
                h2 { "Conectar un canal" }
                form method="post" action={ "/e/" (eid) "/canales" } class="pila" {
                    div class="columnas" {
                        label { "Tipo" select name="tipo" {
                            option value="whatsapp" { "WhatsApp" }
                            option value="instagram" { "Instagram" }
                            option value="messenger" { "Messenger (Facebook)" }
                        } }
                        label { "Nombre" input name="nombre" required placeholder="Ej: WhatsApp ventas"; }
                        label { "ID del canal" span class="ayuda" { "WhatsApp: Phone number ID · Instagram: ID de la cuenta · Messenger: ID de la página" } input name="id_externo" required; }
                        label { "WABA ID (solo WhatsApp)" input name="waba_id"; }
                        label { "Token de acceso" span class="ayuda" { "Se guarda cifrado en Vault" } input type="password" name="token" autocomplete="off"; }
                        label { "Bot que responde" (selector_bot(None)) }
                    }
                    div { button class="btn primario" { "Conectar" } }
                }
            }

            @if !plantillas.is_empty() {
                h2 { "Plantillas de WhatsApp" }
                p class="ayuda" { "Las plantillas aprobadas por Meta se usan para escribir fuera de la ventana de 24 h. Asigná para qué se usa cada una; las variables {{1}}, {{2}}... se completan en el orden indicado." }
                div class="tabla-envoltorio" { table {
                    thead { tr { th { "Plantilla" } th { "Estado" } th { "Texto" } th { "Uso" } } }
                    tbody { @for p in &plantillas { tr {
                        td { b { (p["nombre"].as_str().unwrap_or("")) } br; small { (p["idioma"].as_str().unwrap_or("")) " · " (p["categoria"].as_str().unwrap_or("")) } }
                        td { (ui::chip(p["estado"].as_str().unwrap_or(""), if p["estado"] == "APPROVED" { "ok" } else { "aviso" })) }
                        td { small { (cuerpo_plantilla(&p["componentes"])) } }
                        td { form hx-post={ "/e/" (eid) "/plantillas/" (p["id"].as_str().unwrap_or("")) "/uso" } hx-trigger="change" hx-target="#avisos" {
                            select name="uso" { @for (v, t) in USOS { option value=(v) selected[p["uso"].as_str().unwrap_or("") == *v] { (t) } } }
                        } }
                    } } }
                } }
            }
        },
    ))
}

pub fn cuerpo_plantilla(c: &Value) -> String {
    c.as_array()
        .and_then(|a| a.iter().find(|x| x["type"].as_str().map(|t| t.eq_ignore_ascii_case("body")).unwrap_or(false)))
        .and_then(|b| b["text"].as_str())
        .unwrap_or_default()
        .to_string()
}

async fn crear(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let tipo = match t(&f, "tipo").as_str() {
        x @ ("whatsapp" | "instagram" | "messenger") => x.to_string(),
        _ => return Err(AppError::invalido("Tipo inválido")),
    };
    let id_externo: String = t(&f, "id_externo").chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if id_externo.is_empty() {
        return Err(AppError::invalido("Falta el ID del canal."));
    }
    let token_id = match t(&f, "token") {
        tk if tk.is_empty() => None,
        tk => Some(app.db.guardar_secreto(&tk, &format!("canal-{tipo}-{id_externo}")).await?),
    };
    let bot = Some(t(&f, "bot_id")).filter(|b| !b.is_empty());
    let datos = if t(&f, "waba_id").is_empty() { json!({}) } else { json!({ "waba_id": t(&f, "waba_id") }) };
    let c: Value = app
        .db
        .tabla("canales")
        .insertar(json!({ "empresa_id": eid, "tipo": tipo, "nombre": t(&f, "nombre"), "id_externo": id_externo, "bot_id": bot, "token_id": token_id, "datos": datos }))
        .await
        .map_err(|e| if e.to_string().contains("23505") { AppError::invalido("Ese canal ya está conectado (en esta u otra empresa).") } else { e.into() })?;
    auditar(&app, &s, Some(&eid), "crear", "canal", c["id"].as_str().unwrap_or_default(), json!({ "tipo": tipo })).await;
    Ok(Redirect::to(&format!("/e/{eid}/canales")).into_response())
}

async fn canal_de(app: &Estado, eid: &str, id: &str) -> Res<Canal> {
    let c: Option<Canal> = app.db.tabla("canales").eq("id", id).eq("empresa_id", eid).uno().await?;
    c.ok_or_else(AppError::no_encontrado)
}

async fn actualizar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>, Form(f): F) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let c = canal_de(&app, &eid, &id).await?;
    let mut cambios = json!({
        "nombre": t(&f, "nombre"), "bot_id": Some(t(&f, "bot_id")).filter(|b| !b.is_empty()),
        "activo": ui::marcado(&f.get("activo").cloned())
    });
    if c.tipo == "whatsapp" {
        let mut datos = c.datos.clone();
        datos["waba_id"] = json!(t(&f, "waba_id"));
        cambios["datos"] = datos;
    }
    let token = t(&f, "token");
    if !token.is_empty() {
        if let Some(viejo) = &c.token_id {
            app.db.borrar_secreto(viejo).await?;
        }
        cambios["token_id"] = json!(app.db.guardar_secreto(&token, &format!("canal-{}-{}", c.tipo, c.id_externo)).await?);
    }
    app.db.tabla("canales").eq("id", &id).actualizar(cambios).await?;
    // Las conversaciones abiertas siguen al bot del canal.
    app.db.tabla("conversaciones").eq("canal_id", &id).neq("estado", "cerrada").actualizar(json!({ "bot_id": Some(t(&f, "bot_id")).filter(|b| !b.is_empty()) })).await?;
    auditar(&app, &s, Some(&eid), "editar", "canal", &id, json!({ "token_cambiado": !token.is_empty() })).await;
    Ok(Html(ui::aviso_ok("Canal guardado.").into_string()))
}

async fn borrar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let c = canal_de(&app, &eid, &id).await?;
    if let Some(tk) = &c.token_id {
        app.db.borrar_secreto(tk).await?;
    }
    app.db.tabla("canales").eq("id", &id).borrar().await?;
    auditar(&app, &s, Some(&eid), "borrar", "canal", &id, json!({})).await;
    Ok(([("HX-Redirect", format!("/e/{eid}/canales"))], "").into_response())
}

async fn sincronizar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let c = canal_de(&app, &eid, &id).await?;
    let waba = c.datos["waba_id"].as_str().filter(|w| !w.is_empty()).ok_or_else(|| AppError::invalido("Cargá el WABA ID del canal."))?;
    let token = motor::token_canal(&app, &c).await?;
    let lista = crate::meta::whatsapp::plantillas(&app, waba, &token).await?;
    let filas: Vec<Value> = lista
        .iter()
        .map(|p| json!({
            "empresa_id": eid, "canal_id": id, "nombre": p["name"], "idioma": p["language"],
            "categoria": p["category"], "estado": p["status"], "componentes": p["components"]
        }))
        .collect();
    if !filas.is_empty() {
        app.db.tabla("plantillas_meta").upsert::<Value>(Value::Array(filas.clone()), "canal_id,nombre,idioma").await?;
    }
    Ok(([("HX-Redirect", format!("/e/{eid}/canales"))], "").into_response())
}

async fn probar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>, Form(f): F) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let c = canal_de(&app, &eid, &id).await?;
    let numero: String = t(&f, "numero").chars().filter(char::is_ascii_digit).collect();
    if numero.len() < 8 {
        return Err(AppError::invalido("Poné un número con código de país."));
    }
    let token = motor::token_canal(&app, &c).await?;
    let cli = crate::meta::whatsapp::Cliente { app: &app, phone_id: &c.id_externo, token };
    cli.plantilla(&numero, "hello_world", "en_US", &[]).await?;
    Ok(Html(ui::aviso_ok("Enviado. Si te llegó el mensaje, el canal está bien conectado. Respondelo para probar el bot.").into_string()))
}

async fn uso_plantilla(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, pid)): Path<(String, String)>, Form(f): F) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let uso = t(&f, "uso");
    let uso = USOS.iter().map(|u| u.0).find(|u| *u == uso).filter(|u| !u.is_empty());
    if let Some(u) = uso {
        // Un uso por canal: se libera de las demás plantillas.
        let p: Value = app.db.tabla("plantillas_meta").eq("id", &pid).eq("empresa_id", &eid).uno().await?.ok_or_else(AppError::no_encontrado)?;
        if u != "campana" {
            app.db.tabla("plantillas_meta").eq("canal_id", p["canal_id"].as_str().unwrap_or_default()).eq("uso", u).actualizar(json!({ "uso": null })).await?;
        }
    }
    app.db.tabla("plantillas_meta").eq("id", &pid).eq("empresa_id", &eid).actualizar(json!({ "uso": uso })).await?;
    Ok(Html(ui::aviso_ok("Uso de la plantilla actualizado.").into_string()))
}
