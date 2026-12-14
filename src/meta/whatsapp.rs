//! WhatsApp Cloud API.

use anyhow::{Result, anyhow, bail};
use reqwest::multipart::{Form, Part};
use serde_json::{Value, json};

use super::{Comentario, Entrante, EstadoMensaje};
use crate::Estado;

pub fn parsear(v: &Value) -> (Vec<Entrante>, Vec<Comentario>, Vec<EstadoMensaje>) {
    let mut entrantes = Vec::new();
    let mut estados = Vec::new();
    for cambio in v["entry"].as_array().into_iter().flatten().flat_map(|e| e["changes"].as_array().into_iter().flatten()) {
        let val = &cambio["value"];
        let canal = val["metadata"]["phone_number_id"].as_str().unwrap_or_default().to_string();
        let nombre = val["contacts"][0]["profile"]["name"].as_str().map(str::to_string);
        for m in val["messages"].as_array().into_iter().flatten() {
            let tipo = m["type"].as_str().unwrap_or("text");
            let mut e = Entrante {
                canal_tipo: "whatsapp".into(),
                canal_externo: canal.clone(),
                contacto_externo: m["from"].as_str().unwrap_or_default().to_string(),
                nombre: nombre.clone(),
                telefono: m["from"].as_str().map(|t| format!("+{t}")),
                meta_id: m["id"].as_str().unwrap_or_default().to_string(),
                tipo: "texto".into(),
                ..Default::default()
            };
            match tipo {
                "text" => e.texto = m["text"]["body"].as_str().map(str::to_string),
                "image" | "audio" | "video" | "document" | "sticker" => {
                    let x = &m[tipo];
                    e.tipo = match tipo {
                        "image" => "imagen",
                        "document" => "documento",
                        "sticker" => "sticker",
                        "video" => "video",
                        _ => "audio",
                    }
                    .into();
                    e.texto = x["caption"].as_str().map(str::to_string);
                    e.media = Some(json!({ "meta_id": x["id"], "mime": x["mime_type"], "nombre": x["filename"] }));
                }
                "location" => {
                    let l = &m["location"];
                    e.tipo = "ubicacion".into();
                    e.texto = Some(format!(
                        "[Ubicación compartida: {} {} ({}, {})]",
                        l["name"].as_str().unwrap_or_default(),
                        l["address"].as_str().unwrap_or_default(),
                        l["latitude"],
                        l["longitude"]
                    ));
                    e.datos = Some(l.clone());
                }
                "interactive" => {
                    let i = &m["interactive"];
                    let r = if i["type"] == "list_reply" { &i["list_reply"] } else { &i["button_reply"] };
                    e.tipo = "interactivo".into();
                    e.texto = r["title"].as_str().map(str::to_string);
                    e.datos = Some(r.clone());
                }
                "button" => {
                    e.tipo = "interactivo".into();
                    e.texto = m["button"]["text"].as_str().map(str::to_string);
                    e.datos = Some(m["button"].clone());
                }
                "reaction" => continue,
                "contacts" => {
                    e.texto = Some(format!("[Contacto compartido: {}]", m["contacts"][0]["name"]["formatted_name"].as_str().unwrap_or_default()));
                }
                otro => e.texto = Some(format!("[Mensaje de tipo {otro} no soportado]")),
            }
            entrantes.push(e);
        }
        for s in val["statuses"].as_array().into_iter().flatten() {
            estados.push(EstadoMensaje {
                meta_id: s["id"].as_str().unwrap_or_default().to_string(),
                estado: s["status"].as_str().unwrap_or_default().to_string(),
                error: s["errors"][0]["title"].as_str().map(|t| format!("{t}: {}", s["errors"][0]["error_data"]["details"].as_str().unwrap_or_default())),
            });
        }
    }
    (entrantes, vec![], estados)
}

pub struct Cliente<'a> {
    pub app: &'a Estado,
    pub phone_id: &'a str,
    pub token: String,
}

impl Cliente<'_> {
    fn url(&self, ruta: &str) -> String {
        format!("https://graph.facebook.com/{}/{}{}", self.app.cfg.graph_version, self.phone_id, ruta)
    }

    async fn post(&self, cuerpo: Value) -> Result<Option<String>> {
        let res = self.app.http.post(self.url("/messages")).bearer_auth(&self.token).json(&cuerpo).send().await?;
        let estado = res.status();
        let v: Value = res.json().await.unwrap_or(Value::Null);
        if !estado.is_success() {
            bail!("WhatsApp {estado}: {}", v["error"]["message"].as_str().unwrap_or("error"));
        }
        Ok(v["messages"][0]["id"].as_str().map(str::to_string))
    }

    fn base(para: &str) -> Value {
        json!({ "messaging_product": "whatsapp", "recipient_type": "individual", "to": para })
    }

    pub async fn texto(&self, para: &str, texto: &str) -> Result<Option<String>> {
        let mut c = Self::base(para);
        c["type"] = json!("text");
        c["text"] = json!({ "preview_url": true, "body": texto });
        self.post(c).await
    }

    pub async fn opciones(&self, para: &str, texto: &str, opciones: &[String]) -> Result<Option<String>> {
        let mut c = Self::base(para);
        c["type"] = json!("interactive");
        let cuerpo = json!({ "text": texto.chars().take(1024).collect::<String>() });
        c["interactive"] = if opciones.len() <= 3 && opciones.iter().all(|o| o.chars().count() <= 20) {
            json!({
                "type": "button", "body": cuerpo,
                "action": { "buttons": opciones.iter().enumerate().map(|(i, o)| json!({ "type": "reply", "reply": { "id": format!("op_{i}"), "title": o } })).collect::<Vec<_>>() }
            })
        } else {
            json!({
                "type": "list", "body": cuerpo,
                "action": { "button": "Ver opciones", "sections": [{ "title": "Opciones", "rows": opciones.iter().take(10).enumerate().map(|(i, o)| json!({ "id": format!("op_{i}"), "title": o.chars().take(24).collect::<String>() })).collect::<Vec<_>>() }] }
            })
        };
        self.post(c).await
    }

    pub async fn imagen(&self, para: &str, url: &str, texto: Option<&str>) -> Result<Option<String>> {
        let mut c = Self::base(para);
        c["type"] = json!("image");
        c["image"] = json!({ "link": url, "caption": texto });
        self.post(c).await
    }

    pub async fn documento(&self, para: &str, url: &str, nombre: &str) -> Result<Option<String>> {
        let mut c = Self::base(para);
        c["type"] = json!("document");
        c["document"] = json!({ "link": url, "filename": nombre });
        self.post(c).await
    }

    pub async fn ubicacion(&self, para: &str, nombre: &str, direccion: &str, lat: f64, lng: f64) -> Result<Option<String>> {
        let mut c = Self::base(para);
        c["type"] = json!("location");
        c["location"] = json!({ "latitude": lat, "longitude": lng, "name": nombre, "address": direccion });
        self.post(c).await
    }

    pub async fn audio(&self, para: &str, mp3: Vec<u8>) -> Result<Option<String>> {
        let parte = Part::bytes(mp3).file_name("respuesta.mp3").mime_str("audio/mpeg")?;
        let form = Form::new().text("messaging_product", "whatsapp").text("type", "audio/mpeg").part("file", parte);
        let res = self.app.http.post(self.url("/media")).bearer_auth(&self.token).multipart(form).send().await?;
        let v: Value = res.json().await?;
        let id = v["id"].as_str().ok_or_else(|| anyhow!("no se pudo subir el audio: {v}"))?;
        let mut c = Self::base(para);
        c["type"] = json!("audio");
        c["audio"] = json!({ "id": id });
        self.post(c).await
    }

    /// Envía una plantilla aprobada. `variables` completa los {{1}}, {{2}}... del cuerpo.
    pub async fn plantilla(&self, para: &str, nombre: &str, idioma: &str, variables: &[String]) -> Result<Option<String>> {
        let mut c = Self::base(para);
        c["type"] = json!("template");
        let mut t = json!({ "name": nombre, "language": { "code": idioma } });
        if !variables.is_empty() {
            t["components"] = json!([{ "type": "body", "parameters": variables.iter().map(|v| json!({ "type": "text", "text": v })).collect::<Vec<_>>() }]);
        }
        c["template"] = t;
        self.post(c).await
    }

    /// Marca como leído y muestra "escribiendo..." (dura hasta 25 s o hasta responder).
    pub async fn leido_escribiendo(&self, mensaje_id: &str, escribiendo: bool) -> Result<()> {
        let mut c = json!({ "messaging_product": "whatsapp", "status": "read", "message_id": mensaje_id });
        if escribiendo {
            c["typing_indicator"] = json!({ "type": "text" });
        }
        self.app.http.post(self.url("/messages")).bearer_auth(&self.token).json(&c).send().await?;
        Ok(())
    }

    /// Descarga un archivo recibido. Devuelve (bytes, mime).
    pub async fn bajar_media(&self, media_id: &str) -> Result<(Vec<u8>, String)> {
        let info: Value = self
            .app
            .http
            .get(format!("https://graph.facebook.com/{}/{media_id}", self.app.cfg.graph_version))
            .bearer_auth(&self.token)
            .send()
            .await?
            .json()
            .await?;
        let url = info["url"].as_str().ok_or_else(|| anyhow!("media sin url: {info}"))?;
        let datos = self.app.http.get(url).bearer_auth(&self.token).send().await?.bytes().await?.to_vec();
        Ok((datos, info["mime_type"].as_str().unwrap_or("application/octet-stream").to_string()))
    }
}

/// Plantillas aprobadas de una cuenta de WhatsApp Business.
pub async fn plantillas(app: &Estado, waba_id: &str, token: &str) -> Result<Vec<Value>> {
    let v: Value = app
        .http
        .get(format!("https://graph.facebook.com/{}/{waba_id}/message_templates?limit=200", app.cfg.graph_version))
        .bearer_auth(token)
        .send()
        .await?
        .json()
        .await?;
    if let Some(e) = v.get("error") {
        bail!("Meta: {}", e["message"].as_str().unwrap_or("error"));
    }
    Ok(v["data"].as_array().cloned().unwrap_or_default())
}
