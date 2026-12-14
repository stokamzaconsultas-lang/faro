//! Integraciones: herramientas API, conectores MCP, webhooks, Mercado Pago, tiendas y Google Sheets.

use std::collections::HashMap;

use axum::extract::{Form, Path, State};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use maud::{Markup, html};
use serde_json::{Value, json};

use super::ui::{self, lineas};
use super::{auditar, exigir_admin};
use crate::auth::Sesion;
use crate::error::{AppError, Res};
use crate::modelos::Bot;
use crate::{Estado, ia};

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/e/{eid}/integraciones", get(pagina))
        .route("/e/{eid}/integraciones/herramientas", post(guardar_herramienta))
        .route("/e/{eid}/integraciones/mcp", post(guardar_mcp))
        .route("/e/{eid}/integraciones/mcp/{id}/actualizar", post(actualizar_mcp))
        .route("/e/{eid}/integraciones/mcp/{id}/permitidas", post(permitidas_mcp))
        .route("/e/{eid}/integraciones/webhooks", post(guardar_webhook))
        .route("/e/{eid}/integraciones/servicio/{tipo}", post(guardar_servicio))
        .route("/e/{eid}/integraciones/{tabla}/{id}/borrar", post(borrar))
}

type F = Form<HashMap<String, String>>;

fn t(f: &HashMap<String, String>, k: &str) -> String {
    f.get(k).map(|v| v.trim().to_string()).unwrap_or_default()
}

const EVENTOS: &[(&str, &str)] = &[
    ("lead.creado", "Lead nuevo"),
    ("turno.creado", "Turno reservado"),
    ("pedido.creado", "Pedido nuevo"),
    ("pago.aprobado", "Pago aprobado"),
    ("conversacion.derivada", "Chat derivado a una persona"),
];

const APPS_SCRIPT: &str = r#"function doPost(e) {
  var hoja = SpreadsheetApp.getActiveSpreadsheet().getSheetByName('Faro') ||
             SpreadsheetApp.getActiveSpreadsheet().insertSheet('Faro');
  var d = JSON.parse(e.postData.contents);
  if (hoja.getLastRow() === 0) hoja.appendRow(['Fecha', 'Evento', 'Datos']);
  hoja.appendRow([d.fecha, d.evento, JSON.stringify(d.datos)]);
  return ContentService.createTextOutput('ok');
}"#;

async fn pagina(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>) -> Res<Markup> {
    exigir_admin(&s, &eid)?;
    let bots: Vec<Bot> = app.db.tabla("bots").eq("empresa_id", &eid).lista().await?;
    let herramientas: Vec<Value> = app.db.tabla("herramientas").eq("empresa_id", &eid).orden("nombre", false).lista().await?;
    let mcps: Vec<Value> = app.db.tabla("conectores_mcp").eq("empresa_id", &eid).orden("nombre", false).lista().await?;
    let hooks: Vec<Value> = app.db.tabla("webhooks_salientes").eq("empresa_id", &eid).lista().await?;
    let servicios: Vec<Value> = app.db.tabla("integraciones").eq("empresa_id", &eid).lista().await?;
    let servicio = |tipo: &str| servicios.iter().find(|x| x["tipo"] == tipo).cloned();
    let tienda = servicios.iter().find(|x| ["tiendanube", "shopify", "woocommerce"].contains(&x["tipo"].as_str().unwrap_or_default())).cloned();
    let url = app.url_publica().await.unwrap_or_default();
    let s_ = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();

    let selector_bot = |actual: Option<&str>| {
        html! { select name="bot_id" {
            option value="" { "Todos los bots" }
            @for b in &bots { option value=(b.id) selected[actual == Some(b.id.as_str())] { (b.nombre) } }
        } }
    };

    let form_herramienta = |h: Option<&Value>| {
        let params = h
            .and_then(|h| h["parametros"].as_array())
            .map(|a| {
                a.iter()
                    .map(|p| format!("{} | {} | {} | {}", s_(p, "nombre"), s_(p, "tipo"), s_(p, "descripcion"), if p["requerido"].as_bool().unwrap_or(false) { "si" } else { "no" }))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        html! {
            form class="tarjeta pila" hx-post={ "/e/" (eid) "/integraciones/herramientas" } hx-target="#avisos" style="margin:0" {
                @if let Some(h) = h { input type="hidden" name="id" value=(s_(h, "id")); }
                div class="columnas" {
                    label { "Nombre (minúsculas y _)" input name="nombre" pattern="[a-z][a-z0-9_]{1,40}" required value=(h.map(|h| s_(h, "nombre")).unwrap_or_default()) placeholder="consultar_stock"; }
                    label { "Bot" (selector_bot(h.and_then(|h| h["bot_id"].as_str()))) }
                    label { "Método" select name="metodo" { @for m in ["POST", "GET", "PUT", "PATCH"] { option selected[h.is_some_and(|h| h["metodo"] == m)] { (m) } } } }
                    label { "URL" input type="url" name="url" required value=(h.map(|h| s_(h, "url")).unwrap_or_default()) placeholder="https://api.miempresa.com/stock"; }
                }
                label { "Cuándo usarla (se lo explica al bot)" textarea name="descripcion" required { (h.map(|h| s_(h, "descripcion")).unwrap_or_default()) } }
                label { "Parámetros" span class="ayuda" { "Uno por línea: nombre | texto/numero/si_no | descripción | si/no (requerido)" }
                    textarea name="parametros" placeholder="producto | texto | Nombre o código del producto | si" { (params) } }
                div class="columnas" {
                    label { "Headers extra (JSON)" input name="headers" value=(h.map(|h| h["headers"].to_string()).filter(|x| x != "{}" && x != "null").unwrap_or_default()) placeholder="{\"X-Cuenta\": \"123\"}"; }
                    label { "Token (Bearer, opcional)" input type="password" name="token" autocomplete="off" placeholder=(if h.is_some_and(|h| !h["secreto_id"].is_null()) { "Guardado — vacío para mantener" } else { "" }); }
                }
                div class="fila" {
                    label class="check" { input type="checkbox" name="activa" checked[h.is_none_or(|h| h["activa"].as_bool().unwrap_or(true))]; span { "Activa" } }
                    button class="btn chico primario" { "Guardar herramienta" }
                    @if let Some(h) = h { button type="button" class="btn chico peligro" hx-post={ "/e/" (eid) "/integraciones/herramientas/" (s_(h, "id")) "/borrar" } hx-confirm="¿Borrar?" { "Borrar" } }
                }
                small class="suave" { "Con POST, Faro envía {\"parametros\": {...}, \"contacto\": {...}}. Con GET, los parámetros van en la URL. La respuesta se le pasa al bot." }
            }
        }
    };

    Ok(ui::pagina(
        &s,
        Some(&eid),
        "integraciones",
        "Integraciones",
        html! {
            details class="bloque" open {
                summary { "Herramientas propias (APIs)" }
                div class="cuerpo" {
                    p class="ayuda" { "Conectá cualquier sistema: el bot llama a tu API cuando hace falta (consultar stock, crear un lead en tu CRM, ver el estado de un envío…)." }
                    @for h in &herramientas { (form_herramienta(Some(h))) }
                    h3 { "Nueva herramienta" }
                    (form_herramienta(None))
                }
            }
            details class="bloque" {
                summary { "Conectores MCP" }
                div class="cuerpo" {
                    p class="ayuda" { "Conectá un servidor MCP (HTTP) y el bot podrá usar sus herramientas. Después de guardarlo, tocá \"Actualizar herramientas\" y elegí cuáles habilitar." }
                    @for c in &mcps {
                        @let id = s_(c, "id");
                        @let permitidas: Option<Vec<String>> = c["permitidas"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect());
                        div class="tarjeta pila" style="margin:0" {
                            div class="fila entre" { b { (s_(c, "nombre")) } small class="suave" { (s_(c, "url")) } }
                            @if let Some(hs) = c["herramientas_cache"].as_array() {
                                form hx-post={ "/e/" (eid) "/integraciones/mcp/" (id) "/permitidas" } hx-target="#avisos" class="pila" style="gap:6px" {
                                    @for h in hs {
                                        @let n = s_(h, "name");
                                        label class="check" { input type="checkbox" name={ "t_" (n) } checked[permitidas.as_ref().is_none_or(|p| p.contains(&n))]; span { b { (n) } " " small class="suave" { (s_(h, "description").chars().take(140).collect::<String>()) } } }
                                    }
                                    div { button class="btn chico" { "Guardar selección" } }
                                }
                            } @else { small class="suave" { "Sin herramientas cargadas todavía." } }
                            div class="fila" {
                                button class="btn chico" hx-post={ "/e/" (eid) "/integraciones/mcp/" (id) "/actualizar" } hx-target="#avisos" { "Actualizar herramientas" }
                                button class="btn chico peligro" hx-post={ "/e/" (eid) "/integraciones/conectores_mcp/" (id) "/borrar" } hx-confirm="¿Borrar conector?" { "Borrar" }
                            }
                        }
                    }
                    form class="columnas" hx-post={ "/e/" (eid) "/integraciones/mcp" } hx-target="#avisos" {
                        label { "Nombre (minúsculas)" input name="nombre" pattern="[a-z][a-z0-9_]{1,20}" required placeholder="crm"; }
                        label { "URL del servidor MCP" input type="url" name="url" required placeholder="https://mcp.ejemplo.com/mcp"; }
                        label { "Token (Bearer, opcional)" input type="password" name="token" autocomplete="off"; }
                        label { "Bot" (selector_bot(None)) }
                        div { button class="btn" { "Agregar conector" } }
                    }
                }
            }
            details class="bloque" {
                summary { "Webhooks de eventos (Zapier, Make, n8n, tu CRM)" }
                div class="cuerpo" {
                    @for h in &hooks {
                        div class="fila entre" {
                            div { b { (s_(h, "url")) } br; small class="suave" { "Eventos: " (h["eventos"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default())
                                " · Firma HMAC-SHA256 en X-Faro-Firma con el secreto " code { (s_(h, "secreto")) } } }
                            button class="btn chico peligro" hx-post={ "/e/" (eid) "/integraciones/webhooks_salientes/" (s_(h, "id")) "/borrar" } hx-confirm="¿Borrar webhook?" { "Borrar" }
                        }
                    }
                    form class="pila" hx-post={ "/e/" (eid) "/integraciones/webhooks" } hx-target="#avisos" {
                        label { "URL" input type="url" name="url" required; }
                        div class="fila" { @for (v, txt) in EVENTOS { label class="check" { input type="checkbox" name={ "ev_" (v) } checked; span { (txt) } } } }
                        div { button class="btn" { "Agregar webhook" } }
                    }
                }
            }
            details class="bloque" {
                summary { "Mercado Pago (señas y pagos de pedidos)" }
                form class="cuerpo" hx-post={ "/e/" (eid) "/integraciones/servicio/mercadopago" } hx-target="#avisos" {
                    @if servicio("mercadopago").is_some() { div class="alerta ok" { "Conectado ✓" } }
                    p class="ayuda" { "En mercadopago.com.ar/developers → Tus integraciones → Credenciales de producción, copiá el Access Token." }
                    label { "Access Token" input type="password" name="token" autocomplete="off" required; }
                    div { button class="btn" { "Guardar" } }
                }
            }
            details class="bloque" {
                summary { "Tienda online (Tiendanube, Shopify, WooCommerce)" }
                form class="cuerpo" hx-post={ "/e/" (eid) "/integraciones/servicio/tienda" } hx-target="#avisos" {
                    @if let Some(ti) = &tienda { div class="alerta ok" { "Conectada: " (s_(ti, "tipo")) " ✓" } }
                    div class="columnas" {
                        label { "Plataforma" select name="plataforma" {
                            option value="tiendanube" { "Tiendanube" }
                            option value="shopify" { "Shopify" }
                            option value="woocommerce" { "WooCommerce" }
                        } }
                        label { "ID de tienda / dominio / URL" span class="ayuda" { "Tiendanube: ID de la tienda · Shopify: mitienda.myshopify.com · WooCommerce: https://mitienda.com" } input name="direccion" required; }
                        label { "Token de acceso" span class="ayuda" { "WooCommerce: clave:secreto" } input type="password" name="token" autocomplete="off" required; }
                    }
                    div { button class="btn" { "Conectar" } }
                    p class="ayuda" { "Después importá los productos desde Catálogo. El bot también puede consultar el estado de un pedido por número." }
                }
            }
            details class="bloque" {
                summary { "Google Sheets" }
                form class="cuerpo" hx-post={ "/e/" (eid) "/integraciones/servicio/sheets" } hx-target="#avisos" {
                    @if let Some(sh) = servicio("sheets") { div class="alerta ok" { "Conectado: " small { (sh["config"]["url"].as_str().unwrap_or("")) } } }
                    p class="ayuda" { "1) Abrí tu planilla → Extensiones → Apps Script. 2) Pegá este código. 3) Implementar → Nueva implementación → Aplicación web, acceso \"Cualquier persona\". 4) Pegá acá la URL." }
                    pre style="background:var(--superficie-2);padding:10px;border-radius:8px;overflow:auto;font-size:.8rem" { (APPS_SCRIPT) }
                    label { "URL de la aplicación web" input type="url" name="url" required placeholder="https://script.google.com/macros/s/.../exec"; }
                    div { button class="btn" { "Guardar" } }
                    small class="suave" { "Se agrega una fila por cada lead, turno, pedido, pago y derivación." }
                }
            }
            p class="ayuda" { "Webhook de Mercado Pago (se configura solo): " code { (url) "/api/webhook/mp/" (eid) } }
        },
    ))
}

async fn guardar_herramienta(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let mut parametros = Vec::new();
    for l in lineas(&t(&f, "parametros")) {
        let partes: Vec<&str> = l.split('|').map(str::trim).collect();
        let Some(nombre) = partes.first().filter(|n| !n.is_empty()) else { continue };
        parametros.push(json!({
            "nombre": nombre, "tipo": partes.get(1).copied().unwrap_or("texto"),
            "descripcion": partes.get(2).copied().unwrap_or(""), "requerido": partes.get(3).is_some_and(|r| r.starts_with('s'))
        }));
    }
    let headers: Value = if t(&f, "headers").is_empty() { json!({}) } else { serde_json::from_str(&t(&f, "headers")).map_err(|_| AppError::invalido("Los headers tienen que ser un JSON válido."))? };
    let mut datos = json!({
        "empresa_id": eid, "bot_id": Some(t(&f, "bot_id")).filter(|x| !x.is_empty()), "nombre": t(&f, "nombre"),
        "descripcion": t(&f, "descripcion"), "parametros": parametros, "metodo": t(&f, "metodo"), "url": t(&f, "url"),
        "headers": headers, "activa": ui::marcado(&f.get("activa").cloned())
    });
    if !t(&f, "token").is_empty() {
        datos["secreto_id"] = json!(app.db.guardar_secreto(&t(&f, "token"), &format!("herramienta-{}", t(&f, "nombre"))).await?);
    }
    match t(&f, "id") {
        id if id.is_empty() => app.db.tabla("herramientas").insertar_varios(datos).await?,
        id => {
            app.db.tabla("herramientas").eq("id", &id).eq("empresa_id", &eid).actualizar(datos).await?;
        }
    }
    auditar(&app, &s, Some(&eid), "guardar", "herramienta", &t(&f, "nombre"), json!({})).await;
    Ok(Html(ui::aviso_ok("Herramienta guardada. Probala desde el probador del bot.").into_string()))
}

async fn guardar_mcp(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let secreto = if t(&f, "token").is_empty() { None } else { Some(app.db.guardar_secreto(&t(&f, "token"), &format!("mcp-{}", t(&f, "nombre"))).await?) };
    let c: Value = app
        .db
        .tabla("conectores_mcp")
        .insertar(json!({ "empresa_id": eid, "nombre": t(&f, "nombre"), "url": t(&f, "url"), "secreto_id": secreto, "bot_id": Some(t(&f, "bot_id")).filter(|x| !x.is_empty()) }))
        .await?;
    let _ = refrescar_mcp(&app, &c).await;
    Ok(([("HX-Redirect", format!("/e/{eid}/integraciones"))], "").into_response())
}

async fn refrescar_mcp(app: &Estado, c: &Value) -> anyhow::Result<usize> {
    let token = match c["secreto_id"].as_str() {
        Some(id) => app.db.leer_secreto(id).await?,
        None => None,
    };
    let hs = ia::mcp::listar(app, c["url"].as_str().unwrap_or_default(), token.as_deref()).await?;
    let n = hs.as_array().map(Vec::len).unwrap_or(0);
    app.db.tabla("conectores_mcp").eq("id", c["id"].as_str().unwrap_or_default()).actualizar(json!({ "herramientas_cache": hs })).await?;
    Ok(n)
}

async fn actualizar_mcp(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let c: Value = app.db.tabla("conectores_mcp").eq("id", &id).eq("empresa_id", &eid).uno().await?.ok_or_else(AppError::no_encontrado)?;
    refrescar_mcp(&app, &c).await?;
    Ok(([("HX-Redirect", format!("/e/{eid}/integraciones"))], "").into_response())
}

async fn permitidas_mcp(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>, Form(f): F) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let elegidas: Vec<String> = f.keys().filter_map(|k| k.strip_prefix("t_").map(str::to_string)).collect();
    app.db.tabla("conectores_mcp").eq("id", &id).eq("empresa_id", &eid).actualizar(json!({ "permitidas": elegidas })).await?;
    Ok(Html(ui::aviso_ok("Selección guardada.").into_string()))
}

async fn guardar_webhook(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let eventos: Vec<String> = f.keys().filter_map(|k| k.strip_prefix("ev_").map(str::to_string)).collect();
    app.db.tabla("webhooks_salientes").insertar_varios(json!({ "empresa_id": eid, "url": t(&f, "url"), "eventos": eventos })).await?;
    Ok(([("HX-Redirect", format!("/e/{eid}/integraciones"))], "").into_response())
}

async fn guardar_servicio(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, tipo)): Path<(String, String)>, Form(f): F) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let (tipo, config, token) = match tipo.as_str() {
        "mercadopago" => ("mercadopago".to_string(), json!({}), t(&f, "token")),
        "sheets" => {
            let url = t(&f, "url");
            if !url.starts_with("https://script.google.com/") {
                return Err(AppError::invalido("La URL tiene que ser de script.google.com."));
            }
            ("sheets".to_string(), json!({ "url": url }), String::new())
        }
        "tienda" => {
            let plataforma = t(&f, "plataforma");
            let clave = match plataforma.as_str() {
                "tiendanube" => "tienda_id",
                "shopify" => "dominio",
                "woocommerce" => "url",
                _ => return Err(AppError::invalido("Plataforma inválida")),
            };
            // Una sola tienda por empresa.
            app.db.tabla("integraciones").eq("empresa_id", &eid).en("tipo", &["tiendanube".into(), "shopify".into(), "woocommerce".into()]).borrar().await?;
            (plataforma, json!({ clave: t(&f, "direccion") }), t(&f, "token"))
        }
        _ => return Err(AppError::no_encontrado()),
    };
    let secreto = if token.is_empty() { Value::Null } else { json!(app.db.guardar_secreto(&token, &format!("{tipo}-{eid}")).await?) };
    app.db.tabla("integraciones").upsert::<Value>(json!({ "empresa_id": eid, "tipo": tipo, "config": config, "secreto_id": secreto, "activa": true }), "empresa_id,tipo").await?;
    auditar(&app, &s, Some(&eid), "conectar", "integracion", &tipo, json!({})).await;
    Ok(Html(ui::aviso_ok("Integración guardada.").into_string()))
}

async fn borrar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, tabla, id)): Path<(String, String, String)>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let tabla = match tabla.as_str() {
        x @ ("herramientas" | "conectores_mcp" | "webhooks_salientes" | "integraciones") => x,
        _ => return Err(AppError::no_encontrado()),
    };
    app.db.tabla(tabla).eq("id", &id).eq("empresa_id", &eid).borrar().await?;
    auditar(&app, &s, Some(&eid), "borrar", tabla, &id, json!({})).await;
    Ok(([("HX-Redirect", format!("/e/{eid}/integraciones"))], "").into_response())
}
