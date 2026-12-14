//! Instagram (API con inicio de sesión de Instagram) y Messenger: misma forma de mensajes.

use anyhow::{Result, bail};
use serde_json::{Value, json};

use super::{Comentario, Entrante, EstadoMensaje};
use crate::Estado;

pub fn parsear(v: &Value, tipo: &str) -> (Vec<Entrante>, Vec<Comentario>, Vec<EstadoMensaje>) {
    let mut entrantes = Vec::new();
    let mut comentarios = Vec::new();
    for entrada in v["entry"].as_array().into_iter().flatten() {
        let cuenta = entrada["id"].as_str().unwrap_or_default().to_string();
        for ev in entrada["messaging"].as_array().into_iter().flatten() {
            let m = &ev["message"];
            let eco = m["is_echo"].as_bool().unwrap_or(false);
            // En un eco el "sender" es el negocio; el cliente es el "recipient".
            let cliente = if eco { &ev["recipient"]["id"] } else { &ev["sender"]["id"] };
            let mut e = Entrante {
                canal_tipo: tipo.into(),
                canal_externo: cuenta.clone(),
                contacto_externo: cliente.as_str().unwrap_or_default().to_string(),
                meta_id: m["mid"].as_str().or(ev["postback"]["mid"].as_str()).unwrap_or_default().to_string(),
                tipo: "texto".into(),
                eco,
                ..Default::default()
            };
            if e.meta_id.is_empty() || e.contacto_externo.is_empty() {
                continue; // lecturas, reacciones y otros eventos sin mensaje
            }
            if let Some(p) = ev["postback"].as_object() {
                e.tipo = "interactivo".into();
                e.texto = p.get("title").and_then(Value::as_str).map(str::to_string);
            } else if let Some(t) = m["text"].as_str() {
                e.texto = Some(t.to_string());
                if !m["quick_reply"].is_null() {
                    e.tipo = "interactivo".into();
                    e.datos = Some(m["quick_reply"].clone());
                }
                if let Some(h) = m["reply_to"]["story"].as_object() {
                    e.texto = Some(format!("[Respondió a tu historia] {t}"));
                    e.datos = Some(json!({ "historia": h }));
                }
            }
            if let Some(adj) = m["attachments"].as_array().and_then(|a| a.first()) {
                let url = adj["payload"]["url"].clone();
                match adj["type"].as_str().unwrap_or_default() {
                    "image" => {
                        e.tipo = "imagen".into();
                        e.media = Some(json!({ "url": url, "mime": "image/jpeg" }));
                    }
                    "audio" => {
                        e.tipo = "audio".into();
                        e.media = Some(json!({ "url": url, "mime": "audio/mp4" }));
                    }
                    "video" | "ig_reel" | "reel" => {
                        e.tipo = "video".into();
                        e.texto = Some("[El cliente compartió un video]".into());
                        e.media = Some(json!({ "url": url, "mime": "video/mp4", "sin_descarga": true }));
                    }
                    "story_mention" => {
                        e.tipo = "mencion".into();
                        e.texto = Some("[El cliente te mencionó en su historia]".into());
                    }
                    "share" | "ig_post" => {
                        e.texto = Some("[El cliente compartió una publicación]".into());
                    }
                    "file" => {
                        e.tipo = "documento".into();
                        e.media = Some(json!({ "url": url, "mime": "application/pdf" }));
                    }
                    _ => {}
                }
            }
            entrantes.push(e);
        }
        for c in entrada["changes"].as_array().into_iter().flatten() {
            if c["field"] == "comments" || c["field"] == "live_comments" {
                let val = &c["value"];
                // Ignorar las respuestas que hace la propia cuenta.
                if val["from"]["id"].as_str() == Some(cuenta.as_str()) {
                    continue;
                }
                comentarios.push(Comentario {
                    canal_externo: cuenta.clone(),
                    comentario_id: val["id"].as_str().unwrap_or_default().to_string(),
                    autor_id: val["from"]["id"].as_str().unwrap_or_default().to_string(),
                    autor_usuario: val["from"]["username"].as_str().map(str::to_string),
                    texto: val["text"].as_str().unwrap_or_default().to_string(),
                });
            }
        }
    }
    (entrantes, comentarios, vec![])
}

pub struct Cliente<'a> {
    pub app: &'a Estado,
    /// "instagram" o "messenger"
    pub tipo: &'a str,
    pub cuenta_id: &'a str,
    pub token: String,
}

impl Cliente<'_> {
    fn base(&self) -> String {
        match self.tipo {
            "messenger" => format!("https://graph.facebook.com/{}", self.app.cfg.graph_version),
            _ => format!("https://graph.instagram.com/{}", self.app.cfg.graph_version),
        }
    }

    async fn post(&self, cuerpo: Value) -> Result<Option<String>> {
        let url = format!("{}/{}/messages", self.base(), if self.tipo == "messenger" { "me" } else { self.cuenta_id });
        let res = self.app.http.post(url).bearer_auth(&self.token).json(&cuerpo).send().await?;
        let estado = res.status();
        let v: Value = res.json().await.unwrap_or(Value::Null);
        if !estado.is_success() {
            bail!("{} {estado}: {}", self.tipo, v["error"]["message"].as_str().unwrap_or("error"));
        }
        Ok(v["message_id"].as_str().map(str::to_string))
    }

    pub async fn texto(&self, para: &str, texto: &str) -> Result<Option<String>> {
        // Instagram admite hasta 1000 caracteres por mensaje.
        let t: String = texto.chars().take(1000).collect();
        self.post(json!({ "recipient": { "id": para }, "message": { "text": t } })).await
    }

    pub async fn opciones(&self, para: &str, texto: &str, opciones: &[String]) -> Result<Option<String>> {
        let qr: Vec<Value> = opciones
            .iter()
            .take(13)
            .map(|o| json!({ "content_type": "text", "title": o.chars().take(20).collect::<String>(), "payload": o }))
            .collect();
        self.post(json!({ "recipient": { "id": para }, "message": { "text": texto, "quick_replies": qr } })).await
    }

    pub async fn adjunto(&self, para: &str, tipo: &str, url: &str) -> Result<Option<String>> {
        self.post(json!({ "recipient": { "id": para }, "message": { "attachment": { "type": tipo, "payload": { "url": url } } } })).await
    }

    pub async fn accion(&self, para: &str, accion: &str) -> Result<()> {
        self.post(json!({ "recipient": { "id": para }, "sender_action": accion })).await.map(|_| ())
    }

    /// Respuesta privada (DM) a un comentario.
    pub async fn respuesta_privada(&self, comentario_id: &str, texto: &str) -> Result<Option<String>> {
        self.post(json!({ "recipient": { "comment_id": comentario_id }, "message": { "text": texto } })).await
    }

    /// Respuesta pública a un comentario.
    pub async fn responder_comentario(&self, comentario_id: &str, texto: &str) -> Result<()> {
        let res = self
            .app
            .http
            .post(format!("{}/{comentario_id}/replies", self.base()))
            .bearer_auth(&self.token)
            .json(&json!({ "message": texto }))
            .send()
            .await?;
        if !res.status().is_success() {
            bail!("no se pudo responder el comentario: {}", res.text().await.unwrap_or_default());
        }
        Ok(())
    }

    /// Nombre de usuario de un contacto (para mostrar en la bandeja).
    pub async fn perfil(&self, usuario_id: &str) -> Option<String> {
        let campos = if self.tipo == "messenger" { "name" } else { "name,username" };
        let v: Value = self
            .app
            .http
            .get(format!("{}/{usuario_id}?fields={campos}", self.base()))
            .bearer_auth(&self.token)
            .send()
            .await
            .ok()?
            .json()
            .await
            .ok()?;
        v["name"].as_str().or(v["username"].as_str()).map(str::to_string)
    }
}
