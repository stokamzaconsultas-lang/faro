//! Agenda: próximos turnos, alta manual, servicios, profesionales, sucursales y bloqueos.

use std::collections::HashMap;

use axum::extract::{Form, Path, Query, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use chrono::{Duration, NaiveDate, Utc};
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::{Value, json};

use super::ui;
use super::{auditar, exigir_admin, exigir_operar, exigir_ver};
use crate::agenda;
use crate::auth::Sesion;
use crate::error::{AppError, Res};
use crate::{Estado, motor};

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/e/{eid}/agenda", get(turnos))
        .route("/e/{eid}/agenda/turnos", post(crear_turno))
        .route("/e/{eid}/agenda/turnos/{id}/estado", post(estado_turno))
        .route("/e/{eid}/agenda/config", get(config))
        .route("/e/{eid}/agenda/servicios", post(guardar_servicio))
        .route("/e/{eid}/agenda/profesionales", post(guardar_profesional))
        .route("/e/{eid}/agenda/sucursales", post(guardar_sucursal))
        .route("/e/{eid}/agenda/bloqueos", post(crear_bloqueo))
        .route("/e/{eid}/agenda/{tabla}/{id}/borrar", post(borrar))
}

type F = Form<HashMap<String, String>>;

fn t(f: &HashMap<String, String>, k: &str) -> String {
    f.get(k).map(|v| v.trim().to_string()).unwrap_or_default()
}

fn pestanas(eid: &str, activa: &str) -> Markup {
    html! {
        div class="pestanas" {
            a href={ "/e/" (eid) "/agenda" } class={ @if activa == "turnos" { "activa" } } { "Turnos" }
            a href={ "/e/" (eid) "/agenda/config" } class={ @if activa == "config" { "activa" } } { "Servicios y profesionales" }
        }
    }
}

#[derive(Deserialize, Default)]
struct Desde {
    desde: Option<String>,
}

async fn turnos(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Query(q): Query<Desde>) -> Res<Markup> {
    exigir_ver(&s, &eid)?;
    let empresa = motor::empresa(&app, &eid).await?;
    let tz = empresa.tz();
    let hoy = Utc::now().with_timezone(&tz).date_naive();
    let desde = q.desde.as_deref().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).unwrap_or(hoy);
    let ini = agenda::parsear_local(&empresa, &format!("{desde} 00:00"))?;
    let fin = ini + Duration::days(14);
    let lista: Vec<Value> = app
        .db
        .tabla("turnos")
        .select("*,servicios(nombre),profesionales(nombre),contactos(nombre,telefono),pagos(estado,monto,link)")
        .eq("empresa_id", &eid)
        .gte("inicio", ini.to_rfc3339())
        .lt("inicio", fin.to_rfc3339())
        .neq("estado", "cancelado")
        .orden("inicio", false)
        .lista()
        .await?;
    let servicios = agenda::servicios(&app, &eid).await?;
    let profesionales: Vec<Value> = app.db.tabla("profesionales").eq("empresa_id", &eid).eq("activo", true).lista().await?;
    let puede = s.puede_operar(&eid);

    let mut por_dia: Vec<(String, Vec<&Value>)> = Vec::new();
    for tr in &lista {
        let dia = tr["inicio"].as_str().and_then(|i| i.parse::<chrono::DateTime<Utc>>().ok()).map(|i| i.with_timezone(&tz).format("%A %d/%m").to_string()).unwrap_or_default();
        match por_dia.last_mut() {
            Some((d, v)) if *d == dia => v.push(tr),
            _ => por_dia.push((dia, vec![tr])),
        }
    }

    Ok(ui::pagina(
        &s,
        Some(&eid),
        "agenda",
        "Agenda",
        html! {
            @if s.puede_administrar(&eid) { (pestanas(&eid, "turnos")) }
            div class="fila" style="margin-bottom:12px" {
                a class="btn chico" href={ "/e/" (eid) "/agenda?desde=" ((desde - Duration::days(14)).format("%Y-%m-%d")) } { "← Anteriores" }
                b { (desde.format("%d/%m")) " al " ((desde + Duration::days(13)).format("%d/%m")) }
                a class="btn chico" href={ "/e/" (eid) "/agenda?desde=" ((desde + Duration::days(14)).format("%Y-%m-%d")) } { "Siguientes →" }
                @if desde != hoy { a class="btn chico" href={ "/e/" (eid) "/agenda" } { "Hoy" } }
            }
            @if servicios.is_empty() {
                div class="alerta aviso" { "Todavía no hay servicios. " @if s.puede_administrar(&eid) { a href={ "/e/" (eid) "/agenda/config" } { "Cargá servicios y profesionales" } " para que el bot pueda dar turnos." } }
            }
            @if por_dia.is_empty() { (ui::vacio("No hay turnos en estas dos semanas.")) }
            @for (dia, ts) in &por_dia {
                div class="dia" {
                    h3 { (traducir_dia(dia)) }
                    @for tr in ts {
                        @let id = tr["id"].as_str().unwrap_or_default();
                        div class="turno" style={ @if tr["estado"] == "pendiente_pago" { "border-left-color:var(--acento)" } @else if tr["estado"] == "completado" { "border-left-color:var(--ok)" } } {
                            span class="hora" {
                                (tr["inicio"].as_str().and_then(|i| i.parse::<chrono::DateTime<Utc>>().ok()).map(|i| i.with_timezone(&tz).format("%H:%M").to_string()).unwrap_or_default())
                                "–"
                                (tr["fin"].as_str().and_then(|i| i.parse::<chrono::DateTime<Utc>>().ok()).map(|i| i.with_timezone(&tz).format("%H:%M").to_string()).unwrap_or_default())
                            }
                            div style="flex:1;min-width:180px" {
                                b { (tr["servicios"]["nombre"].as_str().unwrap_or("Turno")) } " · " (tr["contactos"]["nombre"].as_str().or(tr["contactos"]["telefono"].as_str()).unwrap_or("Cliente"))
                                br; small class="suave" { (tr["profesionales"]["nombre"].as_str().unwrap_or("")) @if let Some(n) = tr["notas"].as_str() { " · " (n) } }
                            }
                            @match tr["estado"].as_str() {
                                Some("pendiente_pago") => (ui::chip("esperando seña", "aviso")),
                                Some("completado") => (ui::chip("completado", "ok")),
                                Some("ausente") => (ui::chip("ausente", "error")),
                                _ => (ui::chip("confirmado", "info")),
                            }
                            @if puede {
                                form hx-post={ "/e/" (eid) "/agenda/turnos/" (id) "/estado" } hx-trigger="change" hx-target="#avisos" {
                                    select name="estado" style="width:auto" {
                                        option value="" { "Cambiar…" }
                                        option value="confirmado" { "Confirmado" }
                                        option value="completado" { "Completado" }
                                        option value="ausente" { "Ausente" }
                                        option value="cancelado" { "Cancelar" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            @if puede && !servicios.is_empty() {
                details class="bloque" {
                    summary { "Cargar un turno a mano" }
                    form class="cuerpo" method="post" action={ "/e/" (eid) "/agenda/turnos" } {
                        div class="columnas" {
                            label { "Servicio" select name="servicio_id" required { @for sv in &servicios { option value=(sv.id) { (sv.nombre) " (" (sv.duracion_min) " min)" } } } }
                            label { "Profesional" select name="profesional_id" required { @for p in &profesionales { option value=(p["id"].as_str().unwrap_or("")) { (p["nombre"].as_str().unwrap_or("")) } } } }
                            label { "Fecha y hora" input type="datetime-local" name="inicio" required; }
                            label { "Nombre del cliente" input name="nombre" required; }
                            label { "Teléfono (WhatsApp, con código de país)" input name="telefono" placeholder="5491155556666"; }
                            label { "Notas" input name="notas"; }
                        }
                        div { button class="btn primario" { "Reservar" } }
                    }
                }
            }
        },
    ))
}

fn traducir_dia(s: &str) -> String {
    [("Monday", "lunes"), ("Tuesday", "martes"), ("Wednesday", "miércoles"), ("Thursday", "jueves"), ("Friday", "viernes"), ("Saturday", "sábado"), ("Sunday", "domingo")]
        .iter()
        .fold(s.to_string(), |acc, (en, es)| acc.replace(en, es))
}

async fn crear_turno(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Response> {
    exigir_operar(&s, &eid)?;
    let empresa = motor::empresa(&app, &eid).await?;
    let servicio: agenda::Servicio = app.db.tabla("servicios").eq("id", t(&f, "servicio_id")).eq("empresa_id", &eid).uno().await?.ok_or_else(AppError::no_encontrado)?;
    let inicio = agenda::parsear_local(&empresa, &t(&f, "inicio"))?;
    // Contacto: por teléfono de WhatsApp si lo hay; si no, uno manual.
    let tel: String = t(&f, "telefono").chars().filter(char::is_ascii_digit).collect();
    let (canal_tipo, externo) = if tel.is_empty() { ("manual".to_string(), uuid::Uuid::new_v4().to_string()) } else { ("whatsapp".to_string(), tel.clone()) };
    let contactos: Vec<Value> = app
        .db
        .tabla("contactos")
        .upsert(json!({ "empresa_id": eid, "canal_tipo": canal_tipo, "id_externo": externo, "nombre": t(&f, "nombre"), "telefono": if tel.is_empty() { Value::Null } else { json!(format!("+{tel}")) } }), "empresa_id,canal_tipo,id_externo")
        .await?;
    let contacto = contactos.first().and_then(|c| c["id"].as_str()).unwrap_or_default().to_string();
    let notas = t(&f, "notas");
    // Cargado por el equipo: sin seña online.
    let fin = inicio + Duration::minutes(servicio.duracion_min);
    app.db
        .tabla("turnos")
        .insertar::<Value>(json!({
            "empresa_id": eid, "servicio_id": servicio.id, "profesional_id": t(&f, "profesional_id"), "contacto_id": contacto,
            "inicio": inicio.to_rfc3339(), "fin": fin.to_rfc3339(), "estado": "confirmado", "notas": if notas.is_empty() { Value::Null } else { json!(notas) }
        }))
        .await
        .map_err(|e| if e.to_string().contains("23P01") { AppError::invalido("Ese profesional ya tiene un turno en ese horario.") } else { e.into() })?;
    auditar(&app, &s, Some(&eid), "crear", "turno", "", json!({ "inicio": t(&f, "inicio") })).await;
    Ok(Redirect::to(&format!("/e/{eid}/agenda")).into_response())
}

async fn estado_turno(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>, Form(f): F) -> Res<Html<String>> {
    exigir_operar(&s, &eid)?;
    let empresa = motor::empresa(&app, &eid).await?;
    match t(&f, "estado").as_str() {
        "cancelado" => agenda::cancelar(&app, &empresa, &id).await?,
        e @ ("confirmado" | "completado" | "ausente") => {
            app.db.tabla("turnos").eq("id", &id).eq("empresa_id", &eid).actualizar(json!({ "estado": e })).await?;
        }
        _ => return Ok(Html(String::new())),
    }
    auditar(&app, &s, Some(&eid), "estado", "turno", &id, json!({ "estado": t(&f, "estado") })).await;
    Ok(Html(ui::aviso_ok("Turno actualizado. Recargá para ver los cambios.").into_string()))
}

// ---------- Configuración ----------

async fn config(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>) -> Res<Markup> {
    exigir_admin(&s, &eid)?;
    let servicios: Vec<Value> = app.db.tabla("servicios").eq("empresa_id", &eid).orden("nombre", false).lista().await?;
    let profesionales: Vec<Value> = app.db.tabla("profesionales").select("*,profesional_servicios(servicio_id)").eq("empresa_id", &eid).orden("nombre", false).lista().await?;
    let sucursales: Vec<Value> = app.db.tabla("sucursales").eq("empresa_id", &eid).orden("nombre", false).lista().await?;
    let bloqueos: Vec<Value> = app.db.tabla("bloqueos").select("*,profesionales(nombre)").eq("empresa_id", &eid).gte("fin", Utc::now().to_rfc3339()).orden("inicio", false).lista().await?;
    let empresa = motor::empresa(&app, &eid).await?;
    let tz = empresa.tz();
    let url = app.url_publica().await.unwrap_or_default();
    let s_ = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();

    Ok(ui::pagina(
        &s,
        Some(&eid),
        "agenda",
        "Agenda",
        html! {
            (pestanas(&eid, "config"))
            details class="bloque" open {
                summary { "Servicios" }
                div class="cuerpo" {
                    @for sv in &servicios { (form_servicio(&eid, Some(sv))) }
                    h3 { "Nuevo servicio" }
                    (form_servicio(&eid, None))
                }
            }
            details class="bloque" open {
                summary { "Profesionales" }
                div class="cuerpo" {
                    p class="ayuda" { "Cada profesional usa el horario de la empresa salvo que le cargues uno propio. Si no marcás servicios, hace todos." }
                    @for p in &profesionales {
                        @let pid = s_(p, "id");
                        @let hechos: Vec<String> = p["profesional_servicios"].as_array().map(|a| a.iter().filter_map(|x| x["servicio_id"].as_str().map(str::to_string)).collect()).unwrap_or_default();
                        form class="tarjeta pila" method="post" action={ "/e/" (eid) "/agenda/profesionales" } style="margin:0" {
                            input type="hidden" name="id" value=(pid);
                            div class="columnas" {
                                label { "Nombre" input name="nombre" value=(s_(p, "nombre")) required; }
                                label { "Sucursal" select name="sucursal_id" { option value="" { "—" } @for su in &sucursales { option value=(s_(su, "id")) selected[p["sucursal_id"] == su["id"]] { (s_(su, "nombre")) } } } }
                            }
                            div class="fila" { @for sv in &servicios {
                                label class="check" { input type="checkbox" name={ "sv_" (s_(sv, "id")) } checked[hechos.contains(&s_(sv, "id"))]; span { (s_(sv, "nombre")) } }
                            } }
                            label class="check" { input type="checkbox" name="activo" checked[p["activo"].as_bool().unwrap_or(true)]; span { "Activo" } }
                            details { summary { "Horario propio (opcional)" }
                                (super::ui_horario(&p["horario"], "h_"))
                            }
                            small class="suave" { "Calendario para suscribirse desde Google Calendar (Otros calendarios → Desde URL): " code { (url) "/ical/" (pid) ".ics" } }
                            div class="fila" {
                                button class="btn primario chico" { "Guardar" }
                                button type="button" class="btn chico peligro" hx-post={ "/e/" (eid) "/agenda/profesionales/" (pid) "/borrar" } hx-confirm="¿Borrar profesional?" { "Borrar" }
                            }
                        }
                    }
                    form class="fila" method="post" action={ "/e/" (eid) "/agenda/profesionales" } {
                        input name="nombre" placeholder="Nombre del profesional" required style="flex:1";
                        input type="hidden" name="activo" value="on";
                        button class="btn" { "Agregar profesional" }
                    }
                }
            }
            details class="bloque" {
                summary { "Sucursales" }
                div class="cuerpo" {
                    @for su in &sucursales {
                        form class="columnas tres" method="post" action={ "/e/" (eid) "/agenda/sucursales" } {
                            input type="hidden" name="id" value=(s_(su, "id"));
                            label { "Nombre" input name="nombre" value=(s_(su, "nombre")) required; }
                            label { "Dirección" input name="direccion" value=(s_(su, "direccion")); }
                            label { "Coordenadas (lat, lng)" input name="coords" value=(su["lat"].as_f64().zip(su["lng"].as_f64()).map(|(a, b)| format!("{a}, {b}")).unwrap_or_default()) placeholder="-34.6037, -58.3816"; }
                            div class="fila" {
                                button class="btn chico" { "Guardar" }
                                button type="button" class="btn chico peligro" hx-post={ "/e/" (eid) "/agenda/sucursales/" (s_(su, "id")) "/borrar" } hx-confirm="¿Borrar sucursal?" { "Borrar" }
                            }
                        }
                    }
                    form class="columnas tres" method="post" action={ "/e/" (eid) "/agenda/sucursales" } {
                        label { "Nombre" input name="nombre" required; }
                        label { "Dirección" input name="direccion"; }
                        label { "Coordenadas (lat, lng)" span class="ayuda" { "En Google Maps: clic derecho sobre el lugar" } input name="coords" placeholder="-34.6037, -58.3816"; }
                        div { button class="btn" { "Agregar sucursal" } }
                    }
                }
            }
            details class="bloque" {
                summary { "Bloqueos (vacaciones, días sin atención)" }
                div class="cuerpo" {
                    @for b in &bloqueos {
                        div class="fila entre" {
                            span { (b["inicio"].as_str().and_then(|x| x.parse().ok()).map(|x| ui::fecha_hora(x, tz)).unwrap_or_default()) " → "
                                (b["fin"].as_str().and_then(|x| x.parse().ok()).map(|x| ui::fecha_hora(x, tz)).unwrap_or_default()) " · "
                                (b["profesionales"]["nombre"].as_str().unwrap_or("Todos")) " · " (b["motivo"].as_str().unwrap_or("")) }
                            button class="btn chico peligro" hx-post={ "/e/" (eid) "/agenda/bloqueos/" (s_(b, "id")) "/borrar" } hx-target="closest .fila" hx-swap="outerHTML" { "Quitar" }
                        }
                    }
                    form class="columnas" method="post" action={ "/e/" (eid) "/agenda/bloqueos" } {
                        label { "Desde" input type="datetime-local" name="inicio" required; }
                        label { "Hasta" input type="datetime-local" name="fin" required; }
                        label { "Profesional" select name="profesional_id" { option value="" { "Todos" } @for p in &profesionales { option value=(s_(p, "id")) { (s_(p, "nombre")) } } } }
                        label { "Motivo" input name="motivo" placeholder="Vacaciones"; }
                        div { button class="btn" { "Bloquear" } }
                    }
                }
            }
        },
    ))
}

fn form_servicio(eid: &str, sv: Option<&Value>) -> Markup {
    let v = |k: &str| sv.map(|s| match &s[k] { Value::String(x) => x.clone(), Value::Null => String::new(), o => o.to_string() }).unwrap_or_default();
    html! {
        form class="tarjeta pila" method="post" action={ "/e/" (eid) "/agenda/servicios" } style="margin:0" {
            @if let Some(s) = sv { input type="hidden" name="id" value=(s["id"].as_str().unwrap_or("")); }
            div class="columnas tres" {
                label { "Nombre" input name="nombre" value=(v("nombre")) required; }
                label { "Duración (min)" input type="number" name="duracion_min" min="5" step="5" value=(if v("duracion_min").is_empty() { "30".into() } else { v("duracion_min") }) required; }
                label { "Precio" input type="number" step="0.01" name="precio" value=(v("precio")); }
                label { "Seña" select name="sena_modo" { @for (o, txt) in [("no", "No requiere"), ("opcional", "Opcional"), ("obligatoria", "Obligatoria (link de pago)")] { option value=(o) selected[v("sena_modo") == o] { (txt) } } } }
                label { "Monto de seña" input type="number" step="0.01" name="sena_monto" value=(v("sena_monto")); }
                label { "o % del precio" input type="number" step="1" name="sena_porcentaje" value=(v("sena_porcentaje")); }
            }
            label { "Descripción" input name="descripcion" value=(v("descripcion")); }
            div class="fila" {
                label class="check" { input type="checkbox" name="activo" checked[sv.is_none() || sv.is_some_and(|s| s["activo"].as_bool().unwrap_or(true))]; span { "Activo" } }
                button class="btn chico primario" { @if sv.is_some() { "Guardar" } @else { "Agregar servicio" } }
                @if let Some(s) = sv {
                    button type="button" class="btn chico peligro" hx-post={ "/e/" (eid) "/agenda/servicios/" (s["id"].as_str().unwrap_or("")) "/borrar" } hx-confirm="¿Borrar servicio?" { "Borrar" }
                }
            }
        }
    }
}

fn num(s: &str) -> Value {
    s.replace(',', ".").parse::<f64>().ok().map(|n| json!(n)).unwrap_or(Value::Null)
}

async fn guardar_servicio(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let datos = json!({
        "empresa_id": eid, "nombre": t(&f, "nombre"), "descripcion": t(&f, "descripcion"),
        "duracion_min": t(&f, "duracion_min").parse::<i32>().unwrap_or(30).max(5), "precio": num(&t(&f, "precio")),
        "sena_modo": match t(&f, "sena_modo").as_str() { m @ ("opcional" | "obligatoria") => m, _ => "no" },
        "sena_monto": num(&t(&f, "sena_monto")), "sena_porcentaje": num(&t(&f, "sena_porcentaje")),
        "activo": ui::marcado(&f.get("activo").cloned())
    });
    match t(&f, "id") {
        id if id.is_empty() => {
            app.db.tabla("servicios").insertar_varios(datos).await?;
        }
        id => {
            app.db.tabla("servicios").eq("id", &id).eq("empresa_id", &eid).actualizar(datos).await?;
        }
    }
    Ok(Redirect::to(&format!("/e/{eid}/agenda/config")).into_response())
}

async fn guardar_profesional(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let horario = super::empresas::horario_desde_form(&f, "h_");
    let tiene_horario = horario.as_object().is_some_and(|o| o.values().any(|v| v.as_array().is_some_and(|a| !a.is_empty())));
    let datos = json!({
        "empresa_id": eid, "nombre": t(&f, "nombre"), "sucursal_id": Some(t(&f, "sucursal_id")).filter(|x| !x.is_empty()),
        "activo": ui::marcado(&f.get("activo").cloned()), "horario": if tiene_horario { horario } else { Value::Null }
    });
    let id = match t(&f, "id") {
        id if id.is_empty() => {
            let p: Value = app.db.tabla("profesionales").insertar(datos).await?;
            p["id"].as_str().unwrap_or_default().to_string()
        }
        id => {
            app.db.tabla("profesionales").eq("id", &id).eq("empresa_id", &eid).actualizar(datos).await?;
            id
        }
    };
    let servicios: Vec<String> = f.keys().filter_map(|k| k.strip_prefix("sv_").map(str::to_string)).collect();
    app.db.tabla("profesional_servicios").eq("profesional_id", &id).borrar().await?;
    if !servicios.is_empty() {
        app.db
            .tabla("profesional_servicios")
            .insertar_varios(Value::Array(servicios.iter().map(|sv| json!({ "profesional_id": id, "servicio_id": sv })).collect()))
            .await?;
    }
    Ok(Redirect::to(&format!("/e/{eid}/agenda/config")).into_response())
}

async fn guardar_sucursal(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let coords = t(&f, "coords");
    let (lat, lng) = coords.split_once(',').map(|(a, b)| (num(a.trim()), num(b.trim()))).unwrap_or((Value::Null, Value::Null));
    let datos = json!({ "empresa_id": eid, "nombre": t(&f, "nombre"), "direccion": t(&f, "direccion"), "lat": lat, "lng": lng });
    match t(&f, "id") {
        id if id.is_empty() => app.db.tabla("sucursales").insertar_varios(datos).await?,
        id => {
            app.db.tabla("sucursales").eq("id", &id).eq("empresa_id", &eid).actualizar(datos).await?;
        }
    }
    Ok(Redirect::to(&format!("/e/{eid}/agenda/config")).into_response())
}

async fn crear_bloqueo(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let empresa = motor::empresa(&app, &eid).await?;
    let ini = agenda::parsear_local(&empresa, &t(&f, "inicio"))?;
    let fin = agenda::parsear_local(&empresa, &t(&f, "fin"))?;
    if fin <= ini {
        return Err(AppError::invalido("El fin tiene que ser posterior al inicio."));
    }
    app.db
        .tabla("bloqueos")
        .insertar_varios(json!({ "empresa_id": eid, "profesional_id": Some(t(&f, "profesional_id")).filter(|x| !x.is_empty()), "inicio": ini.to_rfc3339(), "fin": fin.to_rfc3339(), "motivo": t(&f, "motivo") }))
        .await?;
    Ok(Redirect::to(&format!("/e/{eid}/agenda/config")).into_response())
}

async fn borrar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, tabla, id)): Path<(String, String, String)>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let tabla = match tabla.as_str() {
        x @ ("servicios" | "profesionales" | "sucursales" | "bloqueos") => x,
        _ => return Err(AppError::no_encontrado()),
    };
    app.db.tabla(tabla).eq("id", &id).eq("empresa_id", &eid).borrar().await?;
    Ok(([("HX-Redirect", format!("/e/{eid}/agenda/config"))], "").into_response())
}
