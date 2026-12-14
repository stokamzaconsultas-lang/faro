//! Empresas (superadmin), ajustes de la empresa, equipo y respuestas rápidas.

use std::collections::HashMap;

use axum::extract::{Form, Path, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use maud::{Markup, html};
use serde_json::{Value, json};

use super::ui::{self, lineas};
use super::{auditar, exigir_admin, exigir_superadmin};
use crate::auth::{self, Sesion};
use crate::error::{AppError, Res};
use crate::modelos::{Bot, Empresa};
use crate::{Estado, motor};

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/admin/empresas", get(lista).post(crear))
        .route("/admin/empresas/{id}/activa", post(alternar_activa))
        .route("/e/{eid}/ajustes", get(ajustes))
        .route("/e/{eid}/ajustes/datos", post(guardar_datos))
        .route("/e/{eid}/ajustes/horario", post(guardar_horario))
        .route("/e/{eid}/equipo", post(sumar_miembro))
        .route("/e/{eid}/equipo/{uid}/rol", post(cambiar_rol))
        .route("/e/{eid}/equipo/{uid}/quitar", post(quitar_miembro))
        .route("/e/{eid}/equipo/{uid}/clave", post(resetear_clave))
        .route("/e/{eid}/rapidas", post(crear_rapida))
        .route("/e/{eid}/rapidas/{id}/borrar", post(borrar_rapida))
}

type F = Form<HashMap<String, String>>;

fn campo<'a>(f: &'a HashMap<String, String>, k: &str) -> &'a str {
    f.get(k).map(|s| s.trim()).unwrap_or_default()
}

// ---------- Superadmin: empresas ----------

async fn lista(State(app): State<Estado>, Extension(s): Extension<Sesion>) -> Res<Markup> {
    exigir_superadmin(&s)?;
    let empresas: Vec<Empresa> = app.db.tabla("empresas").orden("nombre", false).lista().await?;
    Ok(ui::pagina(
        &s,
        None,
        "empresas",
        "Empresas",
        html! {
            div class="tarjeta angosta" {
                h2 { "Nueva empresa" }
                form method="post" action="/admin/empresas" class="pila" {
                    label { "Nombre" input name="nombre" required placeholder="Ej: Stoka"; }
                    div class="columnas" {
                        label { "País" select name="pais" { option value="AR" { "Argentina" } option value="CL" { "Chile" } } }
                        label { "Rubro" select name="rubro" {
                            @for (v, t) in super::bots::PLANTILLAS { option value=(v) { (t) } }
                        } }
                    }
                    button class="btn primario" { "Crear empresa" }
                }
            }
            @if empresas.is_empty() { (ui::vacio("Todavía no hay empresas.")) } @else {
                div class="tabla-envoltorio" { table {
                    thead { tr { th { "Empresa" } th { "País" } th { "Rubro" } th { "Estado" } th {} } }
                    tbody { @for e in &empresas { tr {
                        td { a href={ "/e/" (e.id) } { b { (e.nombre) } } br; small { (e.slug) } }
                        td { (e.pais) " · " (e.moneda) }
                        td { (e.rubro) }
                        td { @if e.activa { (ui::chip("activa", "ok")) } @else { (ui::chip("pausada", "error")) } }
                        td { form method="post" action={ "/admin/empresas/" (e.id) "/activa" } {
                            button class="btn chico" { @if e.activa { "Pausar" } @else { "Activar" } }
                        } }
                    } } }
                } }
            }
        },
    ))
}

fn slug(nombre: &str) -> String {
    let mut s = String::new();
    for c in nombre.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') {
            s.push('-');
        }
    }
    s.trim_matches('-').to_string()
}

async fn crear(State(app): State<Estado>, Extension(s): Extension<Sesion>, Form(f): F) -> Res<Response> {
    exigir_superadmin(&s)?;
    let nombre = campo(&f, "nombre");
    if nombre.is_empty() {
        return Err(AppError::invalido("Poné un nombre."));
    }
    let (moneda, tz) = match campo(&f, "pais") {
        "CL" => ("CLP", "America/Santiago"),
        _ => ("ARS", "America/Argentina/Buenos_Aires"),
    };
    let base = slug(nombre);
    let n = app.db.tabla("empresas").ilike("slug", &base).contar().await?;
    let slug = if n == 0 { base } else { format!("{base}-{}", n + 1) };
    let rubro = campo(&f, "rubro");
    let e: Value = app
        .db
        .tabla("empresas")
        .insertar(json!({ "nombre": nombre, "slug": slug, "pais": campo(&f, "pais"), "moneda": moneda, "zona_horaria": tz, "rubro": rubro }))
        .await?;
    let id = e["id"].as_str().unwrap_or_default().to_string();
    // Primer bot de la empresa, a partir de la plantilla del rubro.
    super::bots::crear_desde_plantilla(&app, &id, nombre, rubro).await?;
    auditar(&app, &s, Some(&id), "crear", "empresa", &id, json!({ "nombre": nombre })).await;
    Ok(Redirect::to(&format!("/e/{id}/ajustes")).into_response())
}

async fn alternar_activa(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(id): Path<String>) -> Res<Response> {
    exigir_superadmin(&s)?;
    let e = motor::empresa(&app, &id).await?;
    app.db.tabla("empresas").eq("id", &id).actualizar(json!({ "activa": !e.activa })).await?;
    auditar(&app, &s, Some(&id), if e.activa { "pausar" } else { "activar" }, "empresa", &id, json!({})).await;
    Ok(Redirect::to("/admin/empresas").into_response())
}

// ---------- Ajustes de la empresa ----------

const DIAS: [(&str, &str); 7] = [("lun", "Lunes"), ("mar", "Martes"), ("mie", "Miércoles"), ("jue", "Jueves"), ("vie", "Viernes"), ("sab", "Sábado"), ("dom", "Domingo")];

async fn ajustes(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>) -> Res<Markup> {
    exigir_admin(&s, &eid)?;
    let e = motor::empresa(&app, &eid).await?;
    let miembros: Vec<Value> = app.db.tabla("membresias").select("rol,usuario_id,perfiles(nombre,email)").eq("empresa_id", &eid).lista().await?;
    let rapidas: Vec<Value> = app.db.tabla("respuestas_rapidas").eq("empresa_id", &eid).orden("atajo", false).lista().await?;
    let franja = |dia: &str, i: usize, j: usize| -> String { e.horario[dia][i][j].as_str().unwrap_or_default().to_string() };

    Ok(ui::pagina(
        &s,
        Some(&eid),
        "ajustes",
        "Empresa y equipo",
        html! {
            details class="bloque" open {
                summary { "Datos y avisos" }
                form class="cuerpo" hx-post={ "/e/" (eid) "/ajustes/datos" } hx-target="#avisos" {
                    div class="columnas" {
                        label { "Nombre" input name="nombre" value=(e.nombre) required; }
                        label { "Rubro" select name="rubro" { @for (v, t) in super::bots::PLANTILLAS { option value=(v) selected[e.rubro == *v] { (t) } } } }
                        label { "País" select name="pais" { option value="AR" selected[e.pais == "AR"] { "Argentina" } option value="CL" selected[e.pais == "CL"] { "Chile" } } }
                        label { "Moneda" select name="moneda" { @for m in ["ARS", "CLP", "USD"] { option selected[e.moneda == m] { (m) } } } }
                        label { "Zona horaria" select name="zona_horaria" {
                            @for z in ["America/Argentina/Buenos_Aires", "America/Santiago", "America/Montevideo", "America/Bogota", "America/Mexico_City", "America/New_York", "Europe/Madrid"] {
                                option selected[e.zona_horaria == z] { (z) }
                            }
                        } }
                        label { "Límite de mensajes por minuto (anti-abuso)" input type="number" name="limite_mensajes_min" min="3" max="200" value=(e.limite_mensajes_min); }
                    }
                    h3 { "Avisos al equipo" }
                    p class="ayuda" { "Cuando un chat se deriva, entra un lead caliente o un pedido nuevo, avisamos por acá además del panel." }
                    div class="columnas" {
                        label { "Email del encargado" input type="email" name="notificar_email" value=[e.notificar_email.as_deref()]; }
                        label { "WhatsApp del encargado" span class="ayuda" { "Con código de país, ej. 5491155556666. Requiere asignar la plantilla \"aviso_encargado\" en Canales." }
                            input name="notificar_whatsapp" value=[e.notificar_whatsapp.as_deref()]; }
                    }
                    h3 { "Privacidad" }
                    label { "Borrar conversaciones después de (meses)" span class="ayuda" { "Vacío = no se borran. Recomendado para salud: 6 a 12." }
                        input type="number" name="retencion_meses" min="1" max="120" value=[e.retencion_meses]; }
                    div { button class="btn primario" { "Guardar" } }
                }
            }

            details class="bloque" {
                summary { "Horario de atención humana y feriados" }
                form class="cuerpo" hx-post={ "/e/" (eid) "/ajustes/horario" } hx-target="#avisos" {
                    p class="ayuda" { "El bot atiende 24/7. Este horario define cuándo hay personas para los chats derivados y los turnos disponibles de la agenda (salvo que un profesional tenga horario propio)." }
                    div class="tabla-envoltorio" { table {
                        thead { tr { th { "Día" } th { "Turno 1" } th { "Turno 2 (opcional)" } } }
                        tbody { @for (k, nombre) in DIAS { tr {
                            td { (nombre) }
                            td { div class="fila" {
                                input type="time" name={ (k) "_a1" } value=(franja(k, 0, 0)) style="width:auto";
                                span { "a" }
                                input type="time" name={ (k) "_c1" } value=(franja(k, 0, 1)) style="width:auto";
                            } }
                            td { div class="fila" {
                                input type="time" name={ (k) "_a2" } value=(franja(k, 1, 0)) style="width:auto";
                                span { "a" }
                                input type="time" name={ (k) "_c2" } value=(franja(k, 1, 1)) style="width:auto";
                            } }
                        } } }
                    } }
                    label { "Feriados y días cerrados" span class="ayuda" { "Una fecha por línea, formato AAAA-MM-DD." }
                        textarea name="feriados" placeholder="2026-12-25" { (Bot::lista(&e.feriados).join("\n")) } }
                    div { button class="btn primario" { "Guardar horario" } }
                }
            }

            details class="bloque" open {
                summary { "Equipo" }
                div class="cuerpo" {
                    div id="clave-nueva" {}
                    div class="tabla-envoltorio" { table {
                        thead { tr { th { "Persona" } th { "Rol" } th {} } }
                        tbody { @for m in &miembros {
                            @let uid = m["usuario_id"].as_str().unwrap_or_default();
                            tr {
                                td { b { (m["perfiles"]["nombre"].as_str().unwrap_or("")) } br; small { (m["perfiles"]["email"].as_str().unwrap_or("")) } }
                                td { form hx-post={ "/e/" (eid) "/equipo/" (uid) "/rol" } hx-trigger="change" hx-target="#avisos" {
                                    select name="rol" {
                                        @for (v, t) in [("admin", "Administrador"), ("agente", "Agente"), ("lectura", "Solo lectura")] {
                                            option value=(v) selected[m["rol"] == v] { (t) }
                                        }
                                    }
                                } }
                                td { div class="fila" {
                                    button class="btn chico" hx-post={ "/e/" (eid) "/equipo/" (uid) "/clave" } hx-target="#clave-nueva" hx-confirm="¿Generar una contraseña nueva para esta persona?" { "Nueva clave" }
                                    button class="btn chico peligro" hx-post={ "/e/" (eid) "/equipo/" (uid) "/quitar" } hx-confirm="¿Quitar a esta persona del equipo?" hx-target="closest tr" hx-swap="outerHTML" { "Quitar" }
                                } }
                            }
                        } }
                    } }
                    h3 { "Sumar a alguien" }
                    form hx-post={ "/e/" (eid) "/equipo" } hx-target="#clave-nueva" class="columnas tres" {
                        label { "Nombre" input name="nombre" required; }
                        label { "Email" input type="email" name="email" required; }
                        label { "Rol" select name="rol" { option value="agente" { "Agente (atiende chats)" } option value="admin" { "Administrador" } option value="lectura" { "Solo lectura" } } }
                        div { button class="btn primario" { "Sumar" } }
                    }
                    p class="ayuda" { "Administrador: configura bots, canales e integraciones. Agente: atiende chats, leads, turnos y pedidos. Solo lectura: ve sin modificar." }
                }
            }

            details class="bloque" {
                summary { "Respuestas rápidas" }
                div class="cuerpo" {
                    p class="ayuda" { "En la bandeja, escribí /atajo y un espacio para insertar el texto." }
                    div id="rapidas" class="pila" {
                        @for r in &rapidas { (fila_rapida(&eid, r)) }
                    }
                    form hx-post={ "/e/" (eid) "/rapidas" } hx-target="#rapidas" hx-swap="beforeend" data-limpiar class="columnas" {
                        label { "Atajo" input name="atajo" required pattern="[a-z0-9_-]+" placeholder="precios"; }
                        label { "Texto" textarea name="texto" required {} }
                        div { button class="btn" { "Agregar" } }
                    }
                }
            }
        },
    ))
}

fn fila_rapida(eid: &str, r: &Value) -> Markup {
    html! {
        div class="fila entre tarjeta" style="margin:0" {
            div { code { "/" (r["atajo"].as_str().unwrap_or_default()) } " " (r["texto"].as_str().unwrap_or_default()) }
            button class="btn chico peligro" hx-post={ "/e/" (eid) "/rapidas/" (r["id"].as_str().unwrap_or_default()) "/borrar" } hx-target="closest .tarjeta" hx-swap="outerHTML" { "Borrar" }
        }
    }
}

async fn guardar_datos(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let opt = |k: &str| -> Value { if campo(&f, k).is_empty() { Value::Null } else { json!(campo(&f, k)) } };
    let cambios = json!({
        "nombre": campo(&f, "nombre"), "rubro": campo(&f, "rubro"), "pais": campo(&f, "pais"), "moneda": campo(&f, "moneda"),
        "zona_horaria": campo(&f, "zona_horaria"), "limite_mensajes_min": campo(&f, "limite_mensajes_min").parse::<i32>().unwrap_or(20),
        "notificar_email": opt("notificar_email"),
        "notificar_whatsapp": if campo(&f, "notificar_whatsapp").is_empty() { Value::Null } else { json!(campo(&f, "notificar_whatsapp").chars().filter(char::is_ascii_digit).collect::<String>()) },
        "retencion_meses": campo(&f, "retencion_meses").parse::<i32>().ok()
    });
    app.db.tabla("empresas").eq("id", &eid).actualizar(cambios.clone()).await?;
    auditar(&app, &s, Some(&eid), "editar", "empresa", &eid, cambios).await;
    Ok(Html(ui::aviso_ok("Datos guardados.").into_string()))
}

async fn guardar_horario(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let horario = horario_desde_form(&f, "");
    let feriados: Vec<String> = lineas(campo(&f, "feriados")).into_iter().filter(|l| chrono::NaiveDate::parse_from_str(l, "%Y-%m-%d").is_ok()).collect();
    app.db.tabla("empresas").eq("id", &eid).actualizar(json!({ "horario": horario, "feriados": feriados })).await?;
    auditar(&app, &s, Some(&eid), "editar", "horario", &eid, json!({})).await;
    Ok(Html(ui::aviso_ok("Horario guardado.").into_string()))
}

/// Arma el JSON de horario desde campos "{prefijo}{dia}_a1" / "_c1" / "_a2" / "_c2".
pub fn horario_desde_form(f: &HashMap<String, String>, prefijo: &str) -> Value {
    let mut h = serde_json::Map::new();
    for (k, _) in DIAS {
        let mut franjas = Vec::new();
        for i in 1..=2 {
            let a = campo(f, &format!("{prefijo}{k}_a{i}"));
            let c = campo(f, &format!("{prefijo}{k}_c{i}"));
            if !a.is_empty() && !c.is_empty() && a < c {
                franjas.push(json!([a, c]));
            }
        }
        h.insert(k.into(), Value::Array(franjas));
    }
    Value::Object(h)
}

// ---------- Equipo ----------

async fn sumar_miembro(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let email = campo(&f, "email").to_lowercase();
    let rol = match campo(&f, "rol") {
        r @ ("admin" | "agente" | "lectura") => r,
        _ => "agente",
    };
    let existente: Option<Value> = app.db.tabla("perfiles").select("id").eq("email", &email).uno().await?;
    let (uid, clave) = match existente {
        Some(p) => (p["id"].as_str().unwrap_or_default().to_string(), None),
        None => {
            let clave = auth::clave_aleatoria();
            let id = auth::crear_usuario(&app, &email, &clave, campo(&f, "nombre")).await?;
            (id, Some(clave))
        }
    };
    app.db.tabla("membresias").upsert::<Value>(json!({ "empresa_id": eid, "usuario_id": uid, "rol": rol }), "empresa_id,usuario_id").await?;
    auditar(&app, &s, Some(&eid), "sumar", "miembro", &uid, json!({ "email": email, "rol": rol })).await;
    let url = app.url_publica().await.unwrap_or_default();
    Ok(Html(
        html! {
            div class="alerta ok" {
                @if let Some(c) = clave {
                    "Listo. Pasale estos datos a " b { (email) } ": entra en " b { (url) "/login" } " con la contraseña " code { (c) } " (puede cambiarla en Mi cuenta). Recargá la página para verlo en la lista."
                } @else {
                    "Listo: " (email) " ya tenía cuenta y ahora es parte del equipo. Recargá la página para verlo."
                }
            }
        }
        .into_string(),
    ))
}

async fn cambiar_rol(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, uid)): Path<(String, String)>, Form(f): F) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let rol = match campo(&f, "rol") {
        r @ ("admin" | "agente" | "lectura") => r,
        _ => return Err(AppError::invalido("Rol inválido")),
    };
    if uid == s.usuario_id && rol != "admin" && !s.es_superadmin {
        return Err(AppError::invalido("No podés quitarte el rol de administrador a vos mismo."));
    }
    app.db.tabla("membresias").eq("empresa_id", &eid).eq("usuario_id", &uid).actualizar(json!({ "rol": rol })).await?;
    auditar(&app, &s, Some(&eid), "cambiar_rol", "miembro", &uid, json!({ "rol": rol })).await;
    Ok(Html(ui::aviso_ok("Rol actualizado.").into_string()))
}

async fn quitar_miembro(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, uid)): Path<(String, String)>) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    if uid == s.usuario_id {
        return Err(AppError::invalido("No podés quitarte a vos mismo."));
    }
    app.db.tabla("membresias").eq("empresa_id", &eid).eq("usuario_id", &uid).borrar().await?;
    auditar(&app, &s, Some(&eid), "quitar", "miembro", &uid, json!({})).await;
    Ok(Html(String::new()))
}

async fn resetear_clave(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, uid)): Path<(String, String)>) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let es_miembro = app.db.tabla("membresias").eq("empresa_id", &eid).eq("usuario_id", &uid).contar().await? > 0;
    if !es_miembro {
        return Err(AppError::prohibido());
    }
    let clave = auth::clave_aleatoria();
    auth::resetear_clave(&app, &uid, &clave).await?;
    auditar(&app, &s, Some(&eid), "resetear_clave", "miembro", &uid, json!({})).await;
    Ok(Html(html! { div class="alerta ok" { "Contraseña nueva: " code { (clave) } " — pasásela a la persona; la puede cambiar en Mi cuenta." } }.into_string()))
}

// ---------- Respuestas rápidas ----------

async fn crear_rapida(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): F) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let atajo: String = campo(&f, "atajo").to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    if atajo.is_empty() || campo(&f, "texto").is_empty() {
        return Err(AppError::invalido("Completá atajo y texto."));
    }
    let r: Value = app.db.tabla("respuestas_rapidas").insertar(json!({ "empresa_id": eid, "atajo": atajo, "texto": campo(&f, "texto") })).await?;
    Ok(Html(fila_rapida(&eid, &r).into_string()))
}

async fn borrar_rapida(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    app.db.tabla("respuestas_rapidas").eq("id", &id).eq("empresa_id", &eid).borrar().await?;
    Ok(Html(String::new()))
}
