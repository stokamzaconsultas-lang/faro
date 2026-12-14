//! Cliente HTTP de la Messages API de Claude (no hay SDK oficial para Rust).

use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

use crate::Estado;

pub const HAIKU: &str = "claude-haiku-5-5";
pub const SONNET: &str = "claude-sonnet-5-5";
pub const OPUS: &str = "claude-opus-5-5";

pub const MODELOS: &[(&str, &str)] = &[
    (HAIKU, "Haiku 5.5 — rápido y económico"),
    (SONNET, "Sonnet 5.5 — más criterio"),
    (OPUS, "Opus 5.5 — máxima calidad"),
];

/// Precios en USD por millón de tokens: (entrada, salida, lectura de caché, escritura de caché 5 min).
fn precios(modelo: &str) -> (f64, f64, f64, f64) {
    match modelo {
        OPUS => (4.0, 20.0, 0.20, 5.0),
        SONNET => (2.0, 10.0, 0.20, 2.5),
        _ => (0.10, 0.50, 0.01, 0.125),
    }
}

#[derive(Debug, Default, Clone)]
pub struct Uso {
    pub entrada: u64,
    pub salida: u64,
    pub cache_lectura: u64,
    pub cache_escritura: u64,
    pub costo: f64,
}

impl Uso {
    pub fn sumar(&mut self, o: &Uso) {
        self.entrada += o.entrada;
        self.salida += o.salida;
        self.cache_lectura += o.cache_lectura;
        self.cache_escritura += o.cache_escritura;
        self.costo += o.costo;
    }
    pub fn json(&self) -> Value {
        json!({ "entrada": self.entrada, "salida": self.salida, "cache_lectura": self.cache_lectura, "cache_escritura": self.cache_escritura })
    }
}

fn calcular_uso(modelo: &str, u: &Value) -> Uso {
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    let (pe, ps, pl, pw) = precios(modelo);
    let uso = Uso {
        entrada: n("input_tokens"),
        salida: n("output_tokens"),
        cache_lectura: n("cache_read_input_tokens"),
        cache_escritura: n("cache_creation_input_tokens"),
        costo: 0.0,
    };
    let costo = (uso.entrada as f64 * pe + uso.salida as f64 * ps + uso.cache_lectura as f64 * pl + uso.cache_escritura as f64 * pw) / 1e6;
    Uso { costo, ..uso }
}

/// Llama a /v1/messages con reintentos ante 429/5xx. Devuelve la respuesta y el uso.
pub async fn mensaje(app: &Estado, mut cuerpo: Value) -> Result<(Value, Uso)> {
    let clave = app.cfg.anthropic_api_key.as_deref().ok_or_else(|| anyhow!("falta ANTHROPIC_API_KEY"))?;
    let modelo = cuerpo["model"].as_str().unwrap_or(HAIKU).to_string();

    let mut req_base = app
        .http
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", clave)
        .header("anthropic-version", "2023-06-01")
        .timeout(Duration::from_secs(120));
    // En Sonnet y Opus, si un clasificador de seguridad rechaza, la API reintenta sola con otro modelo.
    if modelo == SONNET || modelo == OPUS {
        req_base = req_base.header("anthropic-beta", "server-side-fallback-2026-07-01");
        cuerpo["fallbacks"] = json!("default");
    }

    let mut espera = Duration::from_millis(800);
    for intento in 0..4 {
        let req = req_base.try_clone().ok_or_else(|| anyhow!("request no clonable"))?;
        let res = req.json(&cuerpo).send().await;
        match res {
            Ok(r) => {
                let estado = r.status();
                if estado.is_success() {
                    let v: Value = r.json().await?;
                    let uso = calcular_uso(v["model"].as_str().unwrap_or(&modelo), &v["usage"]);
                    return Ok((v, uso));
                }
                let texto = r.text().await.unwrap_or_default();
                let reintentable = estado.as_u16() == 429 || estado.as_u16() == 529 || estado.is_server_error();
                if !reintentable || intento == 3 {
                    bail!("Claude {estado}: {texto}");
                }
            }
            Err(e) if intento == 3 => return Err(e.into()),
            Err(_) => {}
        }
        tokio::time::sleep(espera).await;
        espera *= 2;
    }
    bail!("Claude no respondió")
}

/// Llamada simple de texto (resúmenes, clasificaciones, sugerencias). Registra el uso.
pub async fn texto(app: &Estado, empresa: &str, bot: Option<&str>, modelo: &str, sistema: &str, usuario: &str, max_tokens: u32) -> Result<String> {
    let cuerpo = json!({
        "model": modelo,
        "max_tokens": max_tokens,
        "system": sistema,
        "output_config": { "effort": "low" },
        "messages": [{ "role": "user", "content": usuario }]
    });
    let (v, uso) = mensaje(app, cuerpo).await?;
    super::registrar_uso(app, empresa, bot, "anthropic", modelo, uso.json(), uso.costo).await;
    Ok(texto_de(&v))
}

/// Concatena los bloques de texto de una respuesta.
pub fn texto_de(v: &Value) -> String {
    v["content"]
        .as_array()
        .map(|bloques| {
            bloques
                .iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n\n")
        })
        .unwrap_or_default()
        .trim()
        .to_string()
}
