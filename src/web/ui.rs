//! Layout y componentes comunes del panel.

use chrono::{DateTime, Utc};
use maud::{DOCTYPE, Markup, PreEscaped, html};

use crate::auth::Sesion;

pub fn documento(titulo: &str, cuerpo: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="es" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover";
                meta name="theme-color" content="#0b3d6e";
                title { (titulo) " · Faro" }
                link rel="manifest" href="/manifest.webmanifest";
                link rel="icon" href="/icono.svg" type="image/svg+xml";
                link rel="stylesheet" href="/static/app.css";
                script src="https://unpkg.com/htmx.org@2.0.4/dist/htmx.min.js" defer {}
                script src="/static/app.js" defer {}
            }
            body hx-boost="true" { (cuerpo) }
        }
    }
}

struct Item {
    clave: &'static str,
    texto: &'static str,
    ruta: &'static str,
    icono: &'static str,
    admin: bool,
}

const MENU: &[Item] = &[
    Item { clave: "inicio", texto: "Inicio", ruta: "", icono: "◎", admin: false },
    Item { clave: "bandeja", texto: "Bandeja", ruta: "/bandeja", icono: "✉", admin: false },
    Item { clave: "leads", texto: "Leads", ruta: "/leads", icono: "★", admin: false },
    Item { clave: "agenda", texto: "Agenda", ruta: "/agenda", icono: "◷", admin: false },
    Item { clave: "pedidos", texto: "Pedidos", ruta: "/pedidos", icono: "▤", admin: false },
    Item { clave: "bots", texto: "Bots", ruta: "/bots", icono: "✦", admin: true },
    Item { clave: "aprendizaje", texto: "Aprendizaje", ruta: "/aprendizaje", icono: "↻", admin: true },
    Item { clave: "catalogo", texto: "Catálogo", ruta: "/catalogo", icono: "▦", admin: true },
    Item { clave: "campanas", texto: "Campañas", ruta: "/campanas", icono: "➚", admin: true },
    Item { clave: "canales", texto: "Canales", ruta: "/canales", icono: "⇄", admin: true },
    Item { clave: "integraciones", texto: "Integraciones", ruta: "/integraciones", icono: "⚙", admin: true },
    Item { clave: "ajustes", texto: "Empresa y equipo", ruta: "/ajustes", icono: "☰", admin: true },
];

/// Página completa del panel con menú. `empresa` es el id de la empresa activa.
pub fn pagina(s: &Sesion, empresa: Option<&str>, activo: &str, titulo: &str, contenido: Markup) -> Markup {
    let es_admin = empresa.map(|e| s.puede_administrar(e)).unwrap_or(false);
    let nombre_empresa = empresa.and_then(|e| s.empresa(e)).map(|e| e.nombre.clone()).unwrap_or_default();
    documento(
        titulo,
        html! {
            div class="app" {
                header class="barra" {
                    button class="btn-icono solo-movil" type="button" onclick="document.body.classList.toggle('menu-abierto')" aria-label="Menú" { "☰" }
                    a href="/" class="marca" { img src="/icono.svg" alt="" width="26" height="26"; span { "Faro" } }
                    @if s.membresias.len() > 1 {
                        select class="selector-empresa" aria-label="Empresa" onchange="location.href='/e/'+this.value" {
                            @if empresa.is_none() { option value="" selected { "Elegí una empresa" } }
                            @for m in &s.membresias {
                                option value=(m.empresa.id) selected[Some(m.empresa.id.as_str()) == empresa] { (m.empresa.nombre) }
                            }
                        }
                    } @else if !nombre_empresa.is_empty() {
                        span class="nombre-empresa" { (nombre_empresa) }
                    }
                    div class="espacio" {}
                    a href="/cuenta" class="usuario" title=(s.email) { (inicial(&s.nombre, &s.email)) }
                }
                nav class="menu" {
                    @if let Some(e) = empresa {
                        @for it in MENU {
                            @if !it.admin || es_admin {
                                a href={ "/e/" (e) (it.ruta) } class={ "item" @if it.clave == activo { " activo" } } {
                                    span class="ico" { (it.icono) } span { (it.texto) }
                                }
                            }
                        }
                    }
                    @if s.es_superadmin {
                        div class="menu-titulo" { "Superadmin" }
                        a href="/admin/empresas" class={ "item" @if activo == "empresas" { " activo" } } { span class="ico" { "⌂" } span { "Empresas" } }
                        a href="/admin/costos" class={ "item" @if activo == "costos" { " activo" } } { span class="ico" { "$" } span { "Costos" } }
                    }
                    form method="post" action="/logout" class="salir" { button class="item" { span class="ico" { "⎋" } span { "Salir" } } }
                }
                div class="velo solo-movil" onclick="document.body.classList.remove('menu-abierto')" {}
                main class="contenido" {
                    div id="avisos" aria-live="polite" {}
                    h1 class="titulo" { (titulo) }
                    (contenido)
                }
            }
        },
    )
}

fn inicial(nombre: &str, email: &str) -> String {
    nombre.chars().next().or_else(|| email.chars().next()).map(|c| c.to_uppercase().to_string()).unwrap_or("?".into())
}

pub fn aviso_ok(msg: &str) -> Markup {
    html! { div class="alerta ok" role="status" { (msg) } }
}

pub fn aviso_error(msg: &str) -> Markup {
    html! { div class="alerta error" role="alert" { (msg) } }
}

pub fn vacio(msg: &str) -> Markup {
    html! { div class="vacio" { (msg) } }
}

/// "hace 5 min", "ayer 14:30", "12/03 09:15".
pub fn hace(t: DateTime<Utc>, tz: chrono_tz::Tz) -> String {
    let ahora = Utc::now();
    let d = ahora - t;
    if d.num_seconds() < 60 {
        return "recién".into();
    }
    if d.num_minutes() < 60 {
        return format!("hace {} min", d.num_minutes());
    }
    let local = t.with_timezone(&tz);
    let hoy = ahora.with_timezone(&tz).date_naive();
    if local.date_naive() == hoy {
        return local.format("%H:%M").to_string();
    }
    if hoy.pred_opt() == Some(local.date_naive()) {
        return local.format("ayer %H:%M").to_string();
    }
    local.format("%d/%m %H:%M").to_string()
}

pub fn fecha_hora(t: DateTime<Utc>, tz: chrono_tz::Tz) -> String {
    t.with_timezone(&tz).format("%d/%m/%Y %H:%M").to_string()
}

pub fn dinero(monto: f64, moneda: &str) -> String {
    let entero = monto.round() as i64;
    let s = entero.abs().to_string();
    let mut con_puntos = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            con_puntos.push('.');
        }
        con_puntos.push(c);
    }
    let signo = if entero < 0 { "-" } else { "" };
    match moneda {
        "USD" => format!("{signo}US$ {con_puntos}"),
        _ => format!("{signo}$ {con_puntos}"),
    }
}

/// Convierte saltos de línea y *negritas* estilo WhatsApp a HTML seguro.
pub fn texto_chat(t: &str) -> Markup {
    let escapado = maud::html! { (t) }.into_string();
    let mut out = String::new();
    let mut negrita = false;
    for c in escapado.chars() {
        match c {
            '*' => {
                out.push_str(if negrita { "</b>" } else { "<b>" });
                negrita = !negrita;
            }
            '\n' => out.push_str("<br>"),
            _ => out.push(c),
        }
    }
    if negrita {
        out.push_str("</b>");
    }
    PreEscaped(out)
}

pub fn chip(texto: &str, clase: &str) -> Markup {
    html! { span class={ "chip " (clase) } { (texto) } }
}

/// Lee un campo de checkbox de un formulario HTML.
pub fn marcado(v: &Option<String>) -> bool {
    matches!(v.as_deref(), Some("on" | "true" | "1"))
}

/// Separa líneas no vacías de un textarea.
pub fn lineas(t: &str) -> Vec<String> {
    t.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}
