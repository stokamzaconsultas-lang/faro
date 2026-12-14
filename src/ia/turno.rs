//! Un turno de respuesta del bot: Claude + bucle de herramientas.

use anyhow::Result;
use serde_json::{Value, json};

use super::claude::{self, Uso};
use super::{herramientas, prompt};
use crate::Estado;
use crate::modelos::{Bot, Canal, Contacto, Conversacion, Empresa};

/// Lo que el bot le manda al cliente.
#[derive(Clone, Debug)]
pub enum Salida {
    Texto(String),
    Opciones { texto: String, opciones: Vec<String> },
    Ubicacion { nombre: String, direccion: String, lat: f64, lng: f64 },
    Imagen { url: String, texto: Option<String> },
}

pub struct Contexto {
    pub app: Estado,
    pub empresa: Empresa,
    pub bot: Bot,
    pub conv: Conversacion,
    pub contacto: Contacto,
    pub canal: Option<Canal>,
    pub modelo: String,
    pub salidas: Vec<Salida>,
    pub derivado: Option<(String, String)>,
    pub uso: Uso,
    /// Herramientas externas (API propias y MCP) disponibles en este turno.
    pub externas: Vec<herramientas::Externa>,
}

impl Contexto {
    pub fn tipo_canal(&self) -> &str {
        self.canal.as_ref().map(|c| c.tipo.as_str()).unwrap_or("prueba")
    }
}

const MAX_VUELTAS: usize = 8;

/// Genera la respuesta para el historial dado (mensajes en formato de la API).
pub async fn responder(ctx: &mut Contexto, mut mensajes: Vec<Value>) -> Result<()> {
    ctx.externas = herramientas::cargar_externas(ctx).await;
    let tools = herramientas::definiciones(ctx).await;
    let sistema = json!([
        { "type": "text", "text": prompt::estable(&ctx.bot, &ctx.empresa), "cache_control": { "type": "ephemeral" } },
        { "type": "text", "text": prompt::contexto(&ctx.empresa, &ctx.contacto, ctx.tipo_canal()) }
    ]);

    for _ in 0..MAX_VUELTAS {
        let cuerpo = json!({
            "model": ctx.modelo,
            "max_tokens": 8000,
            "system": sistema,
            "tools": tools,
            "messages": mensajes,
            "output_config": { "effort": ctx.bot.esfuerzo },
            "cache_control": { "type": "ephemeral" }
        });
        let (v, uso) = claude::mensaje(&ctx.app, cuerpo).await?;
        ctx.uso.sumar(&uso);

        let stop = v["stop_reason"].as_str().unwrap_or_default().to_string();
        if stop == "refusal" {
            ctx.salidas.push(Salida::Texto(
                "Disculpá, con eso no te puedo ayudar por acá. Si querés, te comunico con una persona del equipo.".into(),
            ));
            break;
        }

        let texto = claude::texto_de(&v);
        if !texto.is_empty() {
            ctx.salidas.push(Salida::Texto(texto));
        }
        let contenido = v["content"].clone();
        mensajes.push(json!({ "role": "assistant", "content": contenido }));

        if stop != "tool_use" {
            break;
        }

        let mut resultados = Vec::new();
        for bloque in contenido.as_array().into_iter().flatten().filter(|b| b["type"] == "tool_use") {
            let nombre = bloque["name"].as_str().unwrap_or_default();
            let (salida, error) = match herramientas::ejecutar(ctx, nombre, &bloque["input"]).await {
                Ok(s) => (s, false),
                Err(e) => {
                    eprintln!("[herramienta {nombre}] {e:#}");
                    (format!("Error: {e}"), true)
                }
            };
            resultados.push(json!({
                "type": "tool_result",
                "tool_use_id": bloque["id"],
                "content": salida,
                "is_error": error
            }));
        }
        mensajes.push(json!({ "role": "user", "content": resultados }));
    }
    Ok(())
}

/// Bot de prueba para validar configuraciones (lo usan los tests).
pub fn bot_vacio(empresa: &str) -> Bot {
    serde_json::from_value(json!({
        "id": "prueba", "empresa_id": empresa, "nombre": "Prueba", "activo": true, "plantilla": "general",
        "nombre_asistente": "Asistente", "presentacion": "", "revela_ia": true,
        "estilo": {}, "idioma": "auto", "info_negocio": "", "instrucciones": "",
        "reglas": [], "temas_sensibles": [], "ejemplos": [], "mensaje_bienvenida": "",
        "herramientas": {}, "naturalidad": {}, "derivacion": {}, "audio": {}, "seguimiento": {}, "encuesta": {},
        "modelo": claude::HAIKU, "esfuerzo": "low", "tope_mensual_usd": null, "accion_tope": "modelo_barato", "version": 1
    }))
    .expect("bot de prueba")
}
