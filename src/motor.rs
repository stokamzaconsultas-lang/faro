//! Motor de conversaciones: recibe mensajes, decide quién responde y envía por el canal.

use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use base64::Engine;
use chrono::Utc;
use serde_json::{Value, json};

use crate::ia::turno::{Contexto, Salida};
use crate::ia::{claude, prompt, turno, voz};
use crate::meta::{Comentario, Entrante, EstadoMensaje, instagram, whatsapp};
use crate::modelos::{Bot, Canal, Contacto, Conversacion, Empresa, Mensaje};
use crate::{Estado, Fondo};

// ---------- Carga de entidades ----------

pub async fn empresa(app: &Estado, id: &str) -> Result<Empresa> {
    app.db.tabla("empresas").eq("id", id).uno().await?.ok_or_else(|| anyhow!("empresa inexistente"))
}
pub async fn bot(app: &Estado, id: &str) -> Result<Bot> {
    app.db.tabla("bots").eq("id", id).uno().await?.ok_or_else(|| anyhow!("bot inexistente"))
}
pub async fn conversacion(app: &Estado, id: &str) -> Result<Conversacion> {
    app.db.tabla("conversaciones").eq("id", id).uno().await?.ok_or_else(|| anyhow!("conversación inexistente"))
}
pub async fn contacto(app: &Estado, id: &str) -> Result<Contacto> {
    app.db.tabla("contactos").eq("id", id).uno().await?.ok_or_else(|| anyhow!("contacto inexistente"))
}
pub async fn canal(app: &Estado, id: &str) -> Result<Canal> {
    app.db.tabla("canales").eq("id", id).uno().await?.ok_or_else(|| anyhow!("canal inexistente"))
}

pub async fn token_canal(app: &Estado, canal: &Canal) -> Result<String> {
    if let Some(id) = &canal.token_id {
        if let Some(t) = app.db.leer_secreto(id).await? {
            return Ok(t);
        }
    }
    // Respaldo para el número de prueba de WhatsApp.
    std::env::var("WHATSAPP_TOKEN").ok().filter(|t| !t.is_empty()).ok_or_else(|| anyhow!("el canal {} no tiene token", canal.nombre))
}

// ---------- Recepción ----------

/// Guarda un mensaje entrante y agenda su procesamiento en segundo plano.
pub async fn recibir(app: &Estado, fondo: &Fondo, e: Entrante) -> Result<()> {
    let canal: Option<Canal> = app.db.tabla("canales").eq("tipo", &e.canal_tipo).eq("id_externo", &e.canal_externo).eq("activo", true).uno().await?;
    let Some(canal) = canal else {
        eprintln!("[motor] mensaje para canal desconocido {} {}", e.canal_tipo, e.canal_externo);
        return Ok(());
    };

    let contacto = asegurar_contacto(app, &canal, &e).await?;
    let conv = asegurar_conversacion(app, &canal, &contacto).await?;

    let autor = if e.eco { "humano" } else { "cliente" };
    let direccion = if e.eco { "saliente" } else { "entrante" };
    let insertados: Vec<Mensaje> = app
        .db
        .tabla("mensajes")
        .insertar_si_no_existe(
            json!({
                "conversacion_id": conv.id, "empresa_id": canal.empresa_id, "direccion": direccion, "autor": autor,
                "tipo": e.tipo, "texto": e.texto, "media": e.media, "datos": e.datos, "meta_id": e.meta_id
            }),
            "meta_id",
        )
        .await?;
    let Some(m) = insertados.into_iter().next() else {
        return Ok(()); // duplicado (Meta reenvía webhooks) o eco de un mensaje que mandamos nosotros
    };

    let ahora = Utc::now().to_rfc3339();
    if e.eco {
        // Alguien del equipo respondió desde la app oficial: el chat pasa a modo humano.
        app.db.tabla("conversaciones").eq("id", &conv.id).actualizar(json!({ "estado": "humano", "ultimo_humano": ahora, "ultimo_mensaje": ahora })).await?;
        return Ok(());
    }
    app.db
        .tabla("conversaciones")
        .eq("id", &conv.id)
        .actualizar(json!({ "ultimo_cliente": ahora, "ultimo_mensaje": ahora, "no_leidos": conv.no_leidos + 1 }))
        .await?;
    app.db.tabla("contactos").eq("id", &contacto.id).actualizar(json!({ "ultimo_mensaje": ahora })).await?;

    let app2 = app.clone();
    let (cid, mid) = (conv.id.clone(), m.id);
    fondo.lanzar(async move {
        if let Err(err) = procesar(&app2, &cid, mid, true).await {
            eprintln!("[motor] {err:#}");
        }
    });
    Ok(())
}

async fn asegurar_contacto(app: &Estado, canal: &Canal, e: &Entrante) -> Result<Contacto> {
    let existente: Option<Contacto> = app
        .db
        .tabla("contactos")
        .eq("empresa_id", &canal.empresa_id)
        .eq("canal_tipo", &canal.tipo)
        .eq("id_externo", &e.contacto_externo)
        .uno()
        .await?;
    if let Some(c) = existente {
        return Ok(c);
    }
    let mut nombre = e.nombre.clone();
    if nombre.is_none() && canal.tipo != "whatsapp" {
        if let Ok(token) = token_canal(app, canal).await {
            let cli = instagram::Cliente { app, tipo: &canal.tipo, cuenta_id: &canal.id_externo, token };
            nombre = cli.perfil(&e.contacto_externo).await;
        }
    }
    let filas: Vec<Contacto> = app
        .db
        .tabla("contactos")
        .upsert(
            json!({ "empresa_id": canal.empresa_id, "canal_tipo": canal.tipo, "id_externo": e.contacto_externo, "nombre": nombre, "telefono": e.telefono }),
            "empresa_id,canal_tipo,id_externo",
        )
        .await?;
    filas.into_iter().next().ok_or_else(|| anyhow!("no se pudo crear el contacto"))
}

/// Conversación abierta del contacto en ese canal; si no hay (o la última se cerró), crea una.
async fn asegurar_conversacion(app: &Estado, canal: &Canal, contacto: &Contacto) -> Result<Conversacion> {
    let abierta: Option<Conversacion> = app
        .db
        .tabla("conversaciones")
        .eq("contacto_id", &contacto.id)
        .eq("canal_id", &canal.id)
        .neq("estado", "cerrada")
        .orden("ultimo_mensaje", true)
        .uno()
        .await?;
    if let Some(c) = abierta {
        return Ok(c);
    }
    app.db
        .tabla("conversaciones")
        .insertar(json!({ "empresa_id": canal.empresa_id, "bot_id": canal.bot_id, "canal_id": canal.id, "contacto_id": contacto.id }))
        .await
}

pub async fn actualizar_estado(app: &Estado, e: EstadoMensaje) {
    if e.meta_id.is_empty() {
        return;
    }
    let estado = match e.estado.as_str() {
        "sent" => "enviado",
        "delivered" => "entregado",
        "read" => "leido",
        "failed" => "fallido",
        _ => return,
    };
    let mut cambios = json!({ "estado": estado });
    if let Some(err) = e.error {
        cambios["error"] = json!(err);
    }
    // No retroceder de "leído" a "entregado" si los webhooks llegan desordenados.
    let mut q = app.db.tabla("mensajes").eq("meta_id", &e.meta_id);
    if estado == "entregado" || estado == "enviado" {
        q = q.neq("estado", "leido");
    }
    let _ = q.actualizar(cambios).await;
}

// ---------- Procesamiento ----------

/// Procesa el mensaje `mensaje_id` de una conversación. `real` = viene de un canal (espera para agrupar).
pub async fn procesar(app: &Estado, conv_id: &str, mensaje_id: i64, real: bool) -> Result<()> {
    let mut conv = conversacion(app, conv_id).await?;
    let Some(bot_id) = conv.bot_id.clone() else {
        return Ok(()); // canal sin bot asignado: lo atiende el equipo
    };
    let bot = bot(app, &bot_id).await?;
    let empresa = empresa(app, &conv.empresa_id).await?;
    let contacto = contacto(app, &conv.contacto_id).await?;
    let canal = match &conv.canal_id {
        Some(id) => Some(canal(app, id).await?),
        None => None,
    };
    if !bot.activo || contacto.bloqueado || !empresa.activa {
        return Ok(());
    }

    let msg: Mensaje = app.db.tabla("mensajes").eq("id", mensaje_id).uno().await?.ok_or_else(|| anyhow!("mensaje inexistente"))?;
    let emisor = Emisor::nuevo(app, canal.as_ref()).await?;

    // Leído + "escribiendo..." apenas llega.
    if real && bot.naturalidad["leido"].as_bool().unwrap_or(true) && conv.estado == "bot" {
        emisor.leido(&contacto, msg.meta_id.as_deref(), bot.naturalidad["escribiendo"].as_bool().unwrap_or(true)).await;
    }

    if msg.media.is_some() {
        if let Err(e) = procesar_media(app, &emisor, &empresa, &bot, &msg).await {
            eprintln!("[media] {e:#}");
        }
    }

    // Anti-abuso: demasiados mensajes por minuto.
    if real {
        let n: i64 = app.db.rpc("mensajes_ultimo_minuto", json!({ "p_conversacion": conv.id })).await.unwrap_or(0);
        if n > empresa.limite_mensajes_min as i64 {
            if n == empresa.limite_mensajes_min as i64 + 1 {
                let aviso = "Estás enviando muchos mensajes seguidos. Esperá un momento y te respondo 🙏";
                enviar_y_guardar(app, &emisor, &conv, &contacto, &Salida::Texto(aviso.into()), "sistema", None).await?;
            }
            return Ok(());
        }
    }

    if real && comandos(app, &emisor, &empresa, &conv, &contacto, &msg).await? {
        return Ok(());
    }
    if real && responder_encuesta(app, &emisor, &empresa, &bot, &conv, &contacto, &msg).await? {
        return Ok(());
    }

    // Modo humano: la IA no responde; vuelve sola si el equipo no contestó en X horas.
    if conv.estado == "humano" {
        let horas = bot.derivacion["horas_retorno_bot"].as_i64().unwrap_or(12);
        let referencia = conv.ultimo_humano.or(conv.derivada_en).unwrap_or(conv.creada);
        if horas > 0 && Utc::now() - referencia > chrono::Duration::hours(horas) {
            app.db.tabla("conversaciones").eq("id", &conv.id).actualizar(json!({ "estado": "bot", "sugerencia": null })).await?;
            conv.estado = "bot".into();
        } else {
            if bot.derivacion["copiloto"].as_bool().unwrap_or(true) {
                let _ = copiloto(app, &conv.id).await;
            }
            return Ok(());
        }
    }
    if conv.estado == "cerrada" {
        app.db.tabla("conversaciones").eq("id", &conv.id).actualizar(json!({ "estado": "bot" })).await?;
    }

    // Agrupar mensajes seguidos: si llega otro durante la espera, ese turno se encarga.
    if real {
        let espera = bot.naturalidad["agrupar_seg"].as_u64().unwrap_or(6).min(20);
        if espera > 0 {
            tokio::time::sleep(Duration::from_secs(espera)).await;
            let ultimo: Option<Value> = app.db.tabla("mensajes").select("id").eq("conversacion_id", &conv.id).eq("direccion", "entrante").orden("id", true).uno().await?;
            if ultimo.and_then(|u| u["id"].as_i64()).is_some_and(|id| id > mensaje_id) {
                return Ok(());
            }
            // El estado pudo cambiar durante la espera (un humano tomó el chat).
            if conversacion(app, &conv.id).await?.estado == "humano" {
                return Ok(());
            }
        }
    }

    // Tope de gasto mensual.
    let mut modelo = bot.modelo.clone();
    if let Some(tope) = bot.tope_mensual_usd.filter(|t| *t > 0.0) {
        let gastado: f64 = app.db.rpc("costo_mes", json!({ "p_empresa": empresa.id, "p_bot": bot.id })).await.unwrap_or(0.0);
        if gastado >= tope {
            if bot.accion_tope == "derivar" {
                derivar(app, &empresa, &conv, &contacto, "tope_gasto", "Se alcanzó el tope de gasto mensual del bot").await?;
                return Ok(());
            }
            modelo = claude::HAIKU.into();
        }
    }

    let historial = historial(app, &conv.id).await?;
    if historial.is_empty() {
        return Ok(());
    }
    let mut ctx = Contexto {
        app: app.clone(),
        empresa,
        bot,
        conv,
        contacto,
        canal: canal.clone(),
        modelo,
        salidas: vec![],
        derivado: None,
        uso: Default::default(),
        externas: vec![],
    };
    let resultado = turno::responder(&mut ctx, historial).await;
    crate::ia::registrar_uso(app, &ctx.empresa.id, Some(&ctx.bot.id), "anthropic", &ctx.modelo, ctx.uso.json(), ctx.uso.costo).await;
    if let Err(e) = resultado {
        eprintln!("[motor] falló Claude: {e:#}");
        let _ = app
            .db
            .tabla("mensajes")
            .insertar_varios(json!({ "conversacion_id": ctx.conv.id, "empresa_id": ctx.empresa.id, "direccion": "saliente", "autor": "sistema", "texto": format!("El bot no pudo responder: {e}"), "estado": "fallido" }))
            .await;
        return Ok(());
    }

    // Enviar respuestas.
    let partir = ctx.bot.naturalidad["partir"].as_bool().unwrap_or(true);
    let con_audio = ctx.bot.audio["responder_con_audio"].as_bool().unwrap_or(false) && msg.tipo == "audio";
    let salidas = preparar_salidas(std::mem::take(&mut ctx.salidas), partir && !con_audio);
    let mut primero = true;
    for s in &salidas {
        if !primero && real {
            tokio::time::sleep(Duration::from_millis(900)).await;
        }
        primero = false;
        if con_audio {
            if let Salida::Texto(t) = s {
                if let Some(voz_id) = ctx.bot.audio["voz_id"].as_str() {
                    match enviar_audio(app, &emisor, &ctx, t, voz_id).await {
                        Ok(()) => continue,
                        Err(e) => eprintln!("[audio] {e:#}; se envía como texto"),
                    }
                }
            }
        }
        if let Err(e) = enviar_y_guardar(app, &emisor, &ctx.conv, &ctx.contacto, s, "bot", None).await {
            eprintln!("[motor] envío: {e:#}");
        }
    }

    if let Some((motivo, resumen)) = ctx.derivado.clone() {
        derivar(app, &ctx.empresa, &ctx.conv, &ctx.contacto, &motivo, &resumen).await?;
    }
    Ok(())
}

/// Comandos del cliente: BAJA (deja de recibir campañas) y BORRAR MIS DATOS. Devuelve true si lo manejó.
async fn comandos(app: &Estado, emisor: &Emisor<'_>, empresa: &Empresa, conv: &Conversacion, contacto: &Contacto, msg: &Mensaje) -> Result<bool> {
    let texto = msg.texto.as_deref().unwrap_or_default().trim().to_uppercase();
    match texto.trim_end_matches(['.', '!']) {
        "BAJA" | "STOP" | "DESUSCRIBIR" => {
            app.db.tabla("contactos").eq("id", &contacto.id).actualizar(json!({ "baja_marketing": true })).await?;
            enviar_y_guardar(app, emisor, conv, contacto, &Salida::Texto("Listo, no vas a recibir más promociones. Podés seguir escribiéndonos cuando quieras.".into()), "bot", None).await?;
            Ok(true)
        }
        "BORRAR MIS DATOS" => {
            enviar_y_guardar(app, emisor, conv, contacto, &Salida::Texto("Recibimos tu pedido: eliminamos tus datos y el historial de esta conversación. ¡Gracias por escribirnos!".into()), "bot", None).await?;
            crate::notificar::equipo(app, empresa, "Pedido de eliminación de datos", &format!("Se eliminaron los datos de {}", contacto.nombre_visible()), &format!("/e/{}", empresa.id)).await;
            app.db.tabla("contactos").eq("id", &contacto.id).borrar().await?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// Si el cliente responde 1-5 a una encuesta pendiente, la registra y contesta. Devuelve true si la manejó.
async fn responder_encuesta(app: &Estado, emisor: &Emisor<'_>, empresa: &Empresa, bot: &Bot, conv: &Conversacion, contacto: &Contacto, msg: &Mensaje) -> Result<bool> {
    let texto = msg.texto.as_deref().unwrap_or_default().trim();
    let Some(puntaje) = texto.parse::<i16>().ok().filter(|p| (1..=5).contains(p)) else {
        return Ok(false);
    };
    let pendiente: Option<Value> = app
        .db
        .tabla("encuestas")
        .eq("contacto_id", &contacto.id)
        .es_nulo("respondida")
        .gt("enviada", (Utc::now() - chrono::Duration::days(3)).to_rfc3339())
        .orden("enviada", true)
        .uno()
        .await?;
    let Some(enc) = pendiente else { return Ok(false) };
    app.db
        .tabla("encuestas")
        .eq("id", enc["id"].as_str().unwrap_or_default())
        .actualizar(json!({ "puntaje": puntaje, "respondida": Utc::now().to_rfc3339() }))
        .await?;
    let link = bot.encuesta["link_resena"].as_str().filter(|l| !l.is_empty());
    let respuesta = match (puntaje, link) {
        (4..=5, Some(l)) => format!("¡Gracias! 🙌 Nos ayudaría muchísimo si nos dejás una reseña: {l}"),
        (4..=5, None) => "¡Muchas gracias por tu calificación! 🙌".to_string(),
        _ => {
            crate::notificar::equipo(app, empresa, "Encuesta con puntaje bajo", &format!("{} calificó {puntaje}/5", contacto.nombre_visible()), &format!("/e/{}/bandeja?c={}", empresa.id, conv.id)).await;
            "Gracias por contarnos. Lamentamos que no haya sido una buena experiencia: alguien del equipo te va a contactar para entender qué pasó.".to_string()
        }
    };
    enviar_y_guardar(app, emisor, conv, contacto, &Salida::Texto(respuesta), "bot", None).await?;
    Ok(true)
}

/// Parte textos largos en burbujas (máx. 3) y descarta vacíos.
fn preparar_salidas(salidas: Vec<Salida>, partir: bool) -> Vec<Salida> {
    let mut out = Vec::new();
    for s in salidas {
        match s {
            Salida::Texto(t) if partir => {
                let partes: Vec<&str> = t.split("\n\n").map(str::trim).filter(|p| !p.is_empty()).collect();
                if partes.len() <= 3 {
                    out.extend(partes.into_iter().map(|p| Salida::Texto(p.to_string())));
                } else {
                    out.push(Salida::Texto(partes[0].to_string()));
                    out.push(Salida::Texto(partes[1].to_string()));
                    out.push(Salida::Texto(partes[2..].join("\n\n")));
                }
            }
            Salida::Texto(t) if t.trim().is_empty() => {}
            otra => out.push(otra),
        }
    }
    out
}

async fn enviar_audio(app: &Estado, emisor: &Emisor<'_>, ctx: &Contexto, texto: &str, voz_id: &str) -> Result<()> {
    let limpio = texto.replace('*', "");
    let mp3 = voz::sintetizar(app, &limpio, voz_id).await?;
    let costo = limpio.chars().count() as f64 / 1000.0 * 0.18;
    crate::ia::registrar_uso(app, &ctx.empresa.id, Some(&ctx.bot.id), "elevenlabs", "eleven_multilingual_v2", json!({ "caracteres": limpio.chars().count() }), costo).await;
    let ruta = format!("{}/{}/audio-{}.mp3", ctx.empresa.id, ctx.conv.id, uuid::Uuid::new_v4());
    app.db.subir("publico", &ruta, "audio/mpeg", mp3.clone()).await?;
    let url = app.db.url_publica("publico", &ruta);
    let meta_id = emisor.audio(&ctx.contacto, mp3, &url).await?;
    guardar_saliente(app, &ctx.conv, "bot", None, "audio", Some(texto), Some(json!({ "path": ruta, "bucket": "publico", "mime": "audio/mpeg" })), None, meta_id).await?;
    Ok(())
}

/// Descarga la media de un mensaje, la guarda en Storage y transcribe audios.
async fn procesar_media(app: &Estado, emisor: &Emisor<'_>, empresa: &Empresa, bot: &Bot, msg: &Mensaje) -> Result<()> {
    let media = msg.media.clone().unwrap_or_default();
    if media["path"].is_string() || media["sin_descarga"].as_bool().unwrap_or(false) {
        return Ok(());
    }
    let (datos, mime) = if let Some(id) = media["meta_id"].as_str() {
        emisor.bajar_media(id).await?
    } else if let Some(url) = media["url"].as_str() {
        let r = app.http.get(url).send().await?;
        let mime = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or(media["mime"].as_str().unwrap_or("application/octet-stream")).to_string();
        (r.bytes().await?.to_vec(), mime)
    } else {
        return Ok(());
    };
    let ext = match mime.split(';').next().unwrap_or_default() {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "application/pdf" => "pdf",
        m if m.starts_with("audio/") => "ogg",
        m if m.starts_with("video/") => "mp4",
        _ => "bin",
    };
    let ruta = format!("{}/{}/{}.{ext}", empresa.id, msg.conversacion_id, msg.id);
    app.db.subir("media", &ruta, &mime, datos.clone()).await?;
    let mut nueva = media.clone();
    nueva["path"] = json!(ruta);
    nueva["mime"] = json!(mime);

    let mut texto = msg.texto.clone();
    if msg.tipo == "audio" {
        match voz::transcribir(app, datos, &mime).await {
            Ok((t, seg)) => {
                crate::ia::registrar_uso(app, &empresa.id, Some(&bot.id), "groq", "whisper-large-v3-turbo", json!({ "segundos": seg }), voz::costo_transcripcion(seg)).await;
                nueva["transcripcion"] = json!(t);
                texto = Some(t);
            }
            Err(e) => eprintln!("[transcripción] {e:#}"),
        }
    }
    app.db.tabla("mensajes").eq("id", msg.id).actualizar(json!({ "media": nueva, "texto": texto })).await?;
    Ok(())
}

/// Pasa la conversación a humanos y avisa al equipo.
pub async fn derivar(app: &Estado, empresa: &Empresa, conv: &Conversacion, contacto: &Contacto, motivo: &str, resumen: &str) -> Result<()> {
    app.db
        .tabla("conversaciones")
        .eq("id", &conv.id)
        .actualizar(json!({ "estado": "humano", "motivo_derivacion": motivo, "derivada_en": Utc::now().to_rfc3339(), "resumen": resumen }))
        .await?;
    guardar_saliente(app, conv, "sistema", None, "texto", Some(&format!("Derivado a una persona ({motivo}): {resumen}")), None, None, None).await?;
    crate::notificar::equipo(
        app,
        empresa,
        "Chat esperando a una persona",
        &format!("{} — {resumen}", contacto.nombre_visible()),
        &format!("/e/{}/bandeja?c={}", empresa.id, conv.id),
    )
    .await;
    crate::notificar::evento(app, &empresa.id, "conversacion.derivada", json!({ "conversacion_id": conv.id, "motivo": motivo, "resumen": resumen, "contacto": contacto.nombre_visible() })).await;
    Ok(())
}

// ---------- Historial para Claude ----------

const MAX_HISTORIAL: usize = 40;

pub async fn historial(app: &Estado, conv_id: &str) -> Result<Vec<Value>> {
    let mut mensajes: Vec<Mensaje> = app.db.tabla("mensajes").eq("conversacion_id", conv_id).neq("autor", "sistema").orden("id", true).limite(MAX_HISTORIAL).lista().await?;
    mensajes.reverse();

    // Solo las últimas imágenes/PDF van como contenido visual (costo acotado).
    let mut visuales_restantes = 3;
    let mut bloques_por_msg: Vec<(String, Vec<Value>)> = Vec::new();
    for m in mensajes.iter().rev() {
        let rol = if m.autor == "cliente" { "user" } else { "assistant" };
        let mut bloques = Vec::new();
        let media = m.media.clone().unwrap_or_default();
        let es_visual = matches!(m.tipo.as_str(), "imagen" | "documento") && m.autor == "cliente";
        if es_visual && visuales_restantes > 0 {
            if let (Some(ruta), Some(mime)) = (media["path"].as_str(), media["mime"].as_str()) {
                if let Ok(datos) = app.db.bajar(media["bucket"].as_str().unwrap_or("media"), ruta).await {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&datos);
                    if mime.starts_with("image/") && datos.len() < 4_500_000 {
                        bloques.push(json!({ "type": "image", "source": { "type": "base64", "media_type": mime.split(';').next().unwrap_or(mime), "data": b64 } }));
                        visuales_restantes -= 1;
                    } else if mime == "application/pdf" && datos.len() < 20_000_000 {
                        bloques.push(json!({ "type": "document", "source": { "type": "base64", "media_type": "application/pdf", "data": b64 } }));
                        visuales_restantes -= 1;
                    }
                }
            }
        }
        let mut texto = m.texto.clone().unwrap_or_default();
        match m.tipo.as_str() {
            "audio" if m.autor == "cliente" => texto = format!("[Audio del cliente] {}", media["transcripcion"].as_str().unwrap_or(&texto)),
            "imagen" if bloques.is_empty() => texto = format!("[El cliente envió una imagen] {texto}"),
            "documento" if bloques.is_empty() => texto = format!("[El cliente envió un documento: {}] {texto}", media["nombre"].as_str().unwrap_or("archivo")),
            "sticker" => texto = "[sticker]".into(),
            "interactivo" if m.autor != "cliente" => {
                if let Some(ops) = m.datos.as_ref().and_then(|d| d["opciones"].as_array()) {
                    let ops: Vec<&str> = ops.iter().filter_map(|o| o.as_str()).collect();
                    texto = format!("{texto}\n(opciones: {})", ops.join(" / "));
                }
            }
            "ubicacion" if m.autor != "cliente" => texto = format!("[Enviaste la ubicación] {texto}"),
            _ => {}
        }
        if m.autor == "humano" {
            texto = format!("[Respondió una persona del equipo] {texto}");
        }
        if !texto.trim().is_empty() {
            bloques.push(json!({ "type": "text", "text": texto.trim() }));
        }
        if !bloques.is_empty() {
            bloques_por_msg.push((rol.to_string(), bloques));
        }
    }
    bloques_por_msg.reverse();

    // Unir mensajes consecutivos del mismo rol.
    let mut out: Vec<Value> = Vec::new();
    for (rol, bloques) in bloques_por_msg {
        match out.last_mut() {
            Some(ultimo) if ultimo["role"] == rol => {
                ultimo["content"].as_array_mut().unwrap().extend(bloques);
            }
            _ => out.push(json!({ "role": rol, "content": bloques })),
        }
    }
    if out.first().is_some_and(|m| m["role"] == "assistant") {
        out.insert(0, json!({ "role": "user", "content": [{ "type": "text", "text": "[Inicio de la conversación]" }] }));
    }
    // La API no acepta terminar en "assistant" (sería un prefill).
    if out.last().is_some_and(|m| m["role"] == "assistant") {
        return Ok(vec![]);
    }
    Ok(out)
}

/// Transcripción en texto plano (para resúmenes, copiloto y escenarios).
pub async fn transcripcion(app: &Estado, conv_id: &str, limite: usize) -> Result<String> {
    let mut ms: Vec<Mensaje> = app.db.tabla("mensajes").eq("conversacion_id", conv_id).orden("id", true).limite(limite).lista().await?;
    ms.reverse();
    Ok(ms
        .iter()
        .map(|m| {
            let quien = match m.autor.as_str() {
                "cliente" => "Cliente",
                "bot" => "Bot",
                "humano" => "Equipo",
                _ => "Sistema",
            };
            let t = m.media.as_ref().and_then(|x| x["transcripcion"].as_str()).map(str::to_string).or(m.texto.clone()).unwrap_or_else(|| format!("[{}]", m.tipo));
            format!("{quien}: {t}")
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

// ---------- Copiloto y resúmenes ----------

pub async fn copiloto(app: &Estado, conv_id: &str) -> Result<String> {
    let conv = conversacion(app, conv_id).await?;
    let Some(bot_id) = &conv.bot_id else { return Ok(String::new()) };
    let bot = bot(app, bot_id).await?;
    let empresa = empresa(app, &conv.empresa_id).await?;
    let contacto = contacto(app, &conv.contacto_id).await?;
    let sistema = format!(
        "{}\n\n{}\n\n## Tu tarea ahora\nSos el copiloto de una persona del equipo que está atendiendo este chat. Escribí la próxima respuesta que debería enviar, con el estilo indicado. Devolvé solo el texto del mensaje, sin comillas ni explicaciones.",
        prompt::estable(&bot, &empresa),
        prompt::contexto(&empresa, &contacto, "chat")
    );
    let t = transcripcion(app, conv_id, 30).await?;
    let sugerencia = claude::texto(app, &empresa.id, Some(&bot.id), claude::HAIKU, &sistema, &format!("Conversación:\n{t}\n\nSugerí la próxima respuesta."), 1500).await?;
    app.db.tabla("conversaciones").eq("id", conv_id).actualizar(json!({ "sugerencia": sugerencia })).await?;
    Ok(sugerencia)
}

pub async fn resumir(app: &Estado, conv_id: &str) -> Result<String> {
    let conv = conversacion(app, conv_id).await?;
    let t = transcripcion(app, conv_id, 60).await?;
    let r = claude::texto(
        app,
        &conv.empresa_id,
        conv.bot_id.as_deref(),
        claude::HAIKU,
        "Resumís conversaciones de atención al cliente para el equipo. Respondé en español, en 2 líneas como máximo: qué quiere el cliente y qué quedó pendiente.",
        &t,
        600,
    )
    .await?;
    app.db.tabla("conversaciones").eq("id", conv_id).actualizar(json!({ "resumen": r })).await?;
    Ok(r)
}

// ---------- Envío ----------

/// Abstracción del canal de salida.
pub enum Emisor<'a> {
    WhatsApp(whatsapp::Cliente<'a>),
    Meta(instagram::Cliente<'a>),
    /// Probador del panel: no envía nada, solo se guarda.
    Prueba,
}

impl<'a> Emisor<'a> {
    pub async fn nuevo(app: &'a Estado, canal: Option<&'a Canal>) -> Result<Emisor<'a>> {
        let Some(c) = canal else { return Ok(Emisor::Prueba) };
        let token = token_canal(app, c).await?;
        Ok(match c.tipo.as_str() {
            "whatsapp" => Emisor::WhatsApp(whatsapp::Cliente { app, phone_id: &c.id_externo, token }),
            "instagram" | "messenger" => Emisor::Meta(instagram::Cliente { app, tipo: &c.tipo, cuenta_id: &c.id_externo, token }),
            otro => bail!("canal {otro} sin envío implementado"),
        })
    }

    async fn leido(&self, contacto: &Contacto, meta_id: Option<&str>, escribiendo: bool) {
        let r = match self {
            Emisor::WhatsApp(c) => match meta_id {
                Some(id) => c.leido_escribiendo(id, escribiendo).await,
                None => Ok(()),
            },
            Emisor::Meta(c) => {
                let _ = c.accion(&contacto.id_externo, "mark_seen").await;
                if escribiendo { c.accion(&contacto.id_externo, "typing_on").await } else { Ok(()) }
            }
            Emisor::Prueba => Ok(()),
        };
        if let Err(e) = r {
            eprintln!("[leído] {e:#}");
        }
    }

    async fn bajar_media(&self, id: &str) -> Result<(Vec<u8>, String)> {
        match self {
            Emisor::WhatsApp(c) => c.bajar_media(id).await,
            _ => bail!("media sin URL"),
        }
    }

    async fn audio(&self, contacto: &Contacto, mp3: Vec<u8>, url_publica: &str) -> Result<Option<String>> {
        match self {
            Emisor::WhatsApp(c) => c.audio(&contacto.id_externo, mp3).await,
            Emisor::Meta(c) => c.adjunto(&contacto.id_externo, "audio", url_publica).await,
            Emisor::Prueba => Ok(None),
        }
    }

    pub async fn enviar(&self, contacto: &Contacto, s: &Salida) -> Result<Option<String>> {
        let para = &contacto.id_externo;
        match (self, s) {
            (Emisor::Prueba, _) => Ok(None),
            (Emisor::WhatsApp(c), Salida::Texto(t)) => c.texto(para, t).await,
            (Emisor::WhatsApp(c), Salida::Opciones { texto, opciones }) => c.opciones(para, texto, opciones).await,
            (Emisor::WhatsApp(c), Salida::Imagen { url, texto }) => c.imagen(para, url, texto.as_deref()).await,
            (Emisor::WhatsApp(c), Salida::Ubicacion { nombre, direccion, lat, lng }) => c.ubicacion(para, nombre, direccion, *lat, *lng).await,
            (Emisor::Meta(c), Salida::Texto(t)) => c.texto(para, t).await,
            (Emisor::Meta(c), Salida::Opciones { texto, opciones }) => c.opciones(para, texto, opciones).await,
            (Emisor::Meta(c), Salida::Imagen { url, texto }) => {
                let id = c.adjunto(para, "image", url).await?;
                if let Some(t) = texto {
                    c.texto(para, t).await?;
                }
                Ok(id)
            }
            (Emisor::Meta(c), Salida::Ubicacion { nombre, direccion, lat, lng }) => {
                c.texto(para, &format!("📍 {nombre}\n{direccion}\nhttps://maps.google.com/?q={lat},{lng}")).await
            }
        }
    }
}

/// Envía una salida y la registra en la conversación.
pub async fn enviar_y_guardar(app: &Estado, emisor: &Emisor<'_>, conv: &Conversacion, contacto: &Contacto, s: &Salida, autor: &str, autor_id: Option<&str>) -> Result<()> {
    let (tipo, texto, datos) = match s {
        Salida::Texto(t) => ("texto", t.clone(), None),
        Salida::Opciones { texto, opciones } => ("interactivo", texto.clone(), Some(json!({ "opciones": opciones }))),
        Salida::Imagen { url, texto } => ("imagen", texto.clone().unwrap_or_default(), Some(json!({ "url": url }))),
        Salida::Ubicacion { nombre, direccion, lat, lng } => ("ubicacion", format!("{nombre} — {direccion}"), Some(json!({ "lat": lat, "lng": lng }))),
    };
    let media = if let Salida::Imagen { url, .. } = s { Some(json!({ "url": url, "mime": "image/jpeg" })) } else { None };
    match emisor.enviar(contacto, s).await {
        Ok(meta_id) => {
            guardar_saliente(app, conv, autor, autor_id, tipo, Some(&texto), media, datos, meta_id).await?;
            Ok(())
        }
        Err(e) => {
            let m = guardar_saliente(app, conv, autor, autor_id, tipo, Some(&texto), media, datos, None).await?;
            app.db.tabla("mensajes").eq("id", m).actualizar(json!({ "estado": "fallido", "error": e.to_string() })).await?;
            Err(e)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn guardar_saliente(
    app: &Estado,
    conv: &Conversacion,
    autor: &str,
    autor_id: Option<&str>,
    tipo: &str,
    texto: Option<&str>,
    media: Option<Value>,
    datos: Option<Value>,
    meta_id: Option<String>,
) -> Result<i64> {
    let m: Value = app
        .db
        .tabla("mensajes")
        .insertar(json!({
            "conversacion_id": conv.id, "empresa_id": conv.empresa_id, "direccion": "saliente", "autor": autor,
            "autor_id": autor_id, "tipo": tipo, "texto": texto, "media": media, "datos": datos, "meta_id": meta_id,
            "estado": if conv.es_prueba { "ok" } else { "enviado" }
        }))
        .await?;
    if autor != "sistema" {
        let mut cambios = json!({ "ultimo_mensaje": Utc::now().to_rfc3339() });
        if autor == "humano" {
            cambios["ultimo_humano"] = json!(Utc::now().to_rfc3339());
            cambios["no_leidos"] = json!(0);
            cambios["sugerencia"] = Value::Null;
        }
        app.db.tabla("conversaciones").eq("id", &conv.id).actualizar(cambios).await?;
    }
    Ok(m["id"].as_i64().unwrap_or_default())
}

/// ¿Está abierta la ventana de 24 h para escribir texto libre?
pub fn ventana_abierta(conv: &Conversacion) -> bool {
    conv.es_prueba || conv.ultimo_cliente.is_some_and(|t| Utc::now() - t < chrono::Duration::hours(24))
}

/// Mensaje de una persona del equipo desde el panel.
pub async fn enviar_humano(app: &Estado, conv_id: &str, texto: &str, usuario_id: &str) -> Result<()> {
    let conv = conversacion(app, conv_id).await?;
    if !ventana_abierta(&conv) {
        bail!("Pasaron más de 24 h desde el último mensaje del cliente: Meta solo permite enviar plantillas aprobadas.");
    }
    let contacto = contacto(app, &conv.contacto_id).await?;
    let canal = match &conv.canal_id {
        Some(id) => Some(canal(app, id).await?),
        None => None,
    };
    let emisor = Emisor::nuevo(app, canal.as_ref()).await?;
    enviar_y_guardar(app, &emisor, &conv, &contacto, &Salida::Texto(texto.to_string()), "humano", Some(usuario_id)).await?;
    if conv.estado != "humano" {
        app.db.tabla("conversaciones").eq("id", conv_id).actualizar(json!({ "estado": "humano", "asignado_a": conv.asignado_a.as_deref().unwrap_or(usuario_id) })).await?;
    }
    Ok(())
}

/// Completa o recorta las variables según la cantidad de {{n}} que tiene el cuerpo de la plantilla.
pub fn ajustar_variables(componentes: &Value, mut vars: Vec<String>) -> Vec<String> {
    let cuerpo = componentes
        .as_array()
        .and_then(|c| c.iter().find(|x| x["type"].as_str().map(|t| t.eq_ignore_ascii_case("body")).unwrap_or(false)))
        .and_then(|b| b["text"].as_str())
        .unwrap_or_default();
    let n = (1..=20).take_while(|i| cuerpo.contains(&format!("{{{{{i}}}}}"))).count();
    vars.truncate(n);
    while vars.len() < n {
        vars.push("-".into());
    }
    vars
}

/// Mensaje iniciado por el negocio (recordatorios, seguimientos, encuestas, lista de espera).
/// Dentro de la ventana de 24 h manda `texto`; fuera de ella, la plantilla asignada a `uso` con `variables`.
pub async fn enviar_proactivo(app: &Estado, empresa_id: &str, contacto_id: &str, texto: &str, uso: &str, variables: Vec<String>) -> Result<()> {
    let contacto = contacto(app, contacto_id).await?;
    let conv: Conversacion = app
        .db
        .tabla("conversaciones")
        .eq("contacto_id", contacto_id)
        .eq("empresa_id", empresa_id)
        .no_nulo("canal_id")
        .orden("ultimo_mensaje", true)
        .uno()
        .await?
        .ok_or_else(|| anyhow!("el contacto no tiene conversaciones en un canal"))?;
    let canal = canal(app, conv.canal_id.as_deref().unwrap_or_default()).await?;
    let emisor = Emisor::nuevo(app, Some(&canal)).await?;

    if ventana_abierta(&conv) {
        return enviar_y_guardar(app, &emisor, &conv, &contacto, &Salida::Texto(texto.to_string()), "bot", None).await;
    }
    let Emisor::WhatsApp(cli) = &emisor else {
        bail!("fuera de la ventana de 24 h solo WhatsApp permite plantillas");
    };
    let p: Value = app
        .db
        .tabla("plantillas_meta")
        .eq("canal_id", &canal.id)
        .eq("uso", uso)
        .uno()
        .await?
        .ok_or_else(|| anyhow!("no hay plantilla asignada para \"{uso}\" en este canal"))?;
    let vars = ajustar_variables(&p["componentes"], variables);
    let id = cli.plantilla(&contacto.id_externo, p["nombre"].as_str().unwrap_or_default(), p["idioma"].as_str().unwrap_or("es_AR"), &vars).await?;
    guardar_saliente(app, &conv, "bot", None, "plantilla", Some(texto), None, Some(json!({ "plantilla": p["nombre"], "variables": vars })), id).await?;
    Ok(())
}

// ---------- Comentarios de Instagram ----------

pub async fn comentario(app: &Estado, c: Comentario) -> Result<()> {
    let canal: Option<Canal> = app.db.tabla("canales").eq("tipo", "instagram").eq("id_externo", &c.canal_externo).eq("activo", true).uno().await?;
    let Some(canal) = canal else { return Ok(()) };
    let Some(bot_id) = &canal.bot_id else { return Ok(()) };
    let bot = bot(app, bot_id).await?;
    let empresa = empresa(app, &canal.empresa_id).await?;
    let cfg = &bot.herramientas["comentarios"];
    if !cfg["activo"].as_bool().unwrap_or(false) || !bot.activo {
        return Ok(());
    }
    let token = token_canal(app, &canal).await?;
    let cli = instagram::Cliente { app, tipo: "instagram", cuenta_id: &canal.id_externo, token };
    let texto_min = c.texto.to_lowercase();
    let palabras = Bot::lista(&cfg["palabras"]);
    let base = prompt::estable(&bot, &empresa);

    if palabras.iter().any(|p| texto_min.contains(&p.to_lowercase())) {
        // Comentario con palabra clave → mensaje privado.
        let dm = match cfg["mensaje_dm"].as_str().filter(|m| !m.trim().is_empty()) {
            Some(m) => m.to_string(),
            None => claude::texto(
                app, &empresa.id, Some(&bot.id), &bot.modelo, &base,
                &format!("Un usuario comentó en una publicación de Instagram: \"{}\". Escribile el primer mensaje privado respondiendo a su interés e invitándolo a seguir la conversación. Solo el texto del mensaje.", c.texto),
                1500,
            ).await?,
        };
        cli.respuesta_privada(&c.comentario_id, &dm).await?;
        let e = Entrante { canal_tipo: "instagram".into(), canal_externo: canal.id_externo.clone(), contacto_externo: c.autor_id.clone(), nombre: c.autor_usuario.clone(), ..Default::default() };
        let contacto = asegurar_contacto(app, &canal, &e).await?;
        let conv = asegurar_conversacion(app, &canal, &contacto).await?;
        guardar_saliente(app, &conv, "sistema", None, "texto", Some(&format!("Comentó en una publicación: \"{}\"", c.texto)), None, None, None).await?;
        guardar_saliente(app, &conv, "bot", None, "texto", Some(&dm), None, None, None).await?;
        if cfg["responder_publico"].as_bool().unwrap_or(false) {
            let _ = cli.responder_comentario(&c.comentario_id, "¡Te escribimos por privado! 📩").await;
        }
    } else if cfg["responder_publico"].as_bool().unwrap_or(false) {
        let r = claude::texto(
            app, &empresa.id, Some(&bot.id), &bot.modelo, &base,
            &format!("Comentario público en Instagram: \"{}\". Si es una consulta sobre el negocio, respondé en público en una o dos oraciones. Si es un elogio, agradecé brevemente. Si es spam, agresivo o no requiere respuesta, respondé exactamente NO_RESPONDER.", c.texto),
            800,
        ).await?;
        if !r.contains("NO_RESPONDER") && !r.trim().is_empty() {
            cli.responder_comentario(&c.comentario_id, r.trim()).await?;
        }
    }
    Ok(())
}

// ---------- Probador del panel ----------

/// Conversación de prueba de un usuario con un bot (sin canal real).
pub async fn conversacion_prueba(app: &Estado, bot: &Bot, usuario_id: &str, nueva: bool) -> Result<Conversacion> {
    let externo = format!("{usuario_id}:{}", bot.id);
    let contactos: Vec<Contacto> = app
        .db
        .tabla("contactos")
        .upsert(json!({ "empresa_id": bot.empresa_id, "canal_tipo": "prueba", "id_externo": externo, "nombre": "Prueba (panel)" }), "empresa_id,canal_tipo,id_externo")
        .await?;
    let contacto = contactos.into_iter().next().ok_or_else(|| anyhow!("sin contacto de prueba"))?;
    if nueva {
        app.db.tabla("conversaciones").eq("contacto_id", &contacto.id).borrar().await?;
        app.db.tabla("contactos").eq("id", &contacto.id).actualizar(json!({ "ficha": {}, "resumen": "", "nombre": "Prueba (panel)" })).await?;
    }
    let existente: Option<Conversacion> = app.db.tabla("conversaciones").eq("contacto_id", &contacto.id).orden("creada", true).uno().await?;
    if let Some(c) = existente {
        return Ok(c);
    }
    app.db
        .tabla("conversaciones")
        .insertar(json!({ "empresa_id": bot.empresa_id, "bot_id": bot.id, "contacto_id": contacto.id, "es_prueba": true }))
        .await
}

/// Envía un mensaje de prueba al bot y procesa la respuesta (sin agrupar ni canal).
pub async fn probar(app: &Estado, conv: &Conversacion, texto: &str) -> Result<()> {
    let m: Value = app
        .db
        .tabla("mensajes")
        .insertar(json!({ "conversacion_id": conv.id, "empresa_id": conv.empresa_id, "direccion": "entrante", "autor": "cliente", "tipo": "texto", "texto": texto }))
        .await?;
    app.db.tabla("conversaciones").eq("id", &conv.id).actualizar(json!({ "ultimo_cliente": Utc::now().to_rfc3339(), "ultimo_mensaje": Utc::now().to_rfc3339() })).await?;
    procesar(app, &conv.id, m["id"].as_i64().unwrap_or_default(), false).await
}
