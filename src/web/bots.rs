//! Bots: lista, plantillas por rubro, editor por capas, versiones y probador.

use std::collections::HashMap;

use axum::extract::{Form, Path, Query, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::{Value, json};

use super::ui::{self, lineas};
use super::{auditar, exigir_admin};
use crate::auth::Sesion;
use crate::error::{AppError, Res};
use crate::ia::claude;
use crate::modelos::{Bot, Mensaje};
use crate::{Estado, motor};

pub const PLANTILLAS: &[(&str, &str)] = &[
    ("general", "General"),
    ("gastronomia", "Gastronomía"),
    ("salud", "Salud, estética y turnos"),
    ("inmobiliaria", "Inmobiliaria y servicios profesionales"),
    ("comercio", "Comercio y e-commerce"),
    ("b2b", "B2B / industrial"),
];

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/e/{eid}/bots", get(lista).post(crear))
        .route("/e/{eid}/bots/{bid}", get(editor).post(guardar))
        .route("/e/{eid}/bots/{bid}/duplicar", post(duplicar))
        .route("/e/{eid}/bots/{bid}/borrar", post(borrar))
        .route("/e/{eid}/bots/{bid}/restaurar/{version}", post(restaurar))
        .route("/e/{eid}/bots/{bid}/probar", post(probar))
        .route("/e/{eid}/bots/{bid}/probar/reiniciar", post(reiniciar_prueba))
}

// ---------- Plantillas ----------

fn plantilla(rubro: &str, empresa: &str) -> Value {
    let base = json!({
        "plantilla": rubro,
        "mensaje_bienvenida": format!("¡Hola! 👋 Soy el asistente virtual de {empresa}. ¿En qué te puedo ayudar?"),
        "herramientas": { "derivar": true, "leads": { "activo": true, "campos": ["nombre", "teléfono o email", "qué necesita"] }, "agenda": false, "pedidos": false, "catalogo": false, "ubicacion": false,
                          "comentarios": { "activo": false, "responder_publico": false, "palabras": ["INFO", "PRECIO"], "mensaje_dm": "" } },
    });
    let (instr, sensibles, ejemplos, info, herr): (&str, Vec<&str>, Value, &str, Value) = match rubro {
        "gastronomia" => (
            "Ayudás con el menú, horarios, reservas de mesa, delivery y pedidos. Si el cliente quiere pedir, mostrale opciones del catálogo y armá el pedido. Para reservas, pedí día, hora, cantidad de personas y nombre.",
            vec!["reclamos por pedidos", "alergias graves"],
            json!([{ "cliente": "¿Tienen opciones sin TACC?", "bot": "¡Sí! Tenemos varias opciones sin TACC 🙌 ¿Querés que te pase cuáles?" }]),
            "Dirección:\nHorarios:\nDelivery (zonas y costo):\nMedios de pago:\nMenú destacado:",
            json!({ "pedidos": true, "catalogo": true, "ubicacion": true }),
        ),
        "salud" => (
            "Tu objetivo principal es agendar turnos. Consultá disponibilidad con las herramientas y ofrecé pocas opciones. No des diagnósticos ni indicaciones médicas: ante consultas clínicas, derivá a una persona.",
            vec!["consultas médicas o diagnósticos", "urgencias", "reclamos"],
            json!([{ "cliente": "Quiero un turno para la semana que viene", "bot": "¡Dale! ¿Para qué servicio sería?" }]),
            "Servicios:\nProfesionales:\nDirección:\nObras sociales / prepagas:\nPolítica de cancelación:",
            json!({ "agenda": true, "ubicacion": true }),
        ),
        "inmobiliaria" => (
            "Calificás a los interesados: qué buscan (compra/alquiler), zona, presupuesto, ambientes y cuándo. Guardá el lead y ofrecé coordinar una visita o una llamada con un asesor.",
            vec!["negociación de precio", "temas legales o contractuales"],
            json!([{ "cliente": "Busco depto para alquilar", "bot": "¡Genial! ¿En qué zona estás buscando y para cuándo lo necesitarías?" }]),
            "Zonas en las que trabajamos:\nRequisitos para alquilar:\nHonorarios:\nHorario de visitas:",
            json!({ "agenda": true }),
        ),
        "comercio" => (
            "Ayudás a encontrar productos, informar precios y stock (siempre consultando el catálogo), y armar pedidos. Informá formas de pago y envío.",
            vec!["devoluciones y garantías", "reclamos por envíos"],
            json!([{ "cliente": "¿Tienen stock de la remera negra en M?", "bot": "¡Dejame fijarme! 👀" }]),
            "Envíos (zonas, costos y tiempos):\nMedios de pago:\nCambios y devoluciones:\nDirección / retiro:",
            json!({ "pedidos": true, "catalogo": true }),
        ),
        "b2b" => (
            "Atendés consultas de empresas. Entendé la necesidad (empresa, rubro, tamaño del proyecto, plazos, ubicación) y calificá el lead. Ofrecé coordinar una reunión con el equipo comercial. No des presupuestos cerrados: eso lo hace el equipo.",
            vec!["presupuestos y precios finales", "condiciones contractuales"],
            json!([{ "cliente": "Necesito automatizar mi depósito", "bot": "¡Buenísimo! Para orientarte mejor: ¿qué tipo de mercadería manejan y de cuántos m² es el depósito aproximadamente?" }]),
            "Qué hacemos:\nSoluciones / productos:\nZonas donde trabajamos:\nCasos de éxito:",
            json!({ "agenda": false }),
        ),
        _ => ("Respondé consultas sobre el negocio y ayudá al cliente a resolver lo que necesita.", vec!["reclamos"], json!([]), "Qué hacemos:\nHorarios:\nDirección:\nMedios de pago:", json!({})),
    };
    let mut b = base;
    b["instrucciones"] = json!(instr);
    b["temas_sensibles"] = json!(sensibles);
    b["ejemplos"] = ejemplos;
    b["info_negocio"] = json!(info);
    for (k, v) in herr.as_object().unwrap() {
        b["herramientas"][k] = v.clone();
    }
    b
}

pub async fn crear_desde_plantilla(app: &Estado, empresa_id: &str, empresa_nombre: &str, rubro: &str) -> anyhow::Result<String> {
    let mut b = plantilla(rubro, empresa_nombre);
    b["empresa_id"] = json!(empresa_id);
    b["nombre"] = json!(format!("Bot de {empresa_nombre}"));
    let fila: Value = app.db.tabla("bots").insertar(b).await?;
    Ok(fila["id"].as_str().unwrap_or_default().to_string())
}

// ---------- Lista ----------

async fn lista(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>) -> Res<Markup> {
    exigir_admin(&s, &eid)?;
    let bots: Vec<Bot> = app.db.tabla("bots").eq("empresa_id", &eid).orden("creado", false).lista().await?;
    let canales: Vec<Value> = app.db.tabla("canales").select("bot_id,tipo,nombre").eq("empresa_id", &eid).lista().await?;
    Ok(ui::pagina(
        &s,
        Some(&eid),
        "bots",
        "Bots",
        html! {
            div class="grilla" {
                @for b in &bots {
                    div class="tarjeta" {
                        div class="fila entre" {
                            h2 style="margin:0" { (b.nombre) }
                            @if b.activo { (ui::chip("activo", "ok")) } @else { (ui::chip("pausado", "error")) }
                        }
                        p class="suave" { (b.nombre_asistente) " · " (PLANTILLAS.iter().find(|p| p.0 == b.plantilla).map(|p| p.1).unwrap_or("General")) " · v" (b.version) }
                        p { small { "Canales: "
                            @let cs: Vec<String> = canales.iter().filter(|c| c["bot_id"].as_str() == Some(b.id.as_str())).map(|c| format!("{} ({})", c["nombre"].as_str().unwrap_or(""), c["tipo"].as_str().unwrap_or(""))).collect();
                            @if cs.is_empty() { "ninguno todavía" } @else { (cs.join(", ")) }
                        } }
                        div class="fila" {
                            a class="btn primario" href={ "/e/" (eid) "/bots/" (b.id) } { "Configurar y probar" }
                            form method="post" action={ "/e/" (eid) "/bots/" (b.id) "/duplicar" } { button class="btn" { "Duplicar" } }
                        }
                    }
                }
                div class="tarjeta" {
                    h2 { "Nuevo bot" }
                    form method="post" action={ "/e/" (eid) "/bots" } class="pila" {
                        label { "Nombre interno" input name="nombre" required placeholder="Ej: Ventas Instagram"; }
                        label { "Plantilla" select name="plantilla" { @for (v, t) in PLANTILLAS { option value=(v) { (t) } } } }
                        button class="btn" { "Crear" }
                    }
                }
            }
        },
    ))
}

async fn crear(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): Form<HashMap<String, String>>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let empresa = motor::empresa(&app, &eid).await?;
    let id = crear_desde_plantilla(&app, &eid, &empresa.nombre, f.get("plantilla").map(String::as_str).unwrap_or("general")).await?;
    if let Some(n) = f.get("nombre").filter(|n| !n.trim().is_empty()) {
        app.db.tabla("bots").eq("id", &id).actualizar(json!({ "nombre": n.trim() })).await?;
    }
    auditar(&app, &s, Some(&eid), "crear", "bot", &id, json!({})).await;
    Ok(Redirect::to(&format!("/e/{eid}/bots/{id}")).into_response())
}

async fn bot_de(app: &Estado, eid: &str, bid: &str) -> Res<Bot> {
    let b: Option<Bot> = app.db.tabla("bots").eq("id", bid).eq("empresa_id", eid).uno().await?;
    b.ok_or_else(AppError::no_encontrado)
}

async fn duplicar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, bid)): Path<(String, String)>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let b = bot_de(&app, &eid, &bid).await?;
    let mut v = serde_json::to_value(&b)?;
    let o = v.as_object_mut().unwrap();
    o.remove("id");
    o.insert("nombre".into(), json!(format!("{} (copia)", b.nombre)));
    o.insert("version".into(), json!(1));
    let nuevo: Value = app.db.tabla("bots").insertar(v).await?;
    Ok(Redirect::to(&format!("/e/{eid}/bots/{}", nuevo["id"].as_str().unwrap_or_default())).into_response())
}

async fn borrar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, bid)): Path<(String, String)>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    app.db.tabla("bots").eq("id", &bid).eq("empresa_id", &eid).borrar().await?;
    auditar(&app, &s, Some(&eid), "borrar", "bot", &bid, json!({})).await;
    Ok(([("HX-Redirect", format!("/e/{eid}/bots"))], "").into_response())
}

// ---------- Editor ----------

fn ejemplos_a_texto(v: &Value) -> String {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|e| format!("Cliente: {}\nBot: {}", e["cliente"].as_str().unwrap_or(""), e["bot"].as_str().unwrap_or("")))
                .collect::<Vec<_>>()
                .join("\n\n")
        })
        .unwrap_or_default()
}

fn texto_a_ejemplos(t: &str) -> Value {
    let mut out = Vec::new();
    for bloque in t.replace("\r\n", "\n").split("\n\n") {
        let mut cliente = String::new();
        let mut bot = String::new();
        for l in bloque.lines() {
            if let Some(c) = l.strip_prefix("Cliente:") {
                cliente = c.trim().into();
            } else if let Some(b) = l.strip_prefix("Bot:") {
                bot = b.trim().into();
            } else if !bot.is_empty() {
                bot.push('\n');
                bot.push_str(l.trim());
            }
        }
        if !cliente.is_empty() && !bot.is_empty() {
            out.push(json!({ "cliente": cliente, "bot": bot }));
        }
    }
    Value::Array(out)
}

fn check(nombre: &str, texto: &str, valor: bool) -> Markup {
    html! { label class="check" { input type="checkbox" name=(nombre) checked[valor]; span { (texto) } } }
}

async fn editor(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, bid)): Path<(String, String)>) -> Res<Markup> {
    exigir_admin(&s, &eid)?;
    let b = bot_de(&app, &eid, &bid).await?;
    let versiones: Vec<Value> = app.db.tabla("bot_versiones").select("version,creada,perfiles(nombre)").eq("bot_id", &bid).orden("version", true).limite(15).lista().await?;
    let voces = if app.cfg.elevenlabs_api_key.is_some() { crate::ia::voz::voces(&app).await.unwrap_or_default() } else { vec![] };
    let conv = motor::conversacion_prueba(&app, &b, &s.usuario_id, false).await?;
    let mensajes = mensajes_prueba(&app, &conv.id).await?;
    let tz = motor::empresa(&app, &eid).await?.tz();
    let e = &b.estilo;
    let h = &b.herramientas;
    let d = &b.derivacion;
    let n = &b.naturalidad;
    let com = &h["comentarios"];
    let gasto: f64 = app.db.rpc("costo_mes", json!({ "p_empresa": eid, "p_bot": bid })).await.unwrap_or(0.0);

    Ok(ui::pagina(
        &s,
        Some(&eid),
        "bots",
        &b.nombre,
        html! {
            div style="display:grid;gap:16px;grid-template-columns:repeat(auto-fit,minmax(min(100%,420px),1fr));align-items:start" {
            form hx-post={ "/e/" (eid) "/bots/" (bid) } hx-target="#avisos" {
                details class="bloque" open {
                    summary { "1. Identidad" }
                    div class="cuerpo" {
                        div class="columnas" {
                            label { "Nombre interno" input name="nombre" value=(b.nombre) required; }
                            label { "Nombre del asistente" span class="ayuda" { "Cómo se llama ante los clientes" } input name="nombre_asistente" value=(b.nombre_asistente) required; }
                        }
                        label { "Cómo se presenta (opcional)" input name="presentacion" value=(b.presentacion) placeholder="Ej: Soy Sofi, del equipo de Pizzería Napoli"; }
                        label { "Mensaje de bienvenida" textarea name="mensaje_bienvenida" { (b.mensaje_bienvenida) } }
                        (check("revela_ia", "Se presenta como asistente virtual (recomendado por las políticas de Meta)", b.revela_ia))
                        (check("activo", "Bot activo (si lo pausás, los chats quedan para el equipo)", b.activo))
                    }
                }
                details class="bloque" {
                    summary { "2. Estilo" }
                    div class="cuerpo" {
                        div class="columnas" {
                            label { "Formalidad: 1 cercano · 5 formal" input type="range" name="formalidad" min="1" max="5" value=(e["formalidad"].as_i64().unwrap_or(3)); }
                            label { "Orientación a venta: 1 informa · 5 vende" input type="range" name="venta" min="1" max="5" value=(e["venta"].as_i64().unwrap_or(2)); }
                            label { "Trato" select name="trato" { @for (v, t) in [("vos", "Vos"), ("tu", "Tú"), ("usted", "Usted")] { option value=(v) selected[e["trato"] == v] { (t) } } } }
                            label { "Emojis" select name="emojis" { @for (v, t) in [("nunca", "Nunca"), ("pocos", "Pocos"), ("muchos", "Muchos")] { option value=(v) selected[e["emojis"] == v] { (t) } } } }
                            label { "Largo de respuestas" select name="largo" { @for (v, t) in [("corto", "Corto"), ("medio", "Medio"), ("largo", "Largo")] { option value=(v) selected[e["largo"] == v] { (t) } } } }
                            label { "Idioma" select name="idioma" { @for (v, t) in [("auto", "El del cliente"), ("español", "Siempre español"), ("inglés", "Siempre inglés"), ("portugués", "Siempre portugués")] { option value=(v) selected[b.idioma == v] { (t) } } } }
                        }
                    }
                }
                details class="bloque" open {
                    summary { "3. Información del negocio" }
                    div class="cuerpo" {
                        p class="ayuda" { "Todo lo que el bot necesita saber: qué ofrecen, precios, horarios, dirección, medios de pago, políticas, preguntas frecuentes. Lo que no esté acá, el bot no lo inventa." }
                        textarea name="info_negocio" class="alto" style="min-height:320px" { (b.info_negocio) }
                    }
                }
                details class="bloque" {
                    summary { "4. Instrucciones y reglas" }
                    div class="cuerpo" {
                        label { "Instrucciones" span class="ayuda" { "Qué tiene que lograr el bot y cómo" } textarea name="instrucciones" class="alto" { (b.instrucciones) } }
                        label { "Reglas" span class="ayuda" { "Una por línea. Ej: \"Nunca ofrezcas descuentos\", \"Siempre mencioná el envío gratis desde $50.000\"" }
                            textarea name="reglas" { (Bot::lista(&b.reglas).join("\n")) } }
                        label { "Temas sensibles (siempre derivan a una persona)" span class="ayuda" { "Uno por línea" }
                            textarea name="temas_sensibles" { (Bot::lista(&b.temas_sensibles).join("\n")) } }
                    }
                }
                details class="bloque" {
                    summary { "5. Ejemplos de conversación" }
                    div class="cuerpo" {
                        p class="ayuda" { "Escribí diálogos modelo con este formato, separados por una línea en blanco. Es lo que mejor define el tono." }
                        textarea name="ejemplos" class="alto" placeholder="Cliente: ¿Hacen envíos?\nBot: ¡Sí! Enviamos a todo el país 🚚 ¿A qué zona sería?" { (ejemplos_a_texto(&b.ejemplos)) }
                    }
                }
                details class="bloque" {
                    summary { "6. Herramientas" }
                    div class="cuerpo" {
                        (check("h_derivar", "Derivar a una persona del equipo", h["derivar"].as_bool().unwrap_or(true)))
                        (check("h_leads", "Capturar leads", b.herramienta("leads")))
                        label { "Datos a pedirle a los leads" span class="ayuda" { "Uno por línea" }
                            textarea name="h_leads_campos" { (Bot::lista(&h["leads"]["campos"]).join("\n")) } }
                        (check("h_agenda", "Agendar turnos (usa la Agenda)", b.herramienta("agenda")))
                        (check("h_catalogo", "Consultar el catálogo y enviar fotos", b.herramienta("catalogo")))
                        (check("h_pedidos", "Tomar pedidos", b.herramienta("pedidos")))
                        (check("h_ubicacion", "Enviar la ubicación de las sucursales", b.herramienta("ubicacion")))
                        p class="ayuda" { "Las APIs propias y los conectores MCP se configuran en Integraciones." }
                        h3 { "Comentarios de Instagram" }
                        (check("c_activo", "Atender comentarios de las publicaciones", com["activo"].as_bool().unwrap_or(false)))
                        (check("c_publico", "Responder en público las consultas", com["responder_publico"].as_bool().unwrap_or(false)))
                        label { "Palabras clave que disparan un mensaje privado" span class="ayuda" { "Una por línea. Ej: PRECIO, INFO" }
                            textarea name="c_palabras" { (Bot::lista(&com["palabras"]).join("\n")) } }
                        label { "Mensaje privado fijo (vacío = lo escribe la IA)" textarea name="c_mensaje" { (com["mensaje_dm"].as_str().unwrap_or("")) } }
                    }
                }
                details class="bloque" {
                    summary { "7. Paso a humano" }
                    div class="cuerpo" {
                        (check("d_pedido", "Cuando el cliente lo pide", b.deriva_por("pedido")))
                        (check("d_no_sabe", "Cuando el bot no sabe resolver", b.deriva_por("no_sabe")))
                        (check("d_enojo", "Cliente enojado o reclamo", b.deriva_por("enojo")))
                        (check("d_sensibles", "Temas sensibles", b.deriva_por("sensibles")))
                        (check("d_lead_caliente", "Lead caliente (avisa a un vendedor)", b.deriva_por("lead_caliente")))
                        (check("d_copiloto", "Copiloto: sugerir respuestas al equipo mientras atiende", d["copiloto"].as_bool().unwrap_or(true)))
                        label { "Volver al bot si el equipo no responde en (horas, 0 = nunca)" input type="number" name="horas_retorno_bot" min="0" max="168" value=(d["horas_retorno_bot"].as_i64().unwrap_or(12)); }
                    }
                }
                details class="bloque" {
                    summary { "8. Naturalidad" }
                    div class="cuerpo" {
                        label { "Esperar a que el cliente termine de escribir (segundos)" input type="number" name="agrupar_seg" min="0" max="20" value=(n["agrupar_seg"].as_u64().unwrap_or(6)); }
                        (check("leido", "Marcar como leído", n["leido"].as_bool().unwrap_or(true)))
                        (check("escribiendo", "Mostrar \"escribiendo...\"", n["escribiendo"].as_bool().unwrap_or(true)))
                        (check("partir", "Partir respuestas largas en varios mensajes", n["partir"].as_bool().unwrap_or(true)))
                    }
                }
                details class="bloque" {
                    summary { "9. Audio" }
                    div class="cuerpo" {
                        (check("audio", "Si el cliente manda un audio, responder con audio", b.audio["responder_con_audio"].as_bool().unwrap_or(false)))
                        @if voces.is_empty() {
                            p class="ayuda" { "Para responder con voz hay que configurar ELEVENLABS_API_KEY en el servidor." }
                        } @else {
                            label { "Voz" select name="voz_id" { @for (id, nombre) in &voces { option value=(id) selected[b.audio["voz_id"].as_str() == Some(id.as_str())] { (nombre) } } } }
                        }
                        p class="ayuda" { "Los audios que mandan los clientes siempre se transcriben y el bot los entiende." }
                    }
                }
                details class="bloque" {
                    summary { "10. Seguimiento y encuestas" }
                    div class="cuerpo" {
                        (check("s_activo", "Escribirle a los leads que dejaron de responder", b.seguimiento["activo"].as_bool().unwrap_or(false)))
                        label { "Cuándo (horas desde que dejó de responder, separadas por coma)" input name="s_horas" value=(b.seguimiento["horas"].as_array().map(|a| a.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")).unwrap_or("24, 72".into())); }
                        label { "Mensaje fijo (vacío = lo escribe la IA según la charla; {nombre} se reemplaza)" textarea name="s_mensaje" { (b.seguimiento["mensaje"].as_str().unwrap_or("")) } }
                        (check("e_activo", "Encuesta 1-5 después de un turno o un pedido entregado", b.encuesta["activo"].as_bool().unwrap_or(false)))
                        label { "Link para dejar reseña (Google)" span class="ayuda" { "Se envía a quienes califican 4 o 5" } input name="e_link" value=(b.encuesta["link_resena"].as_str().unwrap_or("")) placeholder="https://g.page/r/..."; }
                    }
                }
                details class="bloque" {
                    summary { "11. Modelo y costos" }
                    div class="cuerpo" {
                        div class="columnas" {
                            label { "Modelo de IA" select name="modelo" { @for (v, t) in claude::MODELOS { option value=(v) selected[b.modelo == *v] { (t) } } } }
                            label { "Esfuerzo de razonamiento" select name="esfuerzo" { @for (v, t) in [("low", "Bajo (rápido)"), ("medium", "Medio"), ("high", "Alto")] { option value=(v) selected[b.esfuerzo == v] { (t) } } } }
                            label { "Tope de gasto mensual (USD, vacío = sin tope)" input type="number" step="0.5" min="0" name="tope" value=[b.tope_mensual_usd]; }
                            label { "Al llegar al tope" select name="accion_tope" {
                                option value="modelo_barato" selected[b.accion_tope == "modelo_barato"] { "Pasar a Haiku (más barato)" }
                                option value="derivar" selected[b.accion_tope == "derivar"] { "Derivar todo al equipo" }
                            } }
                        }
                        p class="ayuda" { "Gastado este mes: " b { "US$ " (format!("{gasto:.2}")) } }
                    }
                }
                div class="fila" style="position:sticky;bottom:0;background:var(--fondo);padding:10px 0" {
                    button class="btn primario" { "Guardar (versión " (b.version + 1) ")" }
                    button type="button" class="btn peligro" hx-post={ "/e/" (eid) "/bots/" (bid) "/borrar" } hx-confirm="¿Borrar este bot? Los canales quedan sin bot." { "Borrar bot" }
                }
                @if !versiones.is_empty() {
                    details class="bloque" {
                        summary { "Versiones anteriores" }
                        div class="cuerpo" { @for v in &versiones {
                            div class="fila entre" {
                                span { "v" (v["version"]) " · " (v["creada"].as_str().and_then(|c| c.parse().ok()).map(|c| ui::fecha_hora(c, tz)).unwrap_or_default()) " · " (v["perfiles"]["nombre"].as_str().unwrap_or("")) }
                                button type="button" class="btn chico" hx-post={ "/e/" (eid) "/bots/" (bid) "/restaurar/" (v["version"]) } hx-confirm="¿Volver a esta versión? La actual queda guardada." { "Restaurar" }
                            }
                        } }
                    }
                }
            }
            div style="position:sticky;top:72px" {
                div class="fila entre" style="margin-bottom:8px" {
                    h2 style="margin:0" { "Probador" }
                    button class="btn chico" hx-post={ "/e/" (eid) "/bots/" (bid) "/probar/reiniciar" } hx-target="#chat-prueba" { "Reiniciar" }
                }
                p class="ayuda" { "Chateá con el bot como si fueras un cliente. Usa la configuración guardada." }
                div class="probador" {
                    div class="mensajes" id="chat-prueba" { (burbujas_prueba(&mensajes, tz)) }
                    div class="compositor" {
                        form hx-post={ "/e/" (eid) "/bots/" (bid) "/probar" } hx-target="#chat-prueba" data-limpiar hx-disabled-elt="find button" {
                            textarea name="texto" rows="1" placeholder="Escribí un mensaje..." data-enviar required {}
                            button class="btn primario" { "Enviar" }
                        }
                    }
                }
            }
            }
        },
    ))
}

async fn mensajes_prueba(app: &Estado, conv: &str) -> anyhow::Result<Vec<Mensaje>> {
    app.db.tabla("mensajes").eq("conversacion_id", conv).orden("id", false).limite(200).lista().await
}

pub fn burbujas_prueba(ms: &[Mensaje], tz: chrono_tz::Tz) -> Markup {
    html! {
        @if ms.is_empty() { div class="vacio" { "Escribí algo para empezar." } }
        @for m in ms { (super::bandeja::burbuja(m, tz, None)) }
    }
}

fn csv_numeros(s: &str) -> Vec<i64> {
    s.split(',').filter_map(|x| x.trim().parse::<i64>().ok()).filter(|x| *x > 0).collect()
}

async fn guardar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, bid)): Path<(String, String)>, Form(f): Form<HashMap<String, String>>) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let b = bot_de(&app, &eid, &bid).await?;
    let t = |k: &str| f.get(k).map(|v| v.trim().to_string()).unwrap_or_default();
    let on = |k: &str| ui::marcado(&f.get(k).cloned());
    let num = |k: &str, def: i64| t(k).parse::<i64>().unwrap_or(def);

    // Se conserva la configuración previa como versión.
    app.db
        .tabla("bot_versiones")
        .insertar_varios(json!({ "bot_id": bid, "version": b.version, "config": serde_json::to_value(&b)?, "autor_id": s.usuario_id }))
        .await
        .ok();

    let mut herramientas = b.herramientas.clone();
    herramientas["derivar"] = json!(on("h_derivar"));
    herramientas["leads"] = json!({ "activo": on("h_leads"), "campos": lineas(&t("h_leads_campos")) });
    for k in ["agenda", "catalogo", "pedidos", "ubicacion"] {
        herramientas[k] = json!(on(&format!("h_{k}")));
    }
    herramientas["comentarios"] = json!({
        "activo": on("c_activo"), "responder_publico": on("c_publico"),
        "palabras": lineas(&t("c_palabras")), "mensaje_dm": t("c_mensaje")
    });
    let modelo = claude::MODELOS.iter().map(|m| m.0).find(|m| *m == t("modelo")).unwrap_or(claude::HAIKU);
    let esfuerzo = match t("esfuerzo").as_str() {
        e @ ("low" | "medium" | "high") => e.to_string(),
        _ => "low".into(),
    };

    let cambios = json!({
        "nombre": t("nombre"), "nombre_asistente": t("nombre_asistente"), "presentacion": t("presentacion"),
        "mensaje_bienvenida": t("mensaje_bienvenida"), "revela_ia": on("revela_ia"), "activo": on("activo"),
        "estilo": { "formalidad": num("formalidad", 3), "venta": num("venta", 2), "trato": t("trato"), "emojis": t("emojis"), "largo": t("largo") },
        "idioma": t("idioma"), "info_negocio": t("info_negocio"), "instrucciones": t("instrucciones"),
        "reglas": lineas(&t("reglas")), "temas_sensibles": lineas(&t("temas_sensibles")), "ejemplos": texto_a_ejemplos(&t("ejemplos")),
        "herramientas": herramientas,
        "derivacion": {
            "pedido": on("d_pedido"), "no_sabe": on("d_no_sabe"), "enojo": on("d_enojo"), "sensibles": on("d_sensibles"),
            "lead_caliente": on("d_lead_caliente"), "copiloto": on("d_copiloto"), "horas_retorno_bot": num("horas_retorno_bot", 12)
        },
        "naturalidad": { "agrupar_seg": num("agrupar_seg", 6).clamp(0, 20), "leido": on("leido"), "escribiendo": on("escribiendo"), "partir": on("partir") },
        "audio": { "responder_con_audio": on("audio"), "voz_id": f.get("voz_id").cloned().or_else(|| b.audio["voz_id"].as_str().map(str::to_string)) },
        "seguimiento": { "activo": on("s_activo"), "horas": csv_numeros(&t("s_horas")), "mensaje": t("s_mensaje") },
        "encuesta": { "activo": on("e_activo"), "link_resena": t("e_link") },
        "modelo": modelo, "esfuerzo": esfuerzo,
        "tope_mensual_usd": t("tope").replace(',', ".").parse::<f64>().ok().filter(|x| *x > 0.0),
        "accion_tope": if t("accion_tope") == "derivar" { "derivar" } else { "modelo_barato" },
        "version": b.version + 1
    });
    app.db.tabla("bots").eq("id", &bid).actualizar(cambios).await?;
    auditar(&app, &s, Some(&eid), "editar", "bot", &bid, json!({ "version": b.version + 1 })).await;
    Ok(Html(ui::aviso_ok(&format!("Guardado como versión {}. Ya podés probarlo.", b.version + 1)).into_string()))
}

async fn restaurar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, bid, version)): Path<(String, String, i32)>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let actual = bot_de(&app, &eid, &bid).await?;
    let v: Value = app.db.tabla("bot_versiones").eq("bot_id", &bid).eq("version", version).uno().await?.ok_or_else(AppError::no_encontrado)?;
    app.db
        .tabla("bot_versiones")
        .insertar_varios(json!({ "bot_id": bid, "version": actual.version, "config": serde_json::to_value(&actual)?, "autor_id": s.usuario_id }))
        .await
        .ok();
    let mut config = v["config"].clone();
    if let Some(o) = config.as_object_mut() {
        for k in ["id", "empresa_id", "creado", "actualizado"] {
            o.remove(k);
        }
        o.insert("version".into(), json!(actual.version + 1));
    }
    app.db.tabla("bots").eq("id", &bid).actualizar(config).await?;
    auditar(&app, &s, Some(&eid), "restaurar", "bot", &bid, json!({ "version": version })).await;
    Ok(([("HX-Redirect", format!("/e/{eid}/bots/{bid}"))], "").into_response())
}

// ---------- Probador ----------

#[derive(Deserialize)]
struct Texto {
    texto: String,
}

async fn probar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, bid)): Path<(String, String)>, Form(f): Form<Texto>) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let b = bot_de(&app, &eid, &bid).await?;
    if app.cfg.anthropic_api_key.is_none() {
        return Err(AppError::invalido("Falta configurar ANTHROPIC_API_KEY en el servidor para que el bot pueda responder."));
    }
    let conv = motor::conversacion_prueba(&app, &b, &s.usuario_id, false).await?;
    motor::probar(&app, &conv, f.texto.trim()).await?;
    let tz = motor::empresa(&app, &eid).await?.tz();
    Ok(Html(burbujas_prueba(&mensajes_prueba(&app, &conv.id).await?, tz).into_string()))
}

#[derive(Deserialize)]
struct Nada {}

async fn reiniciar_prueba(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, bid)): Path<(String, String)>, _q: Query<Nada>) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let b = bot_de(&app, &eid, &bid).await?;
    motor::conversacion_prueba(&app, &b, &s.usuario_id, true).await?;
    Ok(Html(ui::vacio("Conversación reiniciada. Escribí algo para empezar.").into_string()))
}
