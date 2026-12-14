//! Bandeja de chats: lista en vivo, conversación, atención humana, copiloto, notas y ficha.

use std::collections::HashMap;

use axum::extract::{Form, Path, Query, State};
use axum::response::Html;
use axum::routing::{get, post};
use axum::{Extension, Router};
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::{Value, json};

use super::ui::{self, lineas};
use super::{auditar, exigir_operar, exigir_ver};
use crate::auth::Sesion;
use crate::error::{AppError, Res};
use crate::modelos::{Contacto, Conversacion, Mensaje};
use crate::{Estado, motor};

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/e/{eid}/bandeja", get(pagina))
        .route("/e/{eid}/bandeja/lista", get(lista_parcial))
        .route("/e/{eid}/bandeja/c/{cid}/mensajes", get(mensajes_parcial))
        .route("/e/{eid}/bandeja/c/{cid}/enviar", post(enviar))
        .route("/e/{eid}/bandeja/c/{cid}/accion/{accion}", post(accion))
        .route("/e/{eid}/bandeja/c/{cid}/nota", post(nota))
        .route("/e/{eid}/bandeja/c/{cid}/etiquetas", post(etiquetas))
        .route("/e/{eid}/bandeja/c/{cid}/asignar", post(asignar))
        .route("/e/{eid}/bandeja/m/{mid}/calificar/{valor}", post(calificar))
        .route("/e/{eid}/contactos/{id}", post(guardar_contacto))
}

#[derive(Deserialize, Default)]
struct Filtros {
    c: Option<String>,
    f: Option<String>,
    q: Option<String>,
}

// ---------- Página ----------

async fn pagina(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Query(q): Query<Filtros>) -> Res<Markup> {
    exigir_ver(&s, &eid)?;
    let lista = lista_html(&app, &s, &eid, &q).await?;
    let chat = match &q.c {
        Some(cid) => Some(chat_html(&app, &s, &eid, cid).await?),
        None => None,
    };
    let f = q.f.clone().unwrap_or_else(|| "todos".into());
    Ok(ui::pagina(
        &s,
        Some(&eid),
        "bandeja",
        "Bandeja",
        html! {
            div class="fila" style="margin-bottom:10px" {
                div class="pestanas" style="margin:0;border:0;flex:1" {
                    @for (v, t) in [("todos", "Todos"), ("esperando", "Esperan a una persona"), ("mios", "Míos"), ("bot", "Con el bot"), ("cerradas", "Cerrados")] {
                        a href={ "/e/" (eid) "/bandeja?f=" (v) } class={ @if f == v { "activa" } } { (t) }
                    }
                }
                form method="get" action={ "/e/" (eid) "/bandeja" } {
                    input type="hidden" name="f" value=(f);
                    input type="search" name="q" placeholder="Buscar contacto" value=[q.q.as_deref()] style="max-width:200px";
                }
                button class="btn chico" type="button" onclick="faroPedirPermiso()" title="Avisarme con una notificación del navegador" { "🔔" }
            }
            div class={ "bandeja" @if chat.is_some() { " con-chat" } } {
                div class="lista-chats" id="lista-chats"
                    hx-get={ "/e/" (eid) "/bandeja/lista?f=" (f) "&q=" (q.q.clone().unwrap_or_default()) "&c=" (q.c.clone().unwrap_or_default()) }
                    hx-trigger="every 5s" hx-swap="innerHTML" {
                    (lista)
                }
                div class="panel-chat" id="panel-chat" {
                    @if let Some(c) = chat { (c) } @else { div class="vacio" style="margin:auto;border:0" { "Elegí un chat de la lista." } }
                }
            }
        },
    ))
}

async fn lista_parcial(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Query(q): Query<Filtros>) -> Res<Html<String>> {
    exigir_ver(&s, &eid)?;
    Ok(Html(lista_html(&app, &s, &eid, &q).await?.into_string()))
}

async fn lista_html(app: &Estado, s: &Sesion, eid: &str, q: &Filtros) -> Res<Markup> {
    let mut consulta = app
        .db
        .tabla("conversaciones")
        .select("*,contactos(nombre,telefono,id_externo,canal_tipo),canales(tipo)")
        .eq("empresa_id", eid)
        .eq("es_prueba", false);
    consulta = match q.f.as_deref() {
        Some("esperando") => consulta.eq("estado", "humano"),
        Some("mios") => consulta.eq("asignado_a", &s.usuario_id).neq("estado", "cerrada"),
        Some("bot") => consulta.eq("estado", "bot"),
        Some("cerradas") => consulta.eq("estado", "cerrada"),
        _ => consulta.neq("estado", "cerrada"),
    };
    if let Some(texto) = q.q.as_deref().filter(|t| !t.trim().is_empty()) {
        let ids: Vec<Value> = app
            .db
            .tabla("contactos")
            .select("id")
            .eq("empresa_id", eid)
            .or(&format!("nombre.ilike.*{0}*,telefono.ilike.*{0}*", texto.replace([',', '(', ')', '*'], " ")))
            .limite(50)
            .lista()
            .await?;
        let ids: Vec<String> = ids.iter().filter_map(|i| i["id"].as_str().map(str::to_string)).collect();
        if ids.is_empty() {
            return Ok(ui::vacio("Sin resultados."));
        }
        consulta = consulta.en("contacto_id", &ids);
    }
    let convs: Vec<Value> = consulta.orden("ultimo_mensaje", true).limite(80).lista().await?;
    let esperando = app.db.tabla("conversaciones").eq("empresa_id", eid).eq("estado", "humano").contar().await?;

    // Último mensaje de cada conversación para la vista previa.
    let ids: Vec<String> = convs.iter().filter_map(|c| c["id"].as_str().map(str::to_string)).collect();
    let mut ultimos: HashMap<String, String> = HashMap::new();
    if !ids.is_empty() {
        let ms: Vec<Value> = app.db.tabla("mensajes").select("conversacion_id,texto,tipo,autor").en("conversacion_id", &ids).neq("autor", "sistema").orden("id", true).limite(400).lista().await?;
        for m in ms {
            let c = m["conversacion_id"].as_str().unwrap_or_default().to_string();
            ultimos.entry(c).or_insert_with(|| {
                let pre = match m["autor"].as_str() {
                    Some("bot") => "🤖 ",
                    Some("humano") => "Vos: ",
                    _ => "",
                };
                format!("{pre}{}", m["texto"].as_str().map(str::to_string).unwrap_or_else(|| format!("[{}]", m["tipo"].as_str().unwrap_or(""))))
            });
        }
    }
    let tz = motor::empresa(app, eid).await?.tz();
    Ok(html! {
        span data-esperando=(esperando) hidden {}
        @if convs.is_empty() { (ui::vacio("No hay chats acá.")) }
        @for c in &convs {
            @let id = c["id"].as_str().unwrap_or_default();
            @let ct = &c["contactos"];
            @let nombre = ct["nombre"].as_str().or(ct["telefono"].as_str()).unwrap_or(ct["id_externo"].as_str().unwrap_or("?"));
            @let no_leidos = c["no_leidos"].as_i64().unwrap_or(0);
            a href={ "/e/" (eid) "/bandeja?c=" (id) "&f=" (q.f.clone().unwrap_or_default()) }
              class={ "chat-item" @if q.c.as_deref() == Some(id) { " activo" } } {
                div class="linea1" {
                    span { (icono_canal(ct["canal_tipo"].as_str().unwrap_or(""))) " " (nombre) }
                    span class="suave" style="font-weight:400;font-size:.8rem" { (c["ultimo_mensaje"].as_str().and_then(|t| t.parse().ok()).map(|t| ui::hace(t, tz)).unwrap_or_default()) }
                }
                div class="fila entre" style="flex-wrap:nowrap" {
                    div class="linea2" { (ultimos.get(id).cloned().unwrap_or_default()) }
                    div class="fila" style="flex-wrap:nowrap;gap:4px" {
                        @match c["estado"].as_str() {
                            Some("humano") => (ui::chip("persona", "aviso")),
                            Some("cerrada") => (ui::chip("cerrado", "")),
                            _ => {}
                        }
                        @if no_leidos > 0 { span class="badge" { (no_leidos) } }
                    }
                }
            }
        }
    })
}

fn icono_canal(t: &str) -> &'static str {
    match t {
        "whatsapp" => "🟢",
        "instagram" => "🟣",
        "messenger" => "🔵",
        "prueba" => "🧪",
        _ => "💬",
    }
}

// ---------- Chat ----------

async fn conv_de(app: &Estado, eid: &str, cid: &str) -> Res<Conversacion> {
    let c: Option<Conversacion> = app.db.tabla("conversaciones").eq("id", cid).eq("empresa_id", eid).uno().await?;
    c.ok_or_else(AppError::no_encontrado)
}

async fn chat_html(app: &Estado, s: &Sesion, eid: &str, cid: &str) -> Res<Markup> {
    let conv = conv_de(app, eid, cid).await?;
    let contacto = motor::contacto(app, &conv.contacto_id).await?;
    if conv.no_leidos > 0 {
        app.db.tabla("conversaciones").eq("id", cid).actualizar(json!({ "no_leidos": 0 })).await?;
    }
    let notas: Vec<Value> = app.db.tabla("notas").select("texto,creada,perfiles(nombre)").eq("conversacion_id", cid).orden("id", false).lista().await?;
    let rapidas: Vec<Value> = app.db.tabla("respuestas_rapidas").select("atajo,texto").eq("empresa_id", eid).lista().await?;
    let atajos: serde_json::Map<String, Value> = rapidas.iter().filter_map(|r| Some((r["atajo"].as_str()?.to_string(), r["texto"].clone()))).collect();
    let miembros: Vec<Value> = app.db.tabla("membresias").select("usuario_id,perfiles(nombre)").eq("empresa_id", eid).neq("rol", "lectura").lista().await?;
    let puede = s.puede_operar(eid);
    let ventana = motor::ventana_abierta(&conv);

    Ok(html! {
        div class="chat-cabecera" {
            a class="btn chico solo-movil" href={ "/e/" (eid) "/bandeja" } { "←" }
            div style="flex:1;min-width:0" {
                div class="nombre" { (icono_canal(&contacto.canal_tipo)) " " (contacto.nombre_visible()) }
                small class="suave" { (contacto.telefono.clone().unwrap_or_default()) " " (contacto.etiquetas.join(" · ")) }
            }
            @match conv.estado.as_str() {
                "humano" => (ui::chip("Atiende una persona", "aviso")),
                "cerrada" => (ui::chip("Cerrado", "")),
                _ => (ui::chip("Atiende el bot", "info")),
            }
            @if puede {
                @if conv.estado == "humano" {
                    button class="btn chico" hx-post={ "/e/" (eid) "/bandeja/c/" (cid) "/accion/liberar" } hx-target="#panel-chat" { "Devolver al bot" }
                } @else {
                    button class="btn chico primario" hx-post={ "/e/" (eid) "/bandeja/c/" (cid) "/accion/tomar" } hx-target="#panel-chat" { "Tomar chat" }
                }
                @if conv.estado != "cerrada" {
                    button class="btn chico" hx-post={ "/e/" (eid) "/bandeja/c/" (cid) "/accion/cerrar" } hx-target="#panel-chat" { "Cerrar" }
                }
            }
        }
        @if let Some(r) = conv.resumen.as_deref().filter(|r| !r.is_empty()) {
            div class="resumen-ia" { b { "Resumen: " } (r) }
        }
        details style="background:var(--superficie);border-bottom:1px solid var(--borde)" {
            summary style="padding:8px 14px;cursor:pointer" { "Ficha, notas y asignación" }
            div style="padding:10px 14px" class="pila" {
                @if puede {
                    div class="fila" {
                        button class="btn chico" hx-post={ "/e/" (eid) "/bandeja/c/" (cid) "/accion/resumir" } hx-target="#panel-chat" { "✨ Resumir con IA" }
                        form hx-post={ "/e/" (eid) "/bandeja/c/" (cid) "/asignar" } hx-trigger="change" hx-target="#avisos" class="fila" {
                            span class="suave" { "Asignado a" }
                            select name="usuario" style="width:auto" {
                                option value="" { "Nadie" }
                                @for m in &miembros {
                                    @let uid = m["usuario_id"].as_str().unwrap_or_default();
                                    option value=(uid) selected[conv.asignado_a.as_deref() == Some(uid)] { (m["perfiles"]["nombre"].as_str().unwrap_or(uid)) }
                                }
                            }
                        }
                    }
                    form hx-post={ "/e/" (eid) "/bandeja/c/" (cid) "/etiquetas" } hx-target="#avisos" class="fila" {
                        input name="etiquetas" value=(conv.etiquetas.join(", ")) placeholder="Etiquetas del chat: venta, reclamo, vip" style="flex:1";
                        button class="btn chico" { "Guardar" }
                    }
                }
                (ficha_html(eid, &contacto, puede))
                div {
                    b { "Notas internas" }
                    div id="notas" class="pila" style="gap:4px;margin:6px 0" {
                        @for n in &notas { div class="alerta aviso" style="margin:0" { (n["texto"].as_str().unwrap_or("")) " " small class="suave" { "— " (n["perfiles"]["nombre"].as_str().unwrap_or("")) } } }
                    }
                    @if puede {
                        form hx-post={ "/e/" (eid) "/bandeja/c/" (cid) "/nota" } hx-target="#notas" hx-swap="beforeend" data-limpiar class="fila" {
                            input name="texto" placeholder="Nota que el cliente no ve" required style="flex:1";
                            button class="btn chico" { "Agregar" }
                        }
                    }
                }
            }
        }
        div class="mensajes" id="mensajes" hx-get={ "/e/" (eid) "/bandeja/c/" (cid) "/mensajes" } hx-trigger="every 4s" hx-swap="innerHTML" {
            (mensajes_html(app, eid, &conv, puede).await?)
        }
        @if puede {
            div class="compositor" {
                @if let Some(sug) = conv.sugerencia.as_deref().filter(|x| !x.is_empty() && conv.estado == "humano") {
                    div class="sugerencia" {
                        span { "💡" }
                        p { (sug) }
                        button class="btn chico" type="button" data-texto=(sug) onclick="faroUsar(this)" { "Usar" }
                    }
                }
                @if !ventana {
                    div class="alerta aviso" style="margin:0" { "Pasaron más de 24 h desde el último mensaje del cliente: Meta solo permite enviar plantillas aprobadas (Campañas)." }
                } @else {
                    form hx-post={ "/e/" (eid) "/bandeja/c/" (cid) "/enviar" } hx-target="#mensajes" data-limpiar hx-disabled-elt="find button" {
                        textarea name="texto" rows="1" placeholder="Escribí tu respuesta… (/atajo para respuestas rápidas)" data-enviar data-atajos=(Value::Object(atajos).to_string()) required {}
                        button class="btn primario" { "Enviar" }
                    }
                    @if conv.estado == "bot" { small class="suave" { "Si respondés, el chat pasa a modo persona y el bot deja de contestar." } }
                }
            }
        }
    })
}

fn ficha_html(eid: &str, c: &Contacto, puede: bool) -> Markup {
    let ficha = c
        .ficha
        .as_object()
        .map(|o| o.iter().map(|(k, v)| format!("{k}: {}", v.as_str().map(str::to_string).unwrap_or(v.to_string()))).collect::<Vec<_>>().join("\n"))
        .unwrap_or_default();
    html! {
        form hx-post={ "/e/" (eid) "/contactos/" (c.id) } hx-target="#avisos" class="pila" style="gap:8px" {
            b { "Ficha del contacto" }
            div class="columnas" {
                label { "Nombre" input name="nombre" value=[c.nombre.as_deref()] disabled[!puede]; }
                label { "Email" input name="email" value=[c.email.as_deref()] disabled[!puede]; }
                label { "Teléfono" input name="telefono" value=[c.telefono.as_deref()] disabled[!puede]; }
                label { "Etiquetas (para campañas)" input name="etiquetas" value=(c.etiquetas.join(", ")) disabled[!puede]; }
            }
            label { "Lo que el bot sabe (clave: valor, uno por línea)" textarea name="ficha" disabled[!puede] { (ficha) } }
            @if !c.resumen.is_empty() { small class="suave" { "Historial: " (c.resumen) } }
            @if puede {
                div class="fila" {
                    label class="check" { input type="checkbox" name="baja_marketing" checked[c.baja_marketing]; span { "No enviarle campañas" } }
                    label class="check" { input type="checkbox" name="bloqueado" checked[c.bloqueado]; span { "Bloqueado (el bot lo ignora)" } }
                    button class="btn chico" { "Guardar ficha" }
                }
            }
        }
    }
}

async fn mensajes_html(app: &Estado, eid: &str, conv: &Conversacion, puede: bool) -> Res<Markup> {
    let mut ms: Vec<Mensaje> = app.db.tabla("mensajes").eq("conversacion_id", &conv.id).orden("id", true).limite(150).lista().await?;
    ms.reverse();
    let tz = motor::empresa(app, eid).await?.tz();
    let mut urls: HashMap<i64, String> = HashMap::new();
    for m in &ms {
        if let Some(media) = &m.media {
            if let Some(path) = media["path"].as_str() {
                let bucket = media["bucket"].as_str().unwrap_or("media");
                let url = if bucket == "publico" { app.db.url_publica(bucket, path) } else { app.db.url_firmada(bucket, path, 3600).await.unwrap_or_default() };
                urls.insert(m.id, url);
            } else if let Some(u) = media["url"].as_str() {
                urls.insert(m.id, u.to_string());
            }
        }
    }
    Ok(html! {
        @for m in &ms { (burbuja(m, tz, if puede { Some((eid, urls.get(&m.id).map(String::as_str))) } else { Some(("", urls.get(&m.id).map(String::as_str))) })) }
    })
}

/// Burbuja de un mensaje. `ctx` = (empresa para calificar, url de la media).
pub fn burbuja(m: &Mensaje, tz: chrono_tz::Tz, ctx: Option<(&str, Option<&str>)>) -> Markup {
    let (eid, url) = ctx.unwrap_or(("", None));
    let clase = m.autor.as_str();
    let opciones: Vec<String> = m.datos.as_ref().and_then(|d| d["opciones"].as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let transcripcion = m.media.as_ref().and_then(|x| x["transcripcion"].as_str());
    let mime = m.media.as_ref().and_then(|x| x["mime"].as_str()).unwrap_or("");
    html! {
        div class={ "burbuja " (clase) } {
            @if let Some(u) = url.filter(|u| !u.is_empty()) {
                @if m.tipo == "imagen" || mime.starts_with("image/") { a href=(u) target="_blank" { img src=(u) alt="imagen" loading="lazy"; } }
                @else if m.tipo == "audio" { audio controls src=(u) {} }
                @else if m.tipo == "video" { video controls src=(u) {} }
                @else { a href=(u) target="_blank" { "📎 " (m.media.as_ref().and_then(|x| x["nombre"].as_str()).unwrap_or("Archivo")) } }
            }
            @if m.tipo == "audio" && m.autor == "cliente" {
                @if let Some(t) = transcripcion { div { small class="suave" { "🎤 " } (t) } }
            } @else if let Some(t) = m.texto.as_deref() {
                div { (ui::texto_chat(t)) }
            }
            @if !opciones.is_empty() {
                div class="fila" style="gap:4px;margin-top:6px" { @for o in &opciones { span class="chip" { (o) } } }
            }
            div class="meta" {
                @if m.estado == "fallido" { span style="color:var(--error)" title=[m.error.as_deref()] { "⚠ no enviado" } }
                @if m.autor == "bot" && !eid.is_empty() {
                    span class="calificar" {
                        button class={ @if m.calificacion == Some(1) { "elegido" } } title="Buena respuesta (se usa como ejemplo)" hx-post={ "/e/" (eid) "/bandeja/m/" (m.id) "/calificar/1" } hx-swap="none" { "👍" }
                        button class={ @if m.calificacion == Some(-1) { "elegido" } } title="Mala respuesta" hx-post={ "/e/" (eid) "/bandeja/m/" (m.id) "/calificar/-1" } hx-swap="none" { "👎" }
                    }
                }
                span { (ui::hace(m.creado, tz)) }
                @if m.direccion == "saliente" && m.autor != "sistema" {
                    span { @match m.estado.as_str() { "leido" => "✓✓", "entregado" => "✓✓", "enviado" => "✓", _ => "" } }
                }
            }
        }
    }
}

async fn mensajes_parcial(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, cid)): Path<(String, String)>) -> Res<Html<String>> {
    exigir_ver(&s, &eid)?;
    let conv = conv_de(&app, &eid, &cid).await?;
    if conv.no_leidos > 0 {
        app.db.tabla("conversaciones").eq("id", &cid).actualizar(json!({ "no_leidos": 0 })).await?;
    }
    Ok(Html(mensajes_html(&app, &eid, &conv, s.puede_operar(&eid)).await?.into_string()))
}

// ---------- Acciones ----------

#[derive(Deserialize)]
struct Texto {
    texto: String,
}

async fn enviar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, cid)): Path<(String, String)>, Form(f): Form<Texto>) -> Res<Html<String>> {
    exigir_operar(&s, &eid)?;
    let conv = conv_de(&app, &eid, &cid).await?;
    if f.texto.trim().is_empty() {
        return Err(AppError::invalido("Escribí un mensaje."));
    }
    motor::enviar_humano(&app, &conv.id, f.texto.trim(), &s.usuario_id).await?;
    let conv = conv_de(&app, &eid, &cid).await?;
    Ok(Html(mensajes_html(&app, &eid, &conv, true).await?.into_string()))
}

async fn accion(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, cid, accion)): Path<(String, String, String)>) -> Res<Html<String>> {
    exigir_operar(&s, &eid)?;
    let conv = conv_de(&app, &eid, &cid).await?;
    match accion.as_str() {
        "tomar" => {
            app.db
                .tabla("conversaciones")
                .eq("id", &cid)
                .actualizar(json!({ "estado": "humano", "asignado_a": s.usuario_id, "derivada_en": conv.derivada_en.map(|d| d.to_rfc3339()).unwrap_or_else(|| chrono::Utc::now().to_rfc3339()), "ultimo_humano": chrono::Utc::now().to_rfc3339() }))
                .await?;
            if conv.resumen.is_none() {
                let _ = motor::resumir(&app, &cid).await;
            }
        }
        "liberar" => {
            app.db.tabla("conversaciones").eq("id", &cid).actualizar(json!({ "estado": "bot", "sugerencia": null })).await?;
        }
        "cerrar" => {
            app.db.tabla("conversaciones").eq("id", &cid).actualizar(json!({ "estado": "cerrada", "sugerencia": null })).await?;
        }
        "resumir" => {
            motor::resumir(&app, &cid).await?;
        }
        _ => return Err(AppError::no_encontrado()),
    }
    auditar(&app, &s, Some(&eid), &accion, "conversacion", &cid, json!({})).await;
    Ok(Html(chat_html(&app, &s, &eid, &cid).await?.into_string()))
}

async fn nota(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, cid)): Path<(String, String)>, Form(f): Form<Texto>) -> Res<Html<String>> {
    exigir_operar(&s, &eid)?;
    conv_de(&app, &eid, &cid).await?;
    app.db.tabla("notas").insertar_varios(json!({ "conversacion_id": cid, "empresa_id": eid, "autor_id": s.usuario_id, "texto": f.texto.trim() })).await?;
    Ok(Html(html! { div class="alerta aviso" style="margin:0" { (f.texto.trim()) " " small class="suave" { "— " (s.nombre) } } }.into_string()))
}

async fn etiquetas(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, cid)): Path<(String, String)>, Form(f): Form<HashMap<String, String>>) -> Res<Html<String>> {
    exigir_operar(&s, &eid)?;
    conv_de(&app, &eid, &cid).await?;
    let et = separar(f.get("etiquetas").map(String::as_str).unwrap_or_default());
    app.db.tabla("conversaciones").eq("id", &cid).actualizar(json!({ "etiquetas": et })).await?;
    Ok(Html(ui::aviso_ok("Etiquetas guardadas.").into_string()))
}

fn separar(t: &str) -> Vec<String> {
    t.split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect()
}

async fn asignar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, cid)): Path<(String, String)>, Form(f): Form<HashMap<String, String>>) -> Res<Html<String>> {
    exigir_operar(&s, &eid)?;
    conv_de(&app, &eid, &cid).await?;
    let u = f.get("usuario").filter(|u| !u.is_empty());
    app.db.tabla("conversaciones").eq("id", &cid).actualizar(json!({ "asignado_a": u })).await?;
    Ok(Html(ui::aviso_ok("Asignación actualizada.").into_string()))
}

async fn calificar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, mid, valor)): Path<(String, i64, i16)>) -> Res<Html<String>> {
    exigir_operar(&s, &eid)?;
    let valor = if valor > 0 { 1 } else { -1 };
    let m: Mensaje = app.db.tabla("mensajes").eq("id", mid).eq("empresa_id", &eid).uno().await?.ok_or_else(AppError::no_encontrado)?;
    app.db.tabla("mensajes").eq("id", mid).actualizar(json!({ "calificacion": valor })).await?;
    // Las respuestas buenas se suman como ejemplo del bot (máx. 12, las más nuevas).
    if valor == 1 {
        let conv = motor::conversacion(&app, &m.conversacion_id).await?;
        let previo: Option<Mensaje> = app.db.tabla("mensajes").eq("conversacion_id", &m.conversacion_id).eq("autor", "cliente").lt("id", mid).orden("id", true).uno().await?;
        if let (Some(bot_id), Some(p), Some(t)) = (conv.bot_id, previo, m.texto.clone()) {
            let bot = motor::bot(&app, &bot_id).await?;
            let mut ej = bot.ejemplos.as_array().cloned().unwrap_or_default();
            let cliente = p.texto.unwrap_or_default();
            if !cliente.is_empty() && !ej.iter().any(|e| e["bot"] == t.as_str()) {
                ej.push(json!({ "cliente": cliente, "bot": t }));
                let largo = ej.len();
                if largo > 12 {
                    ej.drain(0..largo - 12);
                }
                app.db.tabla("bots").eq("id", &bot_id).actualizar(json!({ "ejemplos": ej })).await?;
            }
        }
    }
    Ok(Html(String::new()))
}

async fn guardar_contacto(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>, Form(f): Form<HashMap<String, String>>) -> Res<Html<String>> {
    exigir_operar(&s, &eid)?;
    let t = |k: &str| f.get(k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let mut ficha = serde_json::Map::new();
    for l in lineas(f.get("ficha").map(String::as_str).unwrap_or_default()) {
        if let Some((k, v)) = l.split_once(':') {
            ficha.insert(k.trim().to_string(), json!(v.trim()));
        }
    }
    app.db
        .tabla("contactos")
        .eq("id", &id)
        .eq("empresa_id", &eid)
        .actualizar(json!({
            "nombre": t("nombre"), "email": t("email"), "telefono": t("telefono"),
            "etiquetas": separar(f.get("etiquetas").map(String::as_str).unwrap_or_default()),
            "ficha": ficha, "baja_marketing": ui::marcado(&f.get("baja_marketing").cloned()), "bloqueado": ui::marcado(&f.get("bloqueado").cloned())
        }))
        .await?;
    auditar(&app, &s, Some(&eid), "editar", "contacto", &id, json!({})).await;
    Ok(Html(ui::aviso_ok("Ficha guardada.").into_string()))
}
