//! Catálogo (productos y categorías) y pedidos.

use std::collections::HashMap;

use axum::extract::{Form, Multipart, Path, Query, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::{Value, json};

use super::ui;
use super::{auditar, exigir_admin, exigir_operar, exigir_ver};
use crate::auth::Sesion;
use crate::error::{AppError, Res};
use crate::{Estado, motor};

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/e/{eid}/catalogo", get(catalogo))
        .route("/e/{eid}/catalogo/productos", post(guardar_producto))
        .route("/e/{eid}/catalogo/categorias", post(guardar_categoria))
        .route("/e/{eid}/catalogo/importar", post(importar))
        .route("/e/{eid}/catalogo/{tabla}/{id}/borrar", post(borrar))
        .route("/e/{eid}/pedidos", get(pedidos))
        .route("/e/{eid}/pedidos/{id}/estado", post(estado_pedido))
}

async fn catalogo(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>) -> Res<Markup> {
    exigir_admin(&s, &eid)?;
    let empresa = motor::empresa(&app, &eid).await?;
    let categorias: Vec<Value> = app.db.tabla("categorias").eq("empresa_id", &eid).orden("orden", false).lista().await?;
    let productos: Vec<Value> = app.db.tabla("productos").eq("empresa_id", &eid).orden("orden", false).limite(1000).lista().await?;
    let tienda = app.db.tabla("integraciones").eq("empresa_id", &eid).en("tipo", &["tiendanube".into(), "shopify".into(), "woocommerce".into()]).contar().await? > 0;
    let s_ = |v: &Value, k: &str| match &v[k] { Value::String(x) => x.clone(), Value::Null => String::new(), o => o.to_string() };

    let form = |p: Option<&Value>| {
        html! {
            form class="tarjeta pila" method="post" action={ "/e/" (eid) "/catalogo/productos" } enctype="multipart/form-data" hx-boost="false" style="margin:0" {
                @if let Some(p) = p { input type="hidden" name="id" value=(s_(p, "id")); }
                div class="fila" style="align-items:flex-start" {
                    @if let Some(img) = p.and_then(|p| p["imagen_url"].as_str()).filter(|u| !u.is_empty()) {
                        img src=(img) alt="" width="72" height="72" style="object-fit:cover;border-radius:8px";
                    }
                    div class="columnas tres" style="flex:1" {
                        label { "Nombre" input name="nombre" value=(p.map(|p| s_(p, "nombre")).unwrap_or_default()) required; }
                        label { "Precio (" (empresa.moneda) ")" input type="number" step="0.01" name="precio" value=(p.map(|p| s_(p, "precio")).unwrap_or_default()); }
                        label { "Categoría" select name="categoria_id" { option value="" { "—" } @for c in &categorias { option value=(s_(c, "id")) selected[p.is_some_and(|p| p["categoria_id"] == c["id"])] { (s_(c, "nombre")) } } } }
                        label { "Stock (vacío = sin control)" input type="number" name="stock" value=(p.map(|p| s_(p, "stock")).unwrap_or_default()); }
                        label { "Foto" input type="file" name="imagen" accept="image/*"; }
                        label { "SKU" input name="sku" value=(p.map(|p| s_(p, "sku")).unwrap_or_default()); }
                    }
                }
                label { "Descripción" input name="descripcion" value=(p.map(|p| s_(p, "descripcion")).unwrap_or_default()); }
                div class="fila" {
                    label class="check" { input type="checkbox" name="disponible" checked[p.is_none_or(|p| p["disponible"].as_bool().unwrap_or(true))]; span { "Disponible" } }
                    @if let Some(o) = p.and_then(|p| p["origen"].as_str()).filter(|o| *o != "panel") { (ui::chip(o, "info")) }
                    button class="btn chico primario" { @if p.is_some() { "Guardar" } @else { "Agregar producto" } }
                    @if let Some(p) = p {
                        button type="button" class="btn chico peligro" hx-post={ "/e/" (eid) "/catalogo/productos/" (s_(p, "id")) "/borrar" } hx-confirm="¿Borrar producto?" { "Borrar" }
                    }
                }
            }
        }
    };

    Ok(ui::pagina(
        &s,
        Some(&eid),
        "catalogo",
        "Catálogo",
        html! {
            p class="ayuda" { "El bot consulta este catálogo para informar precios y stock, mandar fotos y tomar pedidos (activalo en el bot → Herramientas)." }
            @if tienda {
                form hx-post={ "/e/" (eid) "/catalogo/importar" } hx-target="#avisos" class="fila" style="margin-bottom:12px" {
                    button class="btn" { "↻ Importar productos de la tienda online" }
                    span class="ayuda" { "Reemplaza los productos importados antes; los cargados a mano no se tocan." }
                }
            }
            details class="bloque" {
                summary { "Categorías" }
                div class="cuerpo" {
                    div class="fila" { @for c in &categorias {
                        span class="chip" { (s_(c, "nombre")) " "
                            button class="btn-icono" style="font-size:.8rem" hx-post={ "/e/" (eid) "/catalogo/categorias/" (s_(c, "id")) "/borrar" } hx-confirm="¿Borrar categoría?" { "✕" } }
                    } }
                    form method="post" action={ "/e/" (eid) "/catalogo/categorias" } class="fila" {
                        input name="nombre" placeholder="Nueva categoría" required style="flex:1";
                        button class="btn chico" { "Agregar" }
                    }
                }
            }
            details class="bloque" open {
                summary { "Nuevo producto" }
                div class="cuerpo" { (form(None)) }
            }
            h2 { "Productos (" (productos.len()) ")" }
            div class="pila" { @for p in &productos { (form(Some(p))) } }
        },
    ))
}

async fn guardar_producto(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, mut mp: Multipart) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let mut f: HashMap<String, String> = HashMap::new();
    let mut imagen: Option<(Vec<u8>, String)> = None;
    while let Some(campo) = mp.next_field().await.map_err(|e| AppError::invalido(e.to_string()))? {
        let nombre = campo.name().unwrap_or_default().to_string();
        if nombre == "imagen" {
            let mime = campo.content_type().unwrap_or("image/jpeg").to_string();
            let datos = campo.bytes().await.map_err(|e| AppError::invalido(e.to_string()))?;
            if !datos.is_empty() {
                if datos.len() > 5_000_000 {
                    return Err(AppError::invalido("La foto pesa más de 5 MB."));
                }
                imagen = Some((datos.to_vec(), mime));
            }
        } else {
            f.insert(nombre, campo.text().await.unwrap_or_default());
        }
    }
    let t = |k: &str| f.get(k).map(|v| v.trim().to_string()).unwrap_or_default();
    let mut datos = json!({
        "empresa_id": eid, "nombre": t("nombre"), "descripcion": t("descripcion"), "sku": t("sku"),
        "precio": t("precio").replace(',', ".").parse::<f64>().ok(), "stock": t("stock").parse::<i64>().ok(),
        "categoria_id": Some(t("categoria_id")).filter(|x| !x.is_empty()), "disponible": ui::marcado(&f.get("disponible").cloned())
    });
    if let Some((bytes, mime)) = imagen {
        let ext = if mime.contains("png") { "png" } else if mime.contains("webp") { "webp" } else { "jpg" };
        let ruta = format!("{eid}/productos/{}.{ext}", uuid::Uuid::new_v4());
        app.db.subir("publico", &ruta, &mime, bytes).await?;
        datos["imagen_url"] = json!(app.db.url_publica("publico", &ruta));
    }
    match t("id") {
        id if id.is_empty() => app.db.tabla("productos").insertar_varios(datos).await?,
        id => {
            app.db.tabla("productos").eq("id", &id).eq("empresa_id", &eid).actualizar(datos).await?;
        }
    }
    Ok(Redirect::to(&format!("/e/{eid}/catalogo")).into_response())
}

async fn guardar_categoria(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Form(f): Form<HashMap<String, String>>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let n = app.db.tabla("categorias").eq("empresa_id", &eid).contar().await?;
    app.db.tabla("categorias").insertar_varios(json!({ "empresa_id": eid, "nombre": f.get("nombre").map(|x| x.trim()).unwrap_or(""), "orden": n })).await?;
    Ok(Redirect::to(&format!("/e/{eid}/catalogo")).into_response())
}

async fn importar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>) -> Res<Html<String>> {
    exigir_admin(&s, &eid)?;
    let n = crate::externos::tiendas::importar(&app, &eid).await?;
    auditar(&app, &s, Some(&eid), "importar", "catalogo", "", json!({ "productos": n })).await;
    Ok(Html(ui::aviso_ok(&format!("Se importaron {n} productos. Recargá para verlos.")).into_string()))
}

async fn borrar(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, tabla, id)): Path<(String, String, String)>) -> Res<Response> {
    exigir_admin(&s, &eid)?;
    let tabla = match tabla.as_str() {
        x @ ("productos" | "categorias") => x,
        _ => return Err(AppError::no_encontrado()),
    };
    app.db.tabla(tabla).eq("id", &id).eq("empresa_id", &eid).borrar().await?;
    Ok(([("HX-Redirect", format!("/e/{eid}/catalogo"))], "").into_response())
}

// ---------- Pedidos ----------

#[derive(Deserialize, Default)]
struct Filtro {
    estado: Option<String>,
}

const ESTADOS: [(&str, &str); 6] = [("nuevo", "Nuevo"), ("confirmado", "Confirmado"), ("preparando", "Preparando"), ("enviado", "En camino"), ("entregado", "Entregado"), ("cancelado", "Cancelado")];

async fn pedidos(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path(eid): Path<String>, Query(f): Query<Filtro>) -> Res<Markup> {
    exigir_ver(&s, &eid)?;
    let empresa = motor::empresa(&app, &eid).await?;
    let mut q = app.db.tabla("pedidos").select("*,contactos(nombre,telefono),pedido_items(nombre,cantidad,precio_unitario),pagos(estado,link)").eq("empresa_id", &eid);
    match f.estado.as_deref() {
        Some(e) if !e.is_empty() => q = q.eq("estado", e),
        _ => q = q.en("estado", &["nuevo".into(), "confirmado".into(), "preparando".into(), "enviado".into()]),
    }
    let lista: Vec<Value> = q.orden("creado", true).limite(200).lista().await?;
    let puede = s.puede_operar(&eid);
    Ok(ui::pagina(
        &s,
        Some(&eid),
        "pedidos",
        "Pedidos",
        html! {
            div class="pestanas" {
                a href={ "/e/" (eid) "/pedidos" } class={ @if f.estado.as_deref().unwrap_or("").is_empty() { "activa" } } { "En curso" }
                @for (v, t) in ESTADOS { a href={ "/e/" (eid) "/pedidos?estado=" (v) } class={ @if f.estado.as_deref() == Some(v) { "activa" } } { (t) } }
            }
            @if lista.is_empty() { (ui::vacio("No hay pedidos acá.")) }
            div class="grilla" { @for p in &lista {
                @let id = p["id"].as_str().unwrap_or_default();
                div class="tarjeta" {
                    div class="fila entre" {
                        h2 style="margin:0" { "#" (p["numero"]) }
                        b { (ui::dinero(p["total"].as_f64().unwrap_or(0.0), &empresa.moneda)) }
                    }
                    p { (p["contactos"]["nombre"].as_str().or(p["contactos"]["telefono"].as_str()).unwrap_or("Cliente"))
                        " · " (ui::hace(p["creado"].as_str().and_then(|x| x.parse().ok()).unwrap_or_else(chrono::Utc::now), empresa.tz())) }
                    ul style="margin:0 0 8px;padding-left:18px" { @for it in p["pedido_items"].as_array().into_iter().flatten() {
                        li { (it["cantidad"]) " × " (it["nombre"].as_str().unwrap_or("")) }
                    } }
                    p { small {
                        @if p["entrega"] == "envio" { "🚚 Envío a " (p["direccion"].as_str().unwrap_or("(sin dirección)")) } @else { "🏪 Retira en el local" }
                        @if let Some(n) = p["notas"].as_str().filter(|n| !n.is_empty()) { br; "Notas: " (n) }
                        @if let Some(pe) = p["pagos"]["estado"].as_str() { br; "Pago online: " (pe) }
                    } }
                    div class="fila" {
                        @if puede {
                            form hx-post={ "/e/" (eid) "/pedidos/" (id) "/estado" } hx-trigger="change" hx-target="#avisos" {
                                select name="estado" style="width:auto" { @for (v, t) in ESTADOS { option value=(v) selected[p["estado"] == v] { (t) } } }
                            }
                        }
                        @if let Some(c) = p["conversacion_id"].as_str() { a class="btn chico" href={ "/e/" (eid) "/bandeja?c=" (c) } { "Chat" } }
                    }
                }
            } }
        },
    ))
}

async fn estado_pedido(State(app): State<Estado>, Extension(s): Extension<Sesion>, Path((eid, id)): Path<(String, String)>, Form(f): Form<HashMap<String, String>>) -> Res<Html<String>> {
    exigir_operar(&s, &eid)?;
    let estado = f.get("estado").map(String::as_str).filter(|e| ESTADOS.iter().any(|x| x.0 == *e)).ok_or_else(|| AppError::invalido("Estado inválido"))?;
    let p: Value = app.db.tabla("pedidos").eq("id", &id).eq("empresa_id", &eid).uno().await?.ok_or_else(AppError::no_encontrado)?;
    app.db.tabla("pedidos").eq("id", &id).actualizar(json!({ "estado": estado })).await?;
    // Aviso automático al cliente en los cambios relevantes.
    let aviso = match estado {
        "confirmado" => Some(format!("¡Tu pedido #{} fue confirmado! ✅", p["numero"])),
        "preparando" => Some(format!("Estamos preparando tu pedido #{} 👨‍🍳", p["numero"])),
        "enviado" => Some(format!("¡Tu pedido #{} está en camino! 🚚", p["numero"])),
        "entregado" => None,
        "cancelado" => Some(format!("Tu pedido #{} fue cancelado. Si tenés dudas, escribinos.", p["numero"])),
        _ => None,
    };
    let mut msg = "Pedido actualizado.".to_string();
    if let (Some(texto), Some(contacto)) = (aviso, p["contacto_id"].as_str()) {
        match motor::enviar_proactivo(&app, &eid, contacto, &texto, "pedido", vec![]).await {
            Ok(()) => msg.push_str(" Le avisamos al cliente."),
            Err(e) => msg.push_str(&format!(" No se pudo avisar al cliente: {e}")),
        }
    }
    auditar(&app, &s, Some(&eid), "estado", "pedido", &id, json!({ "estado": estado })).await;
    Ok(Html(ui::aviso_ok(&msg).into_string()))
}
