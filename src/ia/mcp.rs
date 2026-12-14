//! Cliente MCP mínimo sobre "Streamable HTTP": initialize, tools/list y tools/call.

use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

use crate::Estado;

const VERSION_PROTOCOLO: &str = "2025-06-18";

struct Sesion {
    id: Option<String>,
}

async fn rpc(app: &Estado, url: &str, token: Option<&str>, sesion: &Sesion, metodo: &str, params: Value, id: u64) -> Result<Value> {
    let mut req = app
        .http
        .post(url)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", VERSION_PROTOCOLO)
        .json(&json!({ "jsonrpc": "2.0", "id": id, "method": metodo, "params": params }))
        .timeout(std::time::Duration::from_secs(30));
    if let Some(t) = token {
        req = req.bearer_auth(t);
    }
    if let Some(s) = &sesion.id {
        req = req.header("Mcp-Session-Id", s);
    }
    let res = req.send().await?;
    let estado = res.status();
    let es_sse = res.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|c| c.contains("text/event-stream"));
    let sesion_nueva = res.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()).map(str::to_string);
    let cuerpo = res.text().await?;
    if !estado.is_success() {
        bail!("MCP {estado}: {}", cuerpo.chars().take(300).collect::<String>());
    }
    let v: Value = if es_sse {
        // Tomamos el último evento "data:" que traiga la respuesta a nuestro id.
        cuerpo
            .lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .filter_map(|d| serde_json::from_str::<Value>(d.trim()).ok())
            .filter(|v| v["id"] == json!(id))
            .last()
            .ok_or_else(|| anyhow!("MCP: respuesta SSE sin datos"))?
    } else {
        serde_json::from_str(&cuerpo)?
    };
    if let Some(e) = v.get("error") {
        bail!("MCP error: {}", e["message"].as_str().unwrap_or("desconocido"));
    }
    let mut r = v["result"].clone();
    if let Some(s) = sesion_nueva {
        r["__sesion"] = json!(s);
    }
    Ok(r)
}

async fn iniciar(app: &Estado, url: &str, token: Option<&str>) -> Result<Sesion> {
    let mut s = Sesion { id: None };
    let r = rpc(
        app,
        url,
        token,
        &s,
        "initialize",
        json!({ "protocolVersion": VERSION_PROTOCOLO, "capabilities": {}, "clientInfo": { "name": "faro", "version": "1.0" } }),
        1,
    )
    .await?;
    s.id = r["__sesion"].as_str().map(str::to_string);
    // Notificación sin respuesta esperada.
    let mut req = app.http.post(url).header("Accept", "application/json, text/event-stream").json(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    if let Some(t) = token {
        req = req.bearer_auth(t);
    }
    if let Some(id) = &s.id {
        req = req.header("Mcp-Session-Id", id);
    }
    let _ = req.send().await;
    Ok(s)
}

/// Lista las herramientas del servidor (para cachearlas en el conector).
pub async fn listar(app: &Estado, url: &str, token: Option<&str>) -> Result<Value> {
    let s = iniciar(app, url, token).await?;
    let r = rpc(app, url, token, &s, "tools/list", json!({}), 2).await?;
    Ok(r["tools"].clone())
}

/// Llama a una herramienta y devuelve su texto.
pub async fn llamar(app: &Estado, url: &str, token: Option<&str>, herramienta: &str, args: &Value) -> Result<String> {
    let s = iniciar(app, url, token).await?;
    let r = rpc(app, url, token, &s, "tools/call", json!({ "name": herramienta, "arguments": args }), 3).await?;
    let texto: String = r["content"]
        .as_array()
        .map(|c| c.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"))
        .unwrap_or_else(|| r.to_string());
    if r["isError"].as_bool().unwrap_or(false) {
        bail!("{texto}");
    }
    Ok(texto.chars().take(8000).collect())
}
