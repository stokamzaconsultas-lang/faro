//! Tiendas online: importar catálogo y consultar pedidos en Tiendanube, Shopify y WooCommerce.

use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

use crate::Estado;

struct Tienda {
    tipo: String,
    config: Value,
    token: String,
}

async fn tienda(app: &Estado, empresa: &str) -> Result<Tienda> {
    let i: Value = app
        .db
        .tabla("integraciones")
        .eq("empresa_id", empresa)
        .en("tipo", &["tiendanube".into(), "shopify".into(), "woocommerce".into()])
        .eq("activa", true)
        .uno()
        .await?
        .ok_or_else(|| anyhow!("no hay tienda online conectada"))?;
    let token = match i["secreto_id"].as_str() {
        Some(id) => app.db.leer_secreto(id).await?.unwrap_or_default(),
        None => String::new(),
    };
    Ok(Tienda { tipo: i["tipo"].as_str().unwrap_or_default().into(), config: i["config"].clone(), token })
}

fn cfg<'a>(t: &'a Tienda, k: &str) -> &'a str {
    t.config[k].as_str().unwrap_or_default().trim_end_matches('/')
}

async fn get(app: &Estado, t: &Tienda, ruta: &str) -> Result<Value> {
    let req = match t.tipo.as_str() {
        "tiendanube" => app
            .http
            .get(format!("https://api.tiendanube.com/v1/{}{ruta}", cfg(t, "tienda_id")))
            .header("Authentication", format!("bearer {}", t.token))
            .header("User-Agent", "Faro (soporte@faro.app)"),
        "shopify" => app.http.get(format!("https://{}/admin/api/2025-01{ruta}", cfg(t, "dominio"))).header("X-Shopify-Access-Token", &t.token),
        "woocommerce" => {
            let (ck, cs) = t.token.split_once(':').ok_or_else(|| anyhow!("WooCommerce: el secreto debe ser clave:secreto"))?;
            app.http.get(format!("{}/wp-json/wc/v3{ruta}", cfg(t, "url"))).basic_auth(ck, Some(cs))
        }
        otro => bail!("tienda {otro} no soportada"),
    };
    let res = req.send().await?;
    if !res.status().is_success() {
        bail!("{} respondió {}: {}", t.tipo, res.status(), res.text().await.unwrap_or_default().chars().take(200).collect::<String>());
    }
    Ok(res.json().await?)
}

/// Importa (o actualiza) los productos de la tienda al catálogo de Faro. Devuelve cuántos.
pub async fn importar(app: &Estado, empresa: &str) -> Result<usize> {
    let t = tienda(app, empresa).await?;
    let mut filas = Vec::new();
    match t.tipo.as_str() {
        "tiendanube" => {
            for p in get(app, &t, "/products?per_page=200").await?.as_array().into_iter().flatten() {
                let v = &p["variants"][0];
                let nombre = p["name"]["es"].as_str().or(p["name"].as_object().and_then(|o| o.values().next()).and_then(Value::as_str)).unwrap_or("Producto");
                filas.push(json!({
                    "empresa_id": empresa, "origen": "tiendanube", "externo_id": p["id"].to_string(), "nombre": nombre,
                    "descripcion": p["description"]["es"].as_str().map(limpiar_html), "precio": v["price"].as_str().and_then(|x| x.parse::<f64>().ok()),
                    "stock": v["stock"].as_i64(), "disponible": p["published"].as_bool().unwrap_or(true), "imagen_url": p["images"][0]["src"], "sku": v["sku"]
                }));
            }
        }
        "shopify" => {
            for p in get(app, &t, "/products.json?limit=250").await?["products"].as_array().into_iter().flatten() {
                let v = &p["variants"][0];
                filas.push(json!({
                    "empresa_id": empresa, "origen": "shopify", "externo_id": p["id"].to_string(), "nombre": p["title"],
                    "descripcion": p["body_html"].as_str().map(limpiar_html), "precio": v["price"].as_str().and_then(|x| x.parse::<f64>().ok()),
                    "stock": v["inventory_quantity"].as_i64(), "disponible": p["status"] == "active", "imagen_url": p["image"]["src"], "sku": v["sku"]
                }));
            }
        }
        _ => {
            for p in get(app, &t, "/products?per_page=100").await?.as_array().into_iter().flatten() {
                filas.push(json!({
                    "empresa_id": empresa, "origen": "woocommerce", "externo_id": p["id"].to_string(), "nombre": p["name"],
                    "descripcion": p["short_description"].as_str().map(limpiar_html), "precio": p["price"].as_str().and_then(|x| x.parse::<f64>().ok()),
                    "stock": p["stock_quantity"].as_i64(), "disponible": p["stock_status"] != "outofstock", "imagen_url": p["images"][0]["src"], "sku": p["sku"]
                }));
            }
        }
    }
    let n = filas.len();
    // Reemplazo completo de lo importado de esta tienda (los productos cargados a mano no se tocan).
    app.db.tabla("productos").eq("empresa_id", empresa).eq("origen", &t.tipo).borrar().await?;
    for lote in filas.chunks(100) {
        app.db.tabla("productos").insertar_varios(Value::Array(lote.to_vec())).await?;
    }
    Ok(n)
}

/// Estado de un pedido de la tienda, para que el bot se lo cuente al cliente.
pub async fn estado_pedido(app: &Estado, empresa: &str, numero: &str) -> Result<String> {
    let t = tienda(app, empresa).await?;
    let numero: String = numero.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let v = match t.tipo.as_str() {
        "tiendanube" => {
            let r = get(app, &t, &format!("/orders?q={numero}")).await?;
            let o = r.as_array().and_then(|a| a.first()).cloned().ok_or_else(|| anyhow!("no se encontró el pedido {numero}"))?;
            json!({ "numero": o["number"], "estado": o["status"], "pago": o["payment_status"], "envio": o["shipping_status"], "seguimiento": o["shipping_tracking_number"], "total": o["total"] })
        }
        "shopify" => {
            let r = get(app, &t, &format!("/orders.json?name=%23{numero}&status=any")).await?;
            let o = r["orders"].as_array().and_then(|a| a.first()).cloned().ok_or_else(|| anyhow!("no se encontró el pedido {numero}"))?;
            json!({ "numero": o["name"], "pago": o["financial_status"], "envio": o["fulfillment_status"], "seguimiento": o["fulfillments"][0]["tracking_url"], "total": o["total_price"] })
        }
        _ => {
            let o = get(app, &t, &format!("/orders/{numero}")).await?;
            json!({ "numero": o["number"], "estado": o["status"], "total": o["total"] })
        }
    };
    Ok(v.to_string())
}

fn limpiar_html(s: &str) -> String {
    let mut out = String::new();
    let mut dentro = false;
    for c in s.chars() {
        match c {
            '<' => dentro = true,
            '>' => dentro = false,
            _ if !dentro => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(600).collect()
}
