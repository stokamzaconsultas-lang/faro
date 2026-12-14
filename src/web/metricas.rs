//! Inicio de cada empresa (métricas) y costos por empresa (superadmin).

use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Extension, Router};
use chrono::{Duration, Utc};
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::{Value, json};

use super::ui;
use super::{exigir_superadmin, exigir_ver};
use crate::auth::Sesion;
use crate::error::Res;
use crate::modelos::Empresa;
use crate::{Estado, motor};

pub fn rutas() -> Router<Estado> {
    Router::new().route("/e/{eid}", get(inicio)).route("/admin/costos", get(costos))
}

#[derive(Deserialize, Default)]
struct Rango {
    dias: Option<i64>,
}

fn kpi(valor: String, etiqueta: &str) -> Markup {
    html! { div class="kpi" { div class="valor" { (valor) } div class="etiqueta" { (etiqueta) } } }
}

fn n(v: &Value, k: &str) -> f64 {
    v[k].as_f64().or_else(|| v[k].as_str().and_then(|s| s.parse().ok())).unwrap_or(0.0)
}

async fn inicio(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Query(r): Query<Rango>) -> Res<Markup> {
    exigir_ver(&s, &eid)?;
    let empresa = motor::empresa(&app, &eid).await?;
    let dias = r.dias.unwrap_or(30).clamp(1, 365);
    let hasta = Utc::now();
    let desde = hasta - Duration::days(dias);
    let m: Value = app.db.rpc("metricas_empresa", json!({ "p_empresa": eid, "p_desde": desde.to_rfc3339(), "p_hasta": hasta.to_rfc3339() })).await?;
    let esperando = app.db.tabla("conversaciones").eq("empresa_id", &eid).eq("estado", "humano").contar().await?;
    let canales = app.db.tabla("canales").eq("empresa_id", &eid).contar().await?;
    let notificaciones: Vec<Value> = app.db.tabla("notificaciones").eq("empresa_id", &eid).orden("creada", true).limite(8).lista().await?;

    let convs = n(&m, "conversaciones");
    let derivadas = n(&m, "derivadas");
    let resueltas = if convs > 0.0 { ((convs - derivadas) / convs * 100.0).round() } else { 0.0 };
    let temas = m["temas"].as_object().cloned().unwrap_or_default();
    let max_tema = temas.values().filter_map(Value::as_f64).fold(1.0_f64, f64::max);

    Ok(ui::pagina(
        &s,
        Some(&eid),
        "inicio",
        &empresa.nombre,
        html! {
            @if canales == 0 && s.puede_administrar(&eid) {
                div class="alerta aviso" { "Para empezar: configurá el bot en " a href={ "/e/" (eid) "/bots" } { "Bots" } " y conectá WhatsApp o Instagram en " a href={ "/e/" (eid) "/canales" } { "Canales" } "." }
            }
            @if esperando > 0 {
                a href={ "/e/" (eid) "/bandeja?f=esperando" } class="alerta aviso" style="display:block" { "⚠ " b { (esperando) } " chat(s) esperando a una persona →" }
            }
            div class="fila" style="margin-bottom:12px" {
                @for d in [7, 30, 90] {
                    a class={ "btn chico" @if dias == d { " primario" } } href={ "/e/" (eid) "?dias=" (d) } { "Últimos " (d) " días" }
                }
            }
            h2 { "Atención" }
            div class="kpis" {
                (kpi(format!("{convs}"), "Conversaciones"))
                (kpi(format!("{resueltas}%"), "Resueltas solo por el bot"))
                (kpi(format!("{derivadas}"), "Derivadas a una persona"))
                (kpi(m["resp_humano_min"].as_f64().map(|x| format!("{x} min")).unwrap_or("—".into()), "Respuesta humana promedio"))
                (kpi(format!("{}", n(&m, "mensajes_in")), "Mensajes recibidos"))
            }
            h2 { "Resultados" }
            div class="kpis" {
                (kpi(format!("{}", n(&m, "leads")), "Leads"))
                (kpi(format!("{}", n(&m, "leads_calientes")), "Leads calientes"))
                (kpi(format!("{}", n(&m, "turnos")), "Turnos reservados"))
                (kpi(format!("{}", n(&m, "pedidos")), "Pedidos"))
                (kpi(ui::dinero(n(&m, "vendido"), &empresa.moneda), "Vendido por chat"))
            }
            div class="columnas" {
                div class="tarjeta" {
                    h2 { "Temas más consultados" }
                    @if temas.is_empty() { p class="suave" { "Se calculan solos a medida que terminan las conversaciones." } }
                    div class="barras" { @for (t, v) in &temas {
                        @let x = v.as_f64().unwrap_or(0.0);
                        div class="barra-fila" { span { (t) } div class="pista" { div class="relleno" style={ "width:" ((x / max_tema * 100.0).round()) "%" } {} } span { (x) } }
                    } }
                }
                div class="tarjeta" {
                    h2 { "Últimos avisos" }
                    @if notificaciones.is_empty() { p class="suave" { "Sin avisos." } }
                    @for a in &notificaciones {
                        div style="padding:6px 0;border-bottom:1px solid var(--borde)" {
                            @if let Some(l) = a["link"].as_str() { a href=(l) { b { (a["titulo"].as_str().unwrap_or("")) } } } @else { b { (a["titulo"].as_str().unwrap_or("")) } }
                            br; small class="suave" { (a["cuerpo"].as_str().unwrap_or("")) " · " (a["creada"].as_str().and_then(|x| x.parse().ok()).map(|x| ui::hace(x, empresa.tz())).unwrap_or_default()) }
                        }
                    }
                }
            }
        },
    ))
}

async fn costos(State(app): State<Estado>, Extension(s): Extension<Sesion>, Query(r): Query<Rango>) -> Res<Markup> {
    exigir_superadmin(&s)?;
    let dias = r.dias.unwrap_or(30).clamp(1, 365);
    let desde = (Utc::now() - Duration::days(dias)).to_rfc3339();
    let empresas: Vec<Empresa> = app.db.tabla("empresas").orden("nombre", false).lista().await?;
    let usos: Vec<Value> = app.db.tabla("uso").select("empresa_id,proveedor,costo_usd").gte("creado", &desde).limite(100000).lista().await?;
    let mut filas: Vec<(String, f64, f64, f64, f64)> = empresas
        .iter()
        .map(|e| {
            let mut a = (0.0, 0.0, 0.0);
            for u in usos.iter().filter(|u| u["empresa_id"].as_str() == Some(e.id.as_str())) {
                let c = n(u, "costo_usd");
                match u["proveedor"].as_str() {
                    Some("anthropic") => a.0 += c,
                    Some("groq") => a.1 += c,
                    _ => a.2 += c,
                }
            }
            (e.nombre.clone(), a.0, a.1, a.2, a.0 + a.1 + a.2)
        })
        .collect();
    filas.sort_by(|a, b| b.4.total_cmp(&a.4));
    let total: f64 = filas.iter().map(|f| f.4).sum();
    Ok(ui::pagina(
        &s,
        None,
        "costos",
        "Costos por empresa",
        html! {
            div class="fila" style="margin-bottom:12px" {
                @for d in [7, 30, 90] { a class={ "btn chico" @if dias == d { " primario" } } href={ "/admin/costos?dias=" (d) } { "Últimos " (d) " días" } }
            }
            div class="kpis" { (kpi(format!("US$ {total:.2}"), "Total del período")) }
            div class="tabla-envoltorio" { table {
                thead { tr { th { "Empresa" } th { "Claude" } th { "Transcripción" } th { "Voz y otros" } th { "Total" } } }
                tbody { @for (nombre, ia, groq, otros, t) in &filas { tr {
                    td { (nombre) } td { (format!("US$ {ia:.3}")) } td { (format!("US$ {groq:.3}")) } td { (format!("US$ {otros:.3}")) } td { b { (format!("US$ {t:.2}")) } }
                } } }
            } }
            p class="ayuda" { "No incluye lo que Meta cobra por plantillas (se ve en el Administrador de WhatsApp) ni Vercel/Supabase." }
        },
    ))
}
