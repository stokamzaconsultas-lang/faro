//! Voz: transcripción de audios (Groq Whisper) y respuestas en audio (ElevenLabs).

use anyhow::{Result, anyhow, bail};
use reqwest::multipart::{Form, Part};
use serde_json::{Value, json};

use crate::Estado;

/// Transcribe un audio. Devuelve (texto, segundos estimados).
pub async fn transcribir(app: &Estado, datos: Vec<u8>, mime: &str) -> Result<(String, f64)> {
    let clave = app.cfg.groq_api_key.as_deref().ok_or_else(|| anyhow!("falta GROQ_API_KEY"))?;
    let ext = match mime.split(';').next().unwrap_or_default() {
        "audio/mpeg" => "mp3",
        "audio/mp4" | "audio/aac" => "m4a",
        "audio/wav" => "wav",
        "audio/webm" => "webm",
        _ => "ogg",
    };
    let parte = Part::bytes(datos).file_name(format!("audio.{ext}")).mime_str(mime.split(';').next().unwrap_or("audio/ogg"))?;
    let form = Form::new().part("file", parte).text("model", "whisper-large-v3-turbo").text("response_format", "verbose_json");
    let res = app
        .http
        .post("https://api.groq.com/openai/v1/audio/transcriptions")
        .bearer_auth(clave)
        .multipart(form)
        .send()
        .await?;
    if !res.status().is_success() {
        bail!("Groq {}: {}", res.status(), res.text().await.unwrap_or_default());
    }
    let v: Value = res.json().await?;
    Ok((v["text"].as_str().unwrap_or_default().trim().to_string(), v["duration"].as_f64().unwrap_or(0.0)))
}

/// Costo de Groq Whisper turbo: USD 0.04 por hora (mínimo facturable 10 s).
pub fn costo_transcripcion(segundos: f64) -> f64 {
    segundos.max(10.0) / 3600.0 * 0.04
}

/// Convierte texto a audio MP3 con la voz indicada.
pub async fn sintetizar(app: &Estado, texto: &str, voz_id: &str) -> Result<Vec<u8>> {
    let clave = app.cfg.elevenlabs_api_key.as_deref().ok_or_else(|| anyhow!("falta ELEVENLABS_API_KEY"))?;
    let res = app
        .http
        .post(format!("https://api.elevenlabs.io/v1/text-to-speech/{voz_id}?output_format=mp3_44100_64"))
        .header("xi-api-key", clave)
        .json(&json!({ "text": texto, "model_id": "eleven_multilingual_v2" }))
        .send()
        .await?;
    if !res.status().is_success() {
        bail!("ElevenLabs {}: {}", res.status(), res.text().await.unwrap_or_default());
    }
    Ok(res.bytes().await?.to_vec())
}

/// Voces disponibles en la cuenta de ElevenLabs (id, nombre).
pub async fn voces(app: &Estado) -> Result<Vec<(String, String)>> {
    let clave = app.cfg.elevenlabs_api_key.as_deref().ok_or_else(|| anyhow!("falta ELEVENLABS_API_KEY"))?;
    let v: Value = app.http.get("https://api.elevenlabs.io/v1/voices").header("xi-api-key", clave).send().await?.json().await?;
    Ok(v["voices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| Some((x["voice_id"].as_str()?.to_string(), x["name"].as_str()?.to_string())))
        .collect())
}
