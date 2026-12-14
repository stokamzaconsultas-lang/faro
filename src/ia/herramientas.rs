//! Herramientas que el bot puede usar: definiciones (JSON Schema) y ejecución.

use anyhow::{Result, anyhow};
use chrono::{NaiveDate, Utc};
use serde_json::{Map, Value, json};

use super::turno::{Contexto, Salida};
use crate::agenda;

/// Herramienta externa: API HTTP definida en el panel o herramienta de un conector MCP.
#[derive(Clone, Debug)]
pub enum Externa {
    Api { nombre: String, descripcion: String, esquema: Value, metodo: String, url: String, headers: Value, secreto_id: Option<String> },
    Mcp { nombre: String, descripcion: String, esquema: Value, url: String, secreto_id: Option<String>, herramienta: String },
}

impl Externa {
    fn nombre(&self) -> &str {
        match self {
            Externa::Api { nombre, .. } | Externa::Mcp { nombre, .. } => nombre,
        }
    }
}

fn herramienta(nombre: &str, descripcion: &str, propiedades: Value, requeridas: &[&str]) -> Value {
    json!({
        "name": nombre,
        "description": descripcion,
        "input_schema": { "type": "object", "properties": propiedades, "required": requeridas }
    })
}

/// Carga las herramientas API y MCP de la empresa que aplican a este bot.
pub async fn cargar_externas(ctx: &Contexto) -> Vec<Externa> {
    let app = &ctx.app;
    let mut out = Vec::new();
    let apis: Vec<Value> = app
        .db
        .tabla("herramientas")
        .eq("empresa_id", &ctx.empresa.id)
        .eq("activa", true)
        .or(&format!("bot_id.is.null,bot_id.eq.{}", ctx.bot.id))
        .lista()
        .await
        .unwrap_or_default();
    for h in apis {
        let mut props = Map::new();
        let mut req = Vec::new();
        for p in h["parametros"].as_array().into_iter().flatten() {
            let Some(n) = p["nombre"].as_str() else { continue };
            let tipo = match p["tipo"].as_str().unwrap_or("string") {
                "number" | "numero" => "number",
                "boolean" | "si_no" => "boolean",
                _ => "string",
            };
            props.insert(n.into(), json!({ "type": tipo, "description": p["descripcion"].as_str().unwrap_or_default() }));
            if p["requerido"].as_bool().unwrap_or(false) {
                req.push(Value::String(n.into()));
            }
        }
        out.push(Externa::Api {
            nombre: h["nombre"].as_str().unwrap_or_default().to_string(),
            descripcion: h["descripcion"].as_str().unwrap_or_default().to_string(),
            esquema: json!({ "type": "object", "properties": props, "required": req }),
            metodo: h["metodo"].as_str().unwrap_or("POST").to_string(),
            url: h["url"].as_str().unwrap_or_default().to_string(),
            headers: h["headers"].clone(),
            secreto_id: h["secreto_id"].as_str().map(str::to_string),
        });
    }

    let mcps: Vec<Value> = app
        .db
        .tabla("conectores_mcp")
        .eq("empresa_id", &ctx.empresa.id)
        .eq("activo", true)
        .or(&format!("bot_id.is.null,bot_id.eq.{}", ctx.bot.id))
        .lista()
        .await
        .unwrap_or_default();
    for c in mcps {
        let conector = c["nombre"].as_str().unwrap_or("mcp");
        let permitidas: Option<Vec<String>> = c["permitidas"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect());
        for t in c["herramientas_cache"].as_array().into_iter().flatten() {
            let Some(n) = t["name"].as_str() else { continue };
            if permitidas.as_ref().is_some_and(|p| !p.iter().any(|x| x == n)) {
                continue;
            }
            let nombre: String = format!("{conector}__{n}").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(64).collect();
            out.push(Externa::Mcp {
                nombre,
                descripcion: t["description"].as_str().unwrap_or_default().chars().take(1000).collect(),
                esquema: t.get("inputSchema").cloned().unwrap_or(json!({ "type": "object", "properties": {} })),
                url: c["url"].as_str().unwrap_or_default().to_string(),
                secreto_id: c["secreto_id"].as_str().map(str::to_string),
                herramienta: n.to_string(),
            });
        }
    }
    out
}

/// Definiciones de herramientas para la API, según lo habilitado en el bot.
pub async fn definiciones(ctx: &Contexto) -> Vec<Value> {
    let b = &ctx.bot;
    let mut t = vec![
        herramienta(
            "actualizar_ficha",
            "Guarda datos que el cliente contó sobre sí mismo, para recordarlos en futuras conversaciones. Usalo apenas te diga algo útil (nombre, email, preferencias, situación).",
            json!({
                "nombre": { "type": "string", "description": "Nombre del cliente" },
                "email": { "type": "string" },
                "telefono": { "type": "string" },
                "datos": { "type": "object", "description": "Otros datos como pares clave/valor de texto, p. ej. {\"barrio\":\"Palermo\",\"preferencia\":\"sin TACC\"}", "additionalProperties": { "type": "string" } }
            }),
            &[],
        ),
        herramienta(
            "registrar_pregunta_sin_respuesta",
            "Registra una pregunta del cliente que no pudiste responder con tu información, para que el equipo la complete.",
            json!({ "pregunta": { "type": "string", "description": "La pregunta, redactada de forma general" } }),
            &["pregunta"],
        ),
        herramienta(
            "enviar_opciones",
            "Envía un mensaje con opciones para tocar (botones o lista). Usalo cuando el cliente tenga que elegir entre alternativas concretas (horarios, sucursales, sí/no). El texto del mensaje va acá: no lo repitas en tu respuesta.",
            json!({
                "texto": { "type": "string", "description": "Mensaje que acompaña las opciones" },
                "opciones": { "type": "array", "items": { "type": "string", "maxLength": 24 }, "minItems": 1, "maxItems": 10, "description": "Opciones cortas (máx. 24 caracteres)" }
            }),
            &["texto", "opciones"],
        ),
    ];

    if b.herramienta("derivar") {
        t.push(herramienta(
            "derivar_a_humano",
            "Pasa la conversación a una persona del equipo. La IA deja de responder en este chat hasta que el equipo lo devuelva.",
            json!({
                "motivo": { "type": "string", "enum": ["pedido_cliente", "no_sabe", "enojo_reclamo", "tema_sensible", "lead_caliente", "otro"] },
                "resumen": { "type": "string", "description": "En 1-2 líneas: qué quiere el cliente y qué falta resolver" }
            }),
            &["motivo", "resumen"],
        ));
    }

    if b.herramienta("leads") {
        let campos = campos_lead(&b.herramientas["leads"]["campos"]);
        t.push(herramienta(
            "guardar_lead",
            &format!(
                "Guarda o actualiza un lead (posible cliente) cuando muestre interés concreto. Datos a intentar obtener de forma natural (sin interrogar): {}. Puntaje: caliente = quiere comprar/contratar pronto; tibio = interesado; frío = solo consulta.",
                campos.join(", ")
            ),
            json!({
                "datos": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Datos obtenidos (clave: valor)" },
                "puntaje": { "type": "string", "enum": ["caliente", "tibio", "frio"] },
                "resumen": { "type": "string", "description": "Qué busca el lead" }
            }),
            &["datos", "puntaje", "resumen"],
        ));
    }

    if b.herramienta("ubicacion") {
        t.push(herramienta(
            "enviar_ubicacion",
            "Envía la ubicación de una sucursal como pin de mapa.",
            json!({ "sucursal": { "type": "string", "description": "Nombre de la sucursal (vacío = la principal)" } }),
            &[],
        ));
    }

    if b.herramienta("catalogo") || b.herramienta("pedidos") {
        t.push(herramienta(
            "buscar_productos",
            "Busca productos del catálogo con precio y disponibilidad actualizados. Usalo siempre antes de informar precios.",
            json!({ "consulta": { "type": "string", "description": "Texto a buscar; vacío lista los primeros" } }),
            &[],
        ));
        t.push(herramienta(
            "enviar_foto_producto",
            "Envía la foto de un producto con su nombre y precio.",
            json!({ "producto_id": { "type": "string" } }),
            &["producto_id"],
        ));
    }

    if b.herramienta("pedidos") {
        t.push(herramienta(
            "crear_pedido",
            "Registra un pedido confirmado por el cliente. Antes de llamarlo, repasá con el cliente los productos, cantidades, total y forma de entrega, y esperá su confirmación.",
            json!({
                "items": { "type": "array", "items": { "type": "object", "properties": { "producto_id": { "type": "string" }, "cantidad": { "type": "integer", "minimum": 1 } }, "required": ["producto_id", "cantidad"] } },
                "entrega": { "type": "string", "enum": ["retiro", "envio"] },
                "direccion": { "type": "string" },
                "notas": { "type": "string" },
                "pagar_online": { "type": "boolean", "description": "true si el cliente quiere pagar ahora con link de pago" }
            }),
            &["items", "entrega"],
        ));
        t.push(herramienta("mis_pedidos", "Consulta los pedidos recientes de este cliente y su estado.", json!({}), &[]));
        if tiene_tienda(ctx).await {
            t.push(herramienta(
                "consultar_pedido_tienda",
                "Consulta el estado de un pedido hecho en la tienda online, por número de pedido.",
                json!({ "numero": { "type": "string" } }),
                &["numero"],
            ));
        }
    }

    if b.herramienta("agenda") {
        t.push(herramienta("listar_servicios", "Lista los servicios con duración, precio y si piden seña.", json!({}), &[]));
        t.push(herramienta(
            "ver_disponibilidad",
            "Devuelve horarios libres para un servicio. Ofrecé al cliente pocas opciones (3-5) con enviar_opciones.",
            json!({
                "servicio_id": { "type": "string" },
                "fecha_desde": { "type": "string", "description": "AAAA-MM-DD (por defecto hoy)" },
                "profesional_id": { "type": "string", "description": "Opcional: un profesional específico" }
            }),
            &["servicio_id"],
        ));
        t.push(herramienta(
            "reservar_turno",
            "Reserva un turno en un horario devuelto por ver_disponibilidad, después de que el cliente lo confirme.",
            json!({
                "servicio_id": { "type": "string" },
                "profesional_id": { "type": "string" },
                "inicio": { "type": "string", "description": "AAAA-MM-DD HH:MM, hora local" },
                "nombre": { "type": "string", "description": "Nombre del cliente para el turno" },
                "notas": { "type": "string" }
            }),
            &["servicio_id", "profesional_id", "inicio", "nombre"],
        ));
        t.push(herramienta("mis_turnos", "Lista los próximos turnos de este cliente.", json!({}), &[]));
        t.push(herramienta(
            "cancelar_turno",
            "Cancela un turno del cliente (confirmá antes con él).",
            json!({ "turno_id": { "type": "string" } }),
            &["turno_id"],
        ));
        t.push(herramienta(
            "reprogramar_turno",
            "Mueve un turno del cliente a otro horario libre (primero consultá disponibilidad).",
            json!({ "turno_id": { "type": "string" }, "nuevo_inicio": { "type": "string", "description": "AAAA-MM-DD HH:MM" }, "profesional_id": { "type": "string" } }),
            &["turno_id", "nuevo_inicio"],
        ));
        t.push(herramienta(
            "anotar_lista_espera",
            "Anota al cliente en lista de espera si no hay horarios que le sirvan; se le avisa si se libera uno.",
            json!({ "servicio_id": { "type": "string" }, "desde": { "type": "string", "description": "AAAA-MM-DD" }, "hasta": { "type": "string", "description": "AAAA-MM-DD" } }),
            &["servicio_id", "desde", "hasta"],
        ));
    }

    for e in &ctx.externas {
        let (n, d, s) = match e {
            Externa::Api { nombre, descripcion, esquema, .. } | Externa::Mcp { nombre, descripcion, esquema, .. } => (nombre, descripcion, esquema),
        };
        t.push(json!({ "name": n, "description": d, "input_schema": s }));
    }
    t
}

fn campos_lead(v: &Value) -> Vec<String> {
    let c = crate::modelos::Bot::lista(v);
    if c.is_empty() { vec!["nombre".into(), "teléfono o email".into(), "interés".into()] } else { c }
}

async fn tiene_tienda(ctx: &Contexto) -> bool {
    ctx.app
        .db
        .tabla("integraciones")
        .eq("empresa_id", &ctx.empresa.id)
        .en("tipo", &["tiendanube".into(), "shopify".into(), "woocommerce".into()])
        .eq("activa", true)
        .contar()
        .await
        .unwrap_or(0)
        > 0
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

/// Ejecuta una herramienta y devuelve el texto para el `tool_result`.
pub async fn ejecutar(ctx: &mut Contexto, nombre: &str, input: &Value) -> Result<String> {
    let app = ctx.app.clone();
    let emp = ctx.empresa.id.clone();
    match nombre {
        "actualizar_ficha" => {
            let mut ficha = ctx.contacto.ficha.as_object().cloned().unwrap_or_default();
            if let Some(d) = input["datos"].as_object() {
                for (k, v) in d {
                    ficha.insert(k.clone(), v.clone());
                }
            }
            let mut cambios = json!({ "ficha": ficha });
            for campo in ["nombre", "email", "telefono"] {
                if let Some(v) = input[campo].as_str().filter(|v| !v.trim().is_empty()) {
                    cambios[campo] = json!(v.trim());
                }
            }
            app.db.tabla("contactos").eq("id", &ctx.contacto.id).actualizar(cambios.clone()).await?;
            ctx.contacto.ficha = Value::Object(ficha);
            if let Some(n) = cambios["nombre"].as_str() {
                ctx.contacto.nombre = Some(n.into());
            }
            Ok("Guardado.".into())
        }

        "registrar_pregunta_sin_respuesta" => {
            app.db
                .tabla("aprendizaje")
                .insertar_varios(json!({ "empresa_id": emp, "bot_id": ctx.bot.id, "conversacion_id": ctx.conv.id, "pregunta": s(input, "pregunta") }))
                .await?;
            Ok("Registrada. El equipo la va a completar.".into())
        }

        "enviar_opciones" => {
            let opciones: Vec<String> = input["opciones"].as_array().into_iter().flatten().filter_map(|o| o.as_str()).map(|o| o.chars().take(24).collect()).take(10).collect();
            ctx.salidas.push(Salida::Opciones { texto: s(input, "texto").to_string(), opciones });
            Ok("Enviado al cliente. No repitas el texto; esperá su elección.".into())
        }

        "derivar_a_humano" => {
            let motivo = s(input, "motivo").to_string();
            let resumen = s(input, "resumen").to_string();
            ctx.derivado = Some((motivo, resumen));
            let (disponible, vuelve) = super::prompt::horario_humano(&ctx.empresa);
            Ok(if disponible {
                "Derivado. Avisale al cliente que una persona del equipo sigue la conversación en breve.".into()
            } else {
                format!("Derivado. El equipo no está disponible ahora: avisale que le responden {vuelve}.")
            })
        }

        "guardar_lead" => {
            let existente: Option<Value> = app.db.tabla("leads").select("id,datos").eq("conversacion_id", &ctx.conv.id).uno().await?;
            let mut datos = existente.as_ref().and_then(|e| e["datos"].as_object().cloned()).unwrap_or_default();
            if let Some(d) = input["datos"].as_object() {
                for (k, v) in d {
                    datos.insert(k.clone(), v.clone());
                }
            }
            datos.insert("resumen".into(), json!(s(input, "resumen")));
            let puntaje = match s(input, "puntaje") {
                p @ ("caliente" | "tibio" | "frio") => p,
                _ => "tibio",
            };
            let seguimiento = &ctx.bot.seguimiento;
            let proximo = seguimiento["activo"]
                .as_bool()
                .unwrap_or(false)
                .then(|| seguimiento["horas"][0].as_i64().unwrap_or(24))
                .map(|h| (Utc::now() + chrono::Duration::hours(h)).to_rfc3339());
            if let Some(e) = existente {
                app.db.tabla("leads").eq("id", s(&e, "id")).actualizar(json!({ "datos": datos, "puntaje": puntaje })).await?;
            } else {
                let lead: Value = app
                    .db
                    .tabla("leads")
                    .insertar(json!({
                        "empresa_id": emp, "contacto_id": ctx.contacto.id, "conversacion_id": ctx.conv.id,
                        "bot_id": ctx.bot.id, "datos": datos, "puntaje": puntaje, "proximo_seguimiento": proximo
                    }))
                    .await?;
                crate::notificar::evento(&app, &emp, "lead.creado", json!({ "lead": lead, "contacto": ctx.contacto.nombre_visible() })).await;
                if puntaje == "caliente" {
                    crate::notificar::equipo(
                        &app,
                        &ctx.empresa,
                        "Lead caliente",
                        &format!("{}: {}", ctx.contacto.nombre_visible(), s(input, "resumen")),
                        &format!("/e/{emp}/bandeja?c={}", ctx.conv.id),
                    )
                    .await;
                }
            }
            Ok("Lead guardado.".into())
        }

        "enviar_ubicacion" => {
            let sucursales: Vec<Value> = app.db.tabla("sucursales").eq("empresa_id", &emp).eq("activa", true).lista().await?;
            let buscada = s(input, "sucursal").to_lowercase();
            let suc = sucursales
                .iter()
                .find(|x| !buscada.is_empty() && s(x, "nombre").to_lowercase().contains(&buscada))
                .or(sucursales.first())
                .ok_or_else(|| anyhow!("no hay sucursales cargadas"))?;
            let (Some(lat), Some(lng)) = (suc["lat"].as_f64(), suc["lng"].as_f64()) else {
                return Ok(format!("La sucursal no tiene coordenadas. Dirección: {}", s(suc, "direccion")));
            };
            ctx.salidas.push(Salida::Ubicacion { nombre: s(suc, "nombre").into(), direccion: s(suc, "direccion").into(), lat, lng });
            Ok("Ubicación enviada.".into())
        }

        "buscar_productos" => {
            let mut q = app.db.tabla("productos").select("id,nombre,descripcion,precio,disponible,stock,categorias(nombre)").eq("empresa_id", &emp);
            let consulta = s(input, "consulta").trim();
            if !consulta.is_empty() {
                let limpio = consulta.replace([',', '(', ')', '*'], " ");
                q = q.or(&format!("nombre.ilike.*{limpio}*,descripcion.ilike.*{limpio}*"));
            }
            let prods: Vec<Value> = q.orden("orden", false).limite(15).lista().await?;
            if prods.is_empty() {
                return Ok("No se encontraron productos para esa búsqueda.".into());
            }
            Ok(serde_json::to_string(&prods.iter().map(|p| json!({
                "id": p["id"], "nombre": p["nombre"], "descripcion": p["descripcion"], "precio": p["precio"],
                "moneda": ctx.empresa.moneda, "disponible": p["disponible"].as_bool().unwrap_or(false) && p["stock"].as_i64().is_none_or(|s| s > 0),
                "categoria": p["categorias"]["nombre"]
            })).collect::<Vec<_>>())?)
        }

        "enviar_foto_producto" => {
            let p: Value = app.db.tabla("productos").eq("id", s(input, "producto_id")).eq("empresa_id", &emp).uno().await?.ok_or_else(|| anyhow!("producto inexistente"))?;
            let Some(url) = p["imagen_url"].as_str().filter(|u| !u.is_empty()) else {
                return Ok("Ese producto no tiene foto cargada.".into());
            };
            let precio = p["precio"].as_f64().map(|x| crate::web::ui::dinero(x, &ctx.empresa.moneda)).unwrap_or_default();
            ctx.salidas.push(Salida::Imagen { url: url.into(), texto: Some(format!("*{}* {}", s(&p, "nombre"), precio).trim().to_string()) });
            Ok("Foto enviada.".into())
        }

        "crear_pedido" => crear_pedido(ctx, input).await,

        "mis_pedidos" => {
            let ps: Vec<Value> = app
                .db
                .tabla("pedidos")
                .select("numero,estado,entrega,total,creado,pedido_items(nombre,cantidad)")
                .eq("contacto_id", &ctx.contacto.id)
                .orden("creado", true)
                .limite(5)
                .lista()
                .await?;
            Ok(if ps.is_empty() { "El cliente no tiene pedidos.".into() } else { serde_json::to_string(&ps)? })
        }

        "consultar_pedido_tienda" => crate::externos::tiendas::estado_pedido(&app, &emp, s(input, "numero")).await,

        "listar_servicios" => {
            let sv = agenda::servicios(&app, &emp).await?;
            if sv.is_empty() {
                return Ok("No hay servicios cargados.".into());
            }
            Ok(serde_json::to_string(&sv.iter().map(|x| json!({
                "id": x.id, "nombre": x.nombre, "descripcion": x.descripcion, "duracion_min": x.duracion_min,
                "precio": x.precio, "sena": if x.sena_modo == "no" { Value::Null } else { json!({ "modo": x.sena_modo, "monto": x.sena() }) }
            })).collect::<Vec<_>>())?)
        }

        "ver_disponibilidad" => {
            let sv = servicio(ctx, s(input, "servicio_id")).await?;
            let tz = ctx.empresa.tz();
            let hoy = Utc::now().with_timezone(&tz).date_naive();
            let desde = NaiveDate::parse_from_str(s(input, "fecha_desde"), "%Y-%m-%d").ok().filter(|d| *d >= hoy).unwrap_or(hoy);
            let pro = input["profesional_id"].as_str().filter(|p| !p.is_empty());
            let huecos = agenda::disponibilidad(&app, &ctx.empresa, &sv, pro, desde, 7).await?;
            if huecos.is_empty() {
                return Ok("No hay horarios libres en los próximos 7 días. Ofrecé anotarlo en lista de espera o probar otra semana.".into());
            }
            // Resumen compacto: hasta 6 horarios por día, primeros 4 días con lugar.
            let mut por_dia: Vec<(String, Vec<Value>)> = Vec::new();
            for h in huecos {
                let local = h.inicio.with_timezone(&tz);
                let dia = local.format("%Y-%m-%d (%a)").to_string();
                if por_dia.last().map(|(d, _)| d != &dia).unwrap_or(true) {
                    if por_dia.len() == 4 {
                        break;
                    }
                    por_dia.push((dia, Vec::new()));
                }
                let lista = &mut por_dia.last_mut().unwrap().1;
                if lista.len() < 6 {
                    lista.push(json!({ "inicio": local.format("%Y-%m-%d %H:%M").to_string(), "profesional_id": h.profesional_id, "profesional": h.profesional }));
                }
            }
            Ok(serde_json::to_string(&por_dia.into_iter().map(|(d, l)| json!({ "dia": d, "horarios": l })).collect::<Vec<_>>())?)
        }

        "reservar_turno" => {
            let sv = servicio(ctx, s(input, "servicio_id")).await?;
            let inicio = agenda::parsear_local(&ctx.empresa, s(input, "inicio"))?;
            if ctx.contacto.nombre.is_none() && !s(input, "nombre").is_empty() {
                app.db.tabla("contactos").eq("id", &ctx.contacto.id).actualizar(json!({ "nombre": s(input, "nombre") })).await?;
                ctx.contacto.nombre = Some(s(input, "nombre").into());
            }
            let notas = input["notas"].as_str();
            let r = agenda::reservar(&app, &ctx.empresa, &sv, s(input, "profesional_id"), inicio, &ctx.contacto.id, Some(&ctx.conv.id), notas).await?;
            Ok(match (r.link_pago, r.sena) {
                (Some(link), Some(monto)) => format!(
                    "Turno reservado (id {}) PENDIENTE DE PAGO. Para confirmarlo, el cliente tiene que pagar la seña de {} en este link (vence en 2 horas): {link}",
                    r.turno_id,
                    crate::web::ui::dinero(monto, &ctx.empresa.moneda)
                ),
                _ => format!("Turno confirmado (id {}). Confirmale al cliente día, hora y servicio.", r.turno_id),
            })
        }

        "mis_turnos" => {
            let ts: Vec<Value> = app
                .db
                .tabla("turnos")
                .select("id,inicio,estado,servicios(nombre),profesionales(nombre),pagos(link,estado)")
                .eq("contacto_id", &ctx.contacto.id)
                .en("estado", &["pendiente_pago".into(), "confirmado".into()])
                .gte("inicio", Utc::now().to_rfc3339())
                .orden("inicio", false)
                .lista()
                .await?;
            if ts.is_empty() {
                return Ok("El cliente no tiene turnos próximos.".into());
            }
            Ok(serde_json::to_string(&ts.iter().map(|t| json!({
                "turno_id": t["id"], "inicio": t["inicio"].as_str().and_then(|i| i.parse().ok()).map(|i| agenda::formatear_local(&ctx.empresa, i)),
                "estado": t["estado"], "servicio": t["servicios"]["nombre"], "profesional": t["profesionales"]["nombre"], "link_pago": t["pagos"]["link"]
            })).collect::<Vec<_>>())?)
        }

        "cancelar_turno" => {
            turno_del_contacto(ctx, s(input, "turno_id")).await?;
            agenda::cancelar(&app, &ctx.empresa, s(input, "turno_id")).await?;
            Ok("Turno cancelado.".into())
        }

        "reprogramar_turno" => {
            let t = turno_del_contacto(ctx, s(input, "turno_id")).await?;
            let sv = servicio(ctx, s(&t, "servicio_id")).await?;
            let inicio = agenda::parsear_local(&ctx.empresa, s(input, "nuevo_inicio"))?;
            let pro = input["profesional_id"].as_str().filter(|p| !p.is_empty()).unwrap_or(s(&t, "profesional_id")).to_string();
            // Se libera el turno actual y se reserva el nuevo; si falla, se restaura.
            app.db.tabla("turnos").eq("id", s(&t, "id")).actualizar(json!({ "estado": "cancelado" })).await?;
            match agenda::reservar(&app, &ctx.empresa, &sv, &pro, inicio, &ctx.contacto.id, Some(&ctx.conv.id), Some("Reprogramado")).await {
                Ok(r) => {
                    // La seña ya pagada se respeta: el turno nuevo queda confirmado y hereda el pago.
                    if !t["pago_id"].is_null() {
                        app.db.tabla("turnos").eq("id", &r.turno_id).actualizar(json!({ "estado": "confirmado", "pago_id": t["pago_id"] })).await?;
                    }
                    Ok(format!("Turno reprogramado a {}.", s(input, "nuevo_inicio")))
                }
                Err(e) => {
                    app.db.tabla("turnos").eq("id", s(&t, "id")).actualizar(json!({ "estado": t["estado"] })).await?;
                    Err(e)
                }
            }
        }

        "anotar_lista_espera" => {
            servicio(ctx, s(input, "servicio_id")).await?;
            app.db
                .tabla("lista_espera")
                .insertar_varios(json!({
                    "empresa_id": emp, "servicio_id": s(input, "servicio_id"), "contacto_id": ctx.contacto.id,
                    "desde": s(input, "desde"), "hasta": s(input, "hasta")
                }))
                .await?;
            Ok("Anotado en lista de espera.".into())
        }

        otro => {
            let ext = ctx.externas.iter().find(|e| e.nombre() == otro).cloned().ok_or_else(|| anyhow!("herramienta desconocida: {otro}"))?;
            ejecutar_externa(ctx, &ext, input).await
        }
    }
}

async fn servicio(ctx: &Contexto, id: &str) -> Result<agenda::Servicio> {
    ctx.app
        .db
        .tabla("servicios")
        .eq("id", id)
        .eq("empresa_id", &ctx.empresa.id)
        .uno()
        .await?
        .ok_or_else(|| anyhow!("servicio inexistente; usá listar_servicios"))
}

async fn turno_del_contacto(ctx: &Contexto, id: &str) -> Result<Value> {
    ctx.app
        .db
        .tabla("turnos")
        .eq("id", id)
        .eq("contacto_id", &ctx.contacto.id)
        .en("estado", &["pendiente_pago".into(), "confirmado".into()])
        .uno()
        .await?
        .ok_or_else(|| anyhow!("ese turno no existe o no es de este cliente; usá mis_turnos"))
}

async fn crear_pedido(ctx: &mut Contexto, input: &Value) -> Result<String> {
    let app = ctx.app.clone();
    let emp = ctx.empresa.id.clone();
    let mut items = Vec::new();
    let mut total = 0.0;
    for it in input["items"].as_array().into_iter().flatten() {
        let id = s(it, "producto_id");
        let cant = it["cantidad"].as_i64().unwrap_or(1).max(1);
        let p: Value = app.db.tabla("productos").eq("id", id).eq("empresa_id", &emp).uno().await?.ok_or_else(|| anyhow!("producto {id} inexistente"))?;
        if !p["disponible"].as_bool().unwrap_or(false) || p["stock"].as_i64().is_some_and(|st| st < cant) {
            return Err(anyhow!("{} no está disponible en esa cantidad", s(&p, "nombre")));
        }
        let precio = p["precio"].as_f64().ok_or_else(|| anyhow!("{} no tiene precio", s(&p, "nombre")))?;
        total += precio * cant as f64;
        items.push((id.to_string(), s(&p, "nombre").to_string(), cant, precio, p["stock"].as_i64()));
    }
    if items.is_empty() {
        return Err(anyhow!("el pedido no tiene productos"));
    }
    let entrega = if s(input, "entrega") == "envio" { "envio" } else { "retiro" };
    let pedido: Value = app
        .db
        .tabla("pedidos")
        .insertar(json!({
            "empresa_id": emp, "contacto_id": ctx.contacto.id, "conversacion_id": ctx.conv.id,
            "entrega": entrega, "direccion": input["direccion"], "notas": input["notas"],
            "total": total, "moneda": ctx.empresa.moneda
        }))
        .await?;
    let pid = s(&pedido, "id").to_string();
    app.db
        .tabla("pedido_items")
        .insertar_varios(Value::Array(items.iter().map(|(id, n, c, p, _)| json!({ "pedido_id": pid, "producto_id": id, "nombre": n, "cantidad": c, "precio_unitario": p })).collect()))
        .await?;
    for (id, _, c, _, stock) in &items {
        if let Some(st) = stock {
            app.db.tabla("productos").eq("id", id).actualizar(json!({ "stock": st - c })).await?;
        }
    }
    crate::notificar::evento(&app, &emp, "pedido.creado", json!({ "pedido": pedido, "items": items.iter().map(|i| json!({"nombre": i.1, "cantidad": i.2})).collect::<Vec<_>>() })).await;
    crate::notificar::equipo(&app, &ctx.empresa, "Pedido nuevo", &format!("#{} de {} — {}", pedido["numero"], ctx.contacto.nombre_visible(), crate::web::ui::dinero(total, &ctx.empresa.moneda)), &format!("/e/{emp}/pedidos")).await;

    let mut r = format!("Pedido #{} registrado. Total: {}.", pedido["numero"], crate::web::ui::dinero(total, &ctx.empresa.moneda));
    if input["pagar_online"].as_bool().unwrap_or(false) {
        let concepto = format!("Pedido #{} — {}", pedido["numero"], ctx.empresa.nombre);
        if let Some(link) = crate::externos::mercadopago::crear_cobro(&app, &ctx.empresa, Some(&ctx.contacto.id), &concepto, total, "pedido", &pid).await? {
            r.push_str(&format!(" Link de pago para pasarle al cliente: {link}"));
        } else {
            r.push_str(" (El pago online no está configurado: el pago se coordina al entregar.)");
        }
    }
    Ok(r)
}

async fn ejecutar_externa(ctx: &Contexto, ext: &Externa, input: &Value) -> Result<String> {
    let app = &ctx.app;
    match ext {
        Externa::Api { metodo, url, headers, secreto_id, .. } => {
            let mut req = match metodo.as_str() {
                "GET" => app.http.get(url).query(&input.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().map(str::to_string).unwrap_or(v.to_string()))).collect::<Vec<_>>()).unwrap_or_default()),
                "PUT" => app.http.put(url).json(input),
                "PATCH" => app.http.patch(url).json(input),
                _ => app.http.post(url).json(&json!({ "parametros": input, "contacto": { "id": ctx.contacto.id, "nombre": ctx.contacto.nombre, "telefono": ctx.contacto.telefono, "canal": ctx.contacto.canal_tipo } })),
            };
            for (k, v) in headers.as_object().into_iter().flatten() {
                if let Some(v) = v.as_str() {
                    req = req.header(k, v);
                }
            }
            if let Some(id) = secreto_id {
                if let Some(token) = app.db.leer_secreto(id).await? {
                    req = req.bearer_auth(token);
                }
            }
            let res = req.timeout(std::time::Duration::from_secs(20)).send().await?;
            let estado = res.status();
            let cuerpo: String = res.text().await?.chars().take(6000).collect();
            if !estado.is_success() {
                return Err(anyhow!("la API respondió {estado}: {cuerpo}"));
            }
            Ok(cuerpo)
        }
        Externa::Mcp { url, secreto_id, herramienta, .. } => {
            let token = match secreto_id {
                Some(id) => app.db.leer_secreto(id).await?,
                None => None,
            };
            super::mcp::llamar(app, url, token.as_deref(), herramienta, input).await
        }
    }
}
