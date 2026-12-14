//! Panel web (HTML servido por Rust + HTMX).

mod agenda;
mod bandeja;
mod bots;
mod campanas;
mod canales;
mod catalogo;
mod empresas;
mod integraciones;
mod leads;
mod metricas;
mod mejora;
mod publico;
pub mod ui;

use axum::extract::{Form, Query, State};
use axum::http::{HeaderMap, header};
use axum::middleware;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use maud::{Markup, html};
use serde::Deserialize;

use crate::Estado;
use crate::auth::{self, Sesion};
use crate::error::{AppError, Res};

pub fn rutas(app: Estado) -> Router<Estado> {
    let privadas = Router::new()
        .route("/", get(inicio))
        .route("/cuenta", get(cuenta).post(cuenta_guardar))
        .merge(empresas::rutas())
        .merge(metricas::rutas())
        .merge(bandeja::rutas())
        .merge(bots::rutas())
        .merge(canales::rutas())
        .merge(leads::rutas())
        .merge(agenda::rutas())
        .merge(catalogo::rutas())
        .merge(integraciones::rutas())
        .merge(campanas::rutas())
        .merge(mejora::rutas())
        .layer(middleware::from_fn_with_state(app, auth::requiere_sesion));

    Router::new()
        .route("/login", get(login_form).post(login))
        .route("/logout", post(logout))
        .route("/health", get(|| async { axum::Json(serde_json::json!({ "servicio": "faro", "estado": "ok" })) }))
        .route("/static/app.css", get(css))
        .route("/static/app.js", get(js))
        .route("/manifest.webmanifest", get(manifest))
        .route("/sw.js", get(service_worker))
        .route("/icono.svg", get(icono))
        .merge(publico::rutas())
        .merge(privadas)
}

// ---------- Archivos estáticos (embebidos en el binario) ----------

fn estatico(tipo: &'static str, cuerpo: &'static str) -> Response {
    ([(header::CONTENT_TYPE, tipo), (header::CACHE_CONTROL, "public, max-age=300")], cuerpo).into_response()
}
async fn css() -> Response {
    estatico("text/css; charset=utf-8", include_str!("../../static/app.css"))
}
async fn js() -> Response {
    estatico("application/javascript; charset=utf-8", include_str!("../../static/app.js"))
}
async fn manifest() -> Response {
    estatico("application/manifest+json", include_str!("../../static/manifest.webmanifest"))
}
async fn service_worker() -> Response {
    estatico("application/javascript; charset=utf-8", include_str!("../../static/sw.js"))
}
async fn icono() -> Response {
    estatico("image/svg+xml", include_str!("../../static/icono.svg"))
}

// ---------- Login ----------

#[derive(Deserialize)]
struct Volver {
    volver: Option<String>,
}

async fn login_form(Query(q): Query<Volver>) -> Markup {
    pagina_login(None, q.volver.as_deref().unwrap_or("/"))
}

fn pagina_login(error: Option<&str>, volver: &str) -> Markup {
    ui::documento(
        "Ingresar",
        html! {
            main class="login" {
                form method="post" action="/login" class="tarjeta login-caja" {
                    div class="marca" { img src="/icono.svg" alt="" width="40" height="40"; span { "Faro" } }
                    h1 { "Ingresar al panel" }
                    @if let Some(e) = error { div class="alerta error" { (e) } }
                    input type="hidden" name="volver" value=(volver);
                    label { "Email" input type="email" name="email" required autocomplete="username" autofocus; }
                    label { "Contraseña" input type="password" name="clave" required autocomplete="current-password"; }
                    button class="btn primario ancho" { "Ingresar" }
                }
            }
        },
    )
}

#[derive(Deserialize)]
struct LoginForm {
    email: String,
    clave: String,
    volver: Option<String>,
}

async fn login(State(app): State<Estado>, headers: HeaderMap, Form(f): Form<LoginForm>) -> Response {
    let volver = f.volver.filter(|v| v.starts_with('/') && !v.starts_with("//")).unwrap_or_else(|| "/".into());
    match auth::login(&app, f.email.trim(), &f.clave).await {
        Ok(t) => {
            let mut r = Redirect::to(&volver).into_response();
            for c in auth::cookies_sesion(&t, auth::es_https(&headers)) {
                r.headers_mut().append(header::SET_COOKIE, c);
            }
            r
        }
        Err(e) => pagina_login(Some(&e.to_string()), &volver).into_response(),
    }
}

async fn logout() -> Response {
    let mut r = Redirect::to("/login").into_response();
    for c in auth::cookies_borrar() {
        r.headers_mut().append(header::SET_COOKIE, c);
    }
    r
}

// ---------- Inicio ----------

async fn inicio(Extension(s): Extension<Sesion>) -> Response {
    if let Some(m) = s.membresias.first() {
        return Redirect::to(&format!("/e/{}", m.empresa.id)).into_response();
    }
    if s.es_superadmin {
        return Redirect::to("/admin/empresas").into_response();
    }
    ui::documento(
        "Sin empresa",
        html! {
            main class="login" { div class="tarjeta login-caja" {
                h1 { "Todavía no tenés empresas asignadas" }
                p { "Pedile a un administrador que te sume a su equipo." }
                form method="post" action="/logout" { button class="btn" { "Salir" } }
            } }
        },
    )
    .into_response()
}

// ---------- Mi cuenta ----------

async fn cuenta(Extension(s): Extension<Sesion>) -> Markup {
    ui::pagina(
        &s,
        None,
        "cuenta",
        "Mi cuenta",
        html! {
            div class="tarjeta angosta" {
                p { "Ingresaste como " b { (s.email) } "." }
                form hx-post="/cuenta" hx-target="#avisos" class="pila" {
                    label { "Nueva contraseña" input type="password" name="clave" minlength="8" required autocomplete="new-password"; }
                    button class="btn primario" { "Cambiar contraseña" }
                }
            }
        },
    )
}

#[derive(Deserialize)]
struct ClaveForm {
    clave: String,
}

async fn cuenta_guardar(
    State(app): State<Estado>,
    Extension(token): Extension<auth::TokenAcceso>,
    Form(f): Form<ClaveForm>,
) -> Res<Html<String>> {
    if f.clave.len() < 8 {
        return Err(AppError::invalido("La contraseña tiene que tener al menos 8 caracteres."));
    }
    auth::cambiar_clave(&app, &token.0, &f.clave).await?;
    Ok(Html(ui::aviso_ok("Contraseña actualizada.").into_string()))
}

/// Tabla de horario semanal (dos franjas por día) para formularios; campos "{prefijo}{dia}_a1" etc.
pub fn ui_horario(horario: &serde_json::Value, prefijo: &str) -> Markup {
    const DIAS: [(&str, &str); 7] = [("lun", "Lunes"), ("mar", "Martes"), ("mie", "Miércoles"), ("jue", "Jueves"), ("vie", "Viernes"), ("sab", "Sábado"), ("dom", "Domingo")];
    let franja = |dia: &str, i: usize, j: usize| horario[dia][i][j].as_str().unwrap_or_default().to_string();
    html! {
        div class="tabla-envoltorio" { table {
            thead { tr { th { "Día" } th { "Turno 1" } th { "Turno 2" } } }
            tbody { @for (k, nombre) in DIAS { tr {
                td { (nombre) }
                @for i in 0..2 { td { div class="fila" style="flex-wrap:nowrap" {
                    input type="time" name={ (prefijo) (k) "_a" (i + 1) } value=(franja(k, i, 0)) style="width:auto";
                    input type="time" name={ (prefijo) (k) "_c" (i + 1) } value=(franja(k, i, 1)) style="width:auto";
                } } }
            } } }
        } }
    }
}

// ---------- Helpers de permisos ----------

pub fn exigir_ver(s: &Sesion, empresa: &str) -> Res<()> {
    if s.puede_ver(empresa) { Ok(()) } else { Err(AppError::prohibido()) }
}
pub fn exigir_operar(s: &Sesion, empresa: &str) -> Res<()> {
    if s.puede_operar(empresa) { Ok(()) } else { Err(AppError::prohibido()) }
}
pub fn exigir_admin(s: &Sesion, empresa: &str) -> Res<()> {
    if s.puede_administrar(empresa) { Ok(()) } else { Err(AppError::prohibido()) }
}
pub fn exigir_superadmin(s: &Sesion) -> Res<()> {
    if s.es_superadmin { Ok(()) } else { Err(AppError::prohibido()) }
}

/// Registra una acción en la auditoría (sin frenar la operación si falla).
pub async fn auditar(app: &Estado, s: &Sesion, empresa: Option<&str>, accion: &str, entidad: &str, entidad_id: &str, datos: serde_json::Value) {
    let r = app
        .db
        .tabla("auditoria")
        .insertar_varios(serde_json::json!({
            "empresa_id": empresa, "usuario_id": s.usuario_id, "accion": accion,
            "entidad": entidad, "entidad_id": entidad_id, "datos": datos
        }))
        .await;
    if let Err(e) = r {
        eprintln!("[auditoria] {e:#}");
    }
}
