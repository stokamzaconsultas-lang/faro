//! Tareas programadas. Supabase (pg_cron + pg_net) llama a /api/cron cada minuto.

use std::collections::HashMap;

use anyhow::Result;
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use chrono::{Duration, Timelike, Utc};
use serde_json::{Value, json};

use crate::ia::claude;
use crate::modelos::{Bot, Conversacion, Empresa};
use crate::{Estado, motor};

pub fn rutas() -> Router<Estado> {
    Router::new().route("/api/cron", post(ejecutar).get(ejecutar))
}

async fn ejecutar(State(app): State<Estado>, headers: HeaderMap) -> (StatusCode, String) {
    let esperado: Option<Value> = app.db.tabla("ajustes").select("valor").eq("clave", "cron_secreto").uno().await.ok().flatten();
    let esperado = esperado.and_then(|v| v["valor"].as_str().map(str::to_string));
    let recibido = headers.get("x-cron-secreto").and_then(|v| v.to_str().ok());
    if esperado.is_none() || recibido != esperado.as_deref() {
        return (StatusCode::UNAUTHORIZED, "no".into());
    }
    let mut informe = Vec::new();
    macro_rules! tarea {
        ($nombre:literal, $f:expr) => {
            match $f.await {
                Ok(n) => informe.push(format!("{}: {}", $nombre, n)),
                Err(e) => {
                    eprintln!("[cron {}] {e:#}", $nombre);
                    informe.push(format!("{}: error", $nombre));
                }
            }
        };
    }
    tarea!("pagos_vencidos", vencer_pagos(&app));
    tarea!("recordatorios", recordatorios(&app));
    tarea!("encuestas", encuestas(&app));
    tarea!("seguimientos", seguimientos(&app));
    tarea!("retorno_bot", retorno_bot(&app));
    tarea!("campanas", campanas(&app));
    tarea!("temas", temas(&app));
    tarea!("cerrar_inactivas", cerrar_inactivas(&app));
    if Utc::now().minute() == 7 {
        tarea!("retencion", retencion(&app));
    }
    (StatusCode::OK, informe.join("\n"))
}

async fn empresas(app: &Estado) -> Result<HashMap<String, Empresa>> {
    let v: Vec<Empresa> = app.db.tabla("empresas").eq("activa", true).lista().await?;
    Ok(v.into_iter().map(|e| (e.id.clone(), e)).collect())
}

/// Bot principal de una empresa (el primero activo), para configuraciones de encuestas y seguimientos.
async fn bot_de(app: &Estado, empresa: &str, conv_bot: Option<&str>) -> Option<Bot> {
    if let Some(id) = conv_bot {
        if let Ok(b) = motor::bot(app, id).await {
            return Some(b);
        }
    }
    app.db.tabla("bots").eq("empresa_id", empresa).eq("activo", true).orden("creado", false).uno().await.ok().flatten()
}

async fn vencer_pagos(app: &Estado) -> Result<usize> {
    let limite = (Utc::now() - Duration::hours(2)).to_rfc3339();
    let vencidos = app.db.tabla("turnos").eq("estado", "pendiente_pago").lt("creado", &limite).actualizar(json!({ "estado": "cancelado", "notas": "Seña no pagada a tiempo" })).await?;
    app.db.tabla("pagos").eq("estado", "pendiente").lt("creado", &limite).actualizar(json!({ "estado": "vencido" })).await?;
    Ok(vencidos.len())
}

fn local(empresa: &Empresa, t: &str, fmt: &str) -> String {
    t.parse::<chrono::DateTime<Utc>>().map(|d| d.with_timezone(&empresa.tz()).format(fmt).to_string()).unwrap_or_default()
}

async fn recordatorios(app: &Estado) -> Result<usize> {
    let emps = empresas(app).await?;
    let turnos: Vec<Value> = app
        .db
        .tabla("turnos")
        .select("id,empresa_id,contacto_id,inicio,servicios(nombre),contactos(nombre)")
        .eq("estado", "confirmado")
        .eq("recordatorio_enviado", false)
        .gte("inicio", (Utc::now() + Duration::hours(20)).to_rfc3339())
        .lte("inicio", (Utc::now() + Duration::hours(26)).to_rfc3339())
        .limite(50)
        .lista()
        .await?;
    let mut n = 0;
    for t in turnos {
        let (Some(e), Some(contacto)) = (emps.get(t["empresa_id"].as_str().unwrap_or_default()), t["contacto_id"].as_str()) else { continue };
        let nombre = t["contactos"]["nombre"].as_str().unwrap_or("").to_string();
        let servicio = t["servicios"]["nombre"].as_str().unwrap_or("tu turno").to_string();
        let inicio = t["inicio"].as_str().unwrap_or_default();
        let (fecha, hora) = (local(e, inicio, "%d/%m"), local(e, inicio, "%H:%M"));
        let texto = format!(
            "¡Hola{}! Te recordamos tu turno de *{servicio}* mañana {fecha} a las {hora}. ¿Nos confirmás que venís? Si no podés, avisanos y lo reprogramamos 🙌",
            if nombre.is_empty() { String::new() } else { format!(" {nombre}") }
        );
        // Se marca primero para no repetir si el envío falla de forma persistente.
        app.db.tabla("turnos").eq("id", t["id"].as_str().unwrap_or_default()).actualizar(json!({ "recordatorio_enviado": true })).await?;
        match motor::enviar_proactivo(app, &e.id, contacto, &texto, "recordatorio", vec![nombre, servicio, fecha, hora]).await {
            Ok(()) => n += 1,
            Err(err) => eprintln!("[recordatorio] {err:#}"),
        }
    }
    Ok(n)
}

async fn encuestas(app: &Estado) -> Result<usize> {
    let emps = empresas(app).await?;
    let mut n = 0;
    // Turnos terminados → completados.
    let terminados = app
        .db
        .tabla("turnos")
        .eq("estado", "confirmado")
        .lt("fin", Utc::now().to_rfc3339())
        .actualizar(json!({ "estado": "completado" }))
        .await?;
    let mut candidatos: Vec<(String, String, String, Option<String>, String)> = Vec::new(); // (tabla, id, empresa, conv, contacto)
    for t in terminados.iter().filter(|t| t["encuesta_enviada"] == false) {
        candidatos.push(("turnos".into(), s(t, "id"), s(t, "empresa_id"), t["conversacion_id"].as_str().map(str::to_string), s(t, "contacto_id")));
    }
    let entregados: Vec<Value> = app.db.tabla("pedidos").eq("estado", "entregado").eq("encuesta_enviada", false).limite(30).lista().await?;
    for p in &entregados {
        candidatos.push(("pedidos".into(), s(p, "id"), s(p, "empresa_id"), p["conversacion_id"].as_str().map(str::to_string), s(p, "contacto_id")));
    }
    for (tabla, id, emp, conv, contacto) in candidatos {
        app.db.tabla(&tabla).eq("id", &id).actualizar(json!({ "encuesta_enviada": true })).await?;
        let Some(e) = emps.get(&emp) else { continue };
        if contacto.is_empty() {
            continue;
        }
        let conv_bot = match &conv {
            Some(c) => motor::conversacion(app, c).await.ok().and_then(|c| c.bot_id),
            None => None,
        };
        let Some(bot) = bot_de(app, &emp, conv_bot.as_deref()).await else { continue };
        if !bot.encuesta["activo"].as_bool().unwrap_or(false) {
            continue;
        }
        let texto = format!("¡Gracias por elegir {}! ¿Cómo calificarías tu experiencia del 1 al 5? (respondé solo con el número)", e.nombre);
        if motor::enviar_proactivo(app, &emp, &contacto, &texto, "encuesta", vec![e.nombre.clone()]).await.is_ok() {
            app.db
                .tabla("encuestas")
                .insertar_varios(json!({ "empresa_id": emp, "contacto_id": contacto, "conversacion_id": conv, "referencia_tipo": tabla.trim_end_matches('s'), "referencia_id": id }))
                .await?;
            n += 1;
        }
    }
    Ok(n)
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_string()
}

async fn seguimientos(app: &Estado) -> Result<usize> {
    let leads: Vec<Value> = app
        .db
        .tabla("leads")
        .select("id,empresa_id,bot_id,contacto_id,conversacion_id,seguimientos,actualizado,contactos(nombre,ultimo_mensaje)")
        .eq("estado", "nuevo")
        .lte("proximo_seguimiento", Utc::now().to_rfc3339())
        .limite(20)
        .lista()
        .await?;
    let mut n = 0;
    for l in leads {
        let id = s(&l, "id");
        let Some(bot) = bot_de(app, &s(&l, "empresa_id"), l["bot_id"].as_str()).await else { continue };
        let horas: Vec<i64> = bot.seguimiento["horas"].as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
        let hechos = l["seguimientos"].as_i64().unwrap_or(0) as usize;
        // Si el cliente volvió a escribir después del último contacto, no hace falta seguimiento.
        let respondio = l["contactos"]["ultimo_mensaje"].as_str() > l["actualizado"].as_str();
        if !bot.seguimiento["activo"].as_bool().unwrap_or(false) || respondio || hechos >= horas.len() {
            app.db.tabla("leads").eq("id", &id).actualizar(json!({ "proximo_seguimiento": null })).await?;
            continue;
        }
        let nombre = l["contactos"]["nombre"].as_str().unwrap_or("").to_string();
        let texto = match bot.seguimiento["mensaje"].as_str().filter(|m| !m.trim().is_empty()) {
            Some(m) => m.replace("{nombre}", &nombre),
            None => match l["conversacion_id"].as_str() {
                Some(c) => generar_seguimiento(app, &bot, c).await.unwrap_or_else(|_| "¡Hola! ¿Pudiste ver lo que charlamos? Si tenés alguna duda, escribime 🙂".into()),
                None => continue,
            },
        };
        let proximo = horas.get(hechos + 1).map(|h| (Utc::now() + Duration::hours(h - horas[hechos])).to_rfc3339());
        app.db.tabla("leads").eq("id", &id).actualizar(json!({ "seguimientos": hechos + 1, "proximo_seguimiento": proximo })).await?;
        match motor::enviar_proactivo(app, &s(&l, "empresa_id"), &s(&l, "contacto_id"), &texto, "seguimiento", vec![nombre]).await {
            Ok(()) => n += 1,
            Err(e) => eprintln!("[seguimiento] {e:#}"),
        }
    }
    Ok(n)
}

async fn generar_seguimiento(app: &Estado, bot: &Bot, conv: &str) -> Result<String> {
    let empresa = motor::empresa(app, &bot.empresa_id).await?;
    let t = motor::transcripcion(app, conv, 20).await?;
    claude::texto(
        app,
        &empresa.id,
        Some(&bot.id),
        &bot.modelo,
        &crate::ia::prompt::estable(bot, &empresa),
        &format!("Conversación previa:\n{t}\n\nEl cliente dejó de responder. Escribí un mensaje breve y amable de seguimiento (1-2 oraciones), sin presionar, retomando lo que le interesaba. Solo el texto."),
        800,
    )
    .await
}

async fn retorno_bot(app: &Estado) -> Result<usize> {
    let convs: Vec<Conversacion> = app.db.tabla("conversaciones").eq("estado", "humano").lt("ultimo_mensaje", (Utc::now() - Duration::hours(1)).to_rfc3339()).limite(100).lista().await?;
    let mut n = 0;
    let mut cache: HashMap<String, i64> = HashMap::new();
    for c in convs {
        let Some(bot_id) = &c.bot_id else { continue };
        let horas = match cache.get(bot_id) {
            Some(h) => *h,
            None => {
                let h = motor::bot(app, bot_id).await.map(|b| b.derivacion["horas_retorno_bot"].as_i64().unwrap_or(12)).unwrap_or(12);
                cache.insert(bot_id.clone(), h);
                h
            }
        };
        let referencia = c.ultimo_humano.or(c.derivada_en).unwrap_or(c.creada);
        if horas > 0 && Utc::now() - referencia > Duration::hours(horas) {
            app.db.tabla("conversaciones").eq("id", &c.id).actualizar(json!({ "estado": "bot", "sugerencia": null })).await?;
            n += 1;
        }
    }
    Ok(n)
}

async fn campanas(app: &Estado) -> Result<usize> {
    // Arrancar las programadas.
    let listas: Vec<Value> = app.db.tabla("campanas").eq("estado", "programada").lte("programada_para", Utc::now().to_rfc3339()).lista().await?;
    for c in listas {
        let id = s(&c, "id");
        let canal = motor::canal(app, &s(&c, "canal_id")).await?;
        let etiquetas: Vec<String> = Bot::lista(&c["segmento"]["etiquetas"]);
        let mut q = app.db.tabla("contactos").select("id").eq("empresa_id", &s(&c, "empresa_id")).eq("canal_tipo", &canal.tipo).eq("baja_marketing", false).eq("bloqueado", false);
        if !etiquetas.is_empty() {
            q = q.contiene("etiquetas", &etiquetas);
        }
        let contactos: Vec<Value> = q.limite(10000).lista().await?;
        let filas: Vec<Value> = contactos.iter().map(|x| json!({ "campana_id": id, "contacto_id": x["id"] })).collect();
        for lote in filas.chunks(500) {
            app.db.tabla("campana_envios").insertar_si_no_existe::<Value>(Value::Array(lote.to_vec()), "campana_id,contacto_id").await?;
        }
        app.db.tabla("campanas").eq("id", &id).actualizar(json!({ "estado": "enviando", "total": filas.len() })).await?;
    }

    // Enviar un lote por minuto de cada campaña en curso.
    let enviando: Vec<Value> = app.db.tabla("campanas").eq("estado", "enviando").lista().await?;
    let mut n = 0;
    for c in enviando {
        let id = s(&c, "id");
        let canal = motor::canal(app, &s(&c, "canal_id")).await?;
        let token = motor::token_canal(app, &canal).await?;
        let cli = crate::meta::whatsapp::Cliente { app, phone_id: &canal.id_externo, token };
        let pendientes: Vec<Value> = app.db.tabla("campana_envios").select("id,contacto_id,contactos(id_externo,nombre)").eq("campana_id", &id).eq("estado", "pendiente").limite(40).lista().await?;
        if pendientes.is_empty() {
            app.db.tabla("campanas").eq("id", &id).actualizar(json!({ "estado": "terminada" })).await?;
            continue;
        }
        let (mut ok, mut mal) = (c["enviados"].as_i64().unwrap_or(0), c["fallidos"].as_i64().unwrap_or(0));
        for p in pendientes {
            let nombre = p["contactos"]["nombre"].as_str().unwrap_or("").to_string();
            let vars: Vec<String> = Bot::lista(&c["variables"]).iter().map(|v| v.replace("{nombre}", &nombre)).collect();
            let r = cli.plantilla(p["contactos"]["id_externo"].as_str().unwrap_or_default(), &s(&c, "plantilla"), &s(&c, "idioma"), &vars).await;
            let cambios = match &r {
                Ok(mid) => {
                    ok += 1;
                    json!({ "estado": "enviado", "meta_id": mid, "enviado": Utc::now().to_rfc3339() })
                }
                Err(e) => {
                    mal += 1;
                    json!({ "estado": "fallido", "error": e.to_string() })
                }
            };
            app.db.tabla("campana_envios").eq("id", p["id"].as_i64().unwrap_or_default()).actualizar(cambios).await?;
            n += 1;
        }
        app.db.tabla("campanas").eq("id", &id).actualizar(json!({ "enviados": ok, "fallidos": mal })).await?;
    }
    Ok(n)
}

/// Clasifica el tema de conversaciones terminadas y actualiza la memoria larga del contacto.
async fn temas(app: &Estado) -> Result<usize> {
    let convs: Vec<Conversacion> = app
        .db
        .tabla("conversaciones")
        .es_nulo("tema")
        .eq("es_prueba", false)
        .lt("ultimo_mensaje", (Utc::now() - Duration::minutes(30)).to_rfc3339())
        .gt("ultimo_mensaje", (Utc::now() - Duration::days(7)).to_rfc3339())
        .limite(8)
        .lista()
        .await?;
    let mut n = 0;
    for c in convs {
        let t = motor::transcripcion(app, &c.id, 40).await?;
        if t.lines().filter(|l| l.starts_with("Cliente:")).count() == 0 {
            app.db.tabla("conversaciones").eq("id", &c.id).actualizar(json!({ "tema": "sin consulta" })).await?;
            continue;
        }
        let previos: Vec<Value> = app.db.tabla("conversaciones").select("tema").eq("empresa_id", &c.empresa_id).no_nulo("tema").orden("ultimo_mensaje", true).limite(200).lista().await?;
        let mut existentes: Vec<String> = previos.iter().filter_map(|p| p["tema"].as_str().map(str::to_string)).collect();
        existentes.sort();
        existentes.dedup();
        let r = claude::texto(
            app,
            &c.empresa_id,
            c.bot_id.as_deref(),
            claude::HAIKU,
            "Clasificás conversaciones de atención al cliente. Respondé SOLO un JSON: {\"tema\": \"...\", \"resumen\": \"...\"}. tema: 1 a 3 palabras en minúscula (reusá uno de los temas existentes si corresponde). resumen: una oración con lo importante del cliente para recordarlo en el futuro.",
            &format!("Temas existentes: {}\n\nConversación:\n{t}", if existentes.is_empty() { "(ninguno)".into() } else { existentes.join(", ") }),
            400,
        )
        .await?;
        let v: Value = serde_json::from_str(r.trim().trim_start_matches("```json").trim_end_matches("```").trim()).unwrap_or(json!({ "tema": "otros" }));
        let tema: String = v["tema"].as_str().unwrap_or("otros").to_lowercase().chars().take(40).collect();
        app.db.tabla("conversaciones").eq("id", &c.id).actualizar(json!({ "tema": tema })).await?;
        if let Some(res) = v["resumen"].as_str().filter(|r| !r.is_empty()) {
            let contacto = motor::contacto(app, &c.contacto_id).await?;
            let mut memoria = format!("{} {res}", contacto.resumen).trim().to_string();
            if memoria.chars().count() > 800 {
                memoria = memoria.chars().skip(memoria.chars().count() - 800).collect();
            }
            app.db.tabla("contactos").eq("id", &c.contacto_id).actualizar(json!({ "resumen": memoria })).await?;
        }
        n += 1;
    }
    Ok(n)
}

async fn cerrar_inactivas(app: &Estado) -> Result<usize> {
    let r = app
        .db
        .tabla("conversaciones")
        .eq("estado", "bot")
        .eq("es_prueba", false)
        .lt("ultimo_mensaje", (Utc::now() - Duration::hours(72)).to_rfc3339())
        .actualizar(json!({ "estado": "cerrada" }))
        .await?;
    Ok(r.len())
}

async fn retencion(app: &Estado) -> Result<usize> {
    let emps = empresas(app).await?;
    let mut n = 0;
    for e in emps.values() {
        let Some(meses) = e.retencion_meses else { continue };
        let limite = (Utc::now() - Duration::days(30 * meses as i64)).to_rfc3339();
        app.db.tabla("conversaciones").eq("empresa_id", &e.id).lt("ultimo_mensaje", &limite).borrar().await?;
        n += 1;
    }
    Ok(n)
}
