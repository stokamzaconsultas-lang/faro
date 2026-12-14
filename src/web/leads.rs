//! Leads: lista con filtros, estados, notas y exportación CSV.

use std::collections::HashMap;

use axum::extract::{Form, Path, Query, State};
use axum::http::header;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::{Value, json};

use super::ui;
use super::{exigir_operar, exigir_ver};
use crate::auth::Sesion;
use crate::error::Res;
use crate::{Estado, motor};

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/e/{eid}/leads", get(lista))
        .route("/e/{eid}/leads.csv", get(csv))
        .route("/e/{eid}/leads/{id}", post(actualizar))
}

#[derive(Deserialize, Default)]
struct Filtro {
    estado: Option<String>,
    puntaje: Option<String>,
}

async fn consultar(app: &Estado, eid: &str, f: &Filtro, limite: usize) -> anyhow::Result<Vec<Value>> {
    let mut q = app.db.tabla("leads").select("*,contactos(nombre,telefono,email,canal_tipo)").eq("empresa_id", eid);
    if let Some(e) = f.estado.as_deref().filter(|e| !e.is_empty()) {
        q = q.eq("estado", e);
    }
    if let Some(p) = f.puntaje.as_deref().filter(|p| !p.is_empty()) {
        q = q.eq("puntaje", p);
    }
    q.orden("creado", true).limite(limite).lista().await
}

async fn lista(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Query(f): Query<Filtro>) -> Res<Markup> {
    exigir_ver(&s, &eid)?;
    let leads = consultar(&app, &eid, &f, 300).await?;
    let tz = motor::empresa(&app, &eid).await?.tz();
    let puede = s.puede_operar(&eid);
    Ok(ui::pagina(
        &s,
        Some(&eid),
        "leads",
        "Leads",
        html! {
            form method="get" class="fila" style="margin-bottom:12px" {
                select name="estado" style="width:auto" onchange="this.form.requestSubmit()" {
                    option value="" { "Todos los estados" }
                    @for e in ["nuevo", "contactado", "ganado", "perdido"] { option value=(e) selected[f.estado.as_deref() == Some(e)] { (e) } }
                }
                select name="puntaje" style="width:auto" onchange="this.form.requestSubmit()" {
                    option value="" { "Todos los puntajes" }
                    @for p in ["caliente", "tibio", "frio"] { option value=(p) selected[f.puntaje.as_deref() == Some(p)] { (p) } }
                }
                div class="espacio" {}
                a class="btn" href={ "/e/" (eid) "/leads.csv?estado=" (f.estado.clone().unwrap_or_default()) "&puntaje=" (f.puntaje.clone().unwrap_or_default()) } hx-boost="false" { "Exportar CSV" }
            }
            @if leads.is_empty() { (ui::vacio("Todavía no hay leads. El bot los guarda cuando alguien muestra interés concreto.")) } @else {
                div class="tabla-envoltorio" { table {
                    thead { tr { th { "Contacto" } th { "Qué busca" } th { "Puntaje" } th { "Estado" } th { "Fecha" } } }
                    tbody { @for l in &leads {
                        @let id = l["id"].as_str().unwrap_or_default();
                        @let c = &l["contactos"];
                        tr {
                            td {
                                b { (c["nombre"].as_str().unwrap_or("Sin nombre")) } br;
                                small { (c["telefono"].as_str().or(c["email"].as_str()).unwrap_or("")) }
                                @if let Some(conv) = l["conversacion_id"].as_str() { br; a href={ "/e/" (eid) "/bandeja?c=" (conv) } { small { "Ver chat →" } } }
                            }
                            td style="max-width:360px" {
                                (l["datos"]["resumen"].as_str().unwrap_or(""))
                                @if let Some(o) = l["datos"].as_object() {
                                    br; small class="suave" { (o.iter().filter(|(k, _)| *k != "resumen").map(|(k, v)| format!("{k}: {}", v.as_str().unwrap_or(&v.to_string()))).collect::<Vec<_>>().join(" · ")) }
                                }
                            }
                            td { (ui::chip(l["puntaje"].as_str().unwrap_or(""), match l["puntaje"].as_str() { Some("caliente") => "error", Some("tibio") => "aviso", _ => "" })) }
                            td {
                                @if puede {
                                    form hx-post={ "/e/" (eid) "/leads/" (id) } hx-trigger="change" hx-target="#avisos" {
                                        select name="estado" style="width:auto" { @for e in ["nuevo", "contactado", "ganado", "perdido"] { option value=(e) selected[l["estado"] == e] { (e) } } }
                                    }
                                } @else { (l["estado"].as_str().unwrap_or("")) }
                            }
                            td { small { (l["creado"].as_str().and_then(|t| t.parse().ok()).map(|t| ui::hace(t, tz)).unwrap_or_default()) } }
                        }
                    } }
                } }
            }
        },
    ))
}

async fn actualizar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>, Form(f): Form<HashMap<String, String>>) -> Res<Html<String>> {
    exigir_operar(&s, &eid)?;
    let estado = match f.get("estado").map(String::as_str) {
        Some(e @ ("nuevo" | "contactado" | "ganado" | "perdido")) => e,
        _ => "nuevo",
    };
    let mut cambios = json!({ "estado": estado });
    if estado != "nuevo" {
        cambios["proximo_seguimiento"] = Value::Null;
    }
    app.db.tabla("leads").eq("id", &id).eq("empresa_id", &eid).actualizar(cambios).await?;
    Ok(Html(ui::aviso_ok("Lead actualizado.").into_string()))
}

fn celda(v: &str) -> String {
    let limpio = v.replace('"', "\"\"").replace(['\n', '\r'], " ");
    // Evita inyección de fórmulas en planillas.
    let limpio = if limpio.starts_with(['=', '+', '-', '@']) { format!("'{limpio}") } else { limpio };
    format!("\"{limpio}\"")
}

async fn csv(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Query(f): Query<Filtro>) -> Res<Response> {
    exigir_ver(&s, &eid)?;
    let leads = consultar(&app, &eid, &f, 10000).await?;
    let mut out = String::from("\u{feff}fecha,nombre,telefono,email,canal,puntaje,estado,resumen,datos\n");
    for l in leads {
        let c = &l["contactos"];
        let datos = l["datos"].as_object().map(|o| o.iter().filter(|(k, _)| *k != "resumen").map(|(k, v)| format!("{k}: {}", v.as_str().unwrap_or(&v.to_string()))).collect::<Vec<_>>().join("; ")).unwrap_or_default();
        out.push_str(
            &[
                l["creado"].as_str().unwrap_or(""),
                c["nombre"].as_str().unwrap_or(""),
                c["telefono"].as_str().unwrap_or(""),
                c["email"].as_str().unwrap_or(""),
                c["canal_tipo"].as_str().unwrap_or(""),
                l["puntaje"].as_str().unwrap_or(""),
                l["estado"].as_str().unwrap_or(""),
                l["datos"]["resumen"].as_str().unwrap_or(""),
                &datos,
            ]
            .iter()
            .map(|v| celda(v))
            .collect::<Vec<_>>()
            .join(","),
        );
        out.push('\n');
    }
    Ok(([(header::CONTENT_TYPE, "text/csv; charset=utf-8"), (header::CONTENT_DISPOSITION, "attachment; filename=\"leads.csv\"")], out).into_response())
}
