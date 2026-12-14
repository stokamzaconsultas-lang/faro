//! Avisos al equipo (panel, email, WhatsApp) y eventos hacia sistemas externos (webhooks, Google Sheets).

use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;

use crate::Estado;
use crate::modelos::Empresa;

/// Avisa al equipo de una empresa por todos los medios configurados.
pub async fn equipo(app: &Estado, empresa: &Empresa, titulo: &str, cuerpo: &str, link: &str) {
    let _ = app
        .db
        .tabla("notificaciones")
        .insertar_varios(json!({ "empresa_id": empresa.id, "tipo": "aviso", "titulo": titulo, "cuerpo": cuerpo, "link": link }))
        .await;
    let url = app.url_publica().await.map(|u| format!("{u}{link}")).unwrap_or_else(|| link.to_string());

    if let Some(email) = empresa.notificar_email.as_deref().filter(|e| !e.is_empty()) {
        if let Err(e) = enviar_email(app, email, &format!("[Faro] {titulo}"), &format!("{cuerpo}\n\nAbrir: {url}")).await {
            eprintln!("[notificar email] {e:#}");
        }
    }
    if let Some(numero) = empresa.notificar_whatsapp.as_deref().filter(|n| !n.is_empty()) {
        if let Err(e) = whatsapp_encargado(app, empresa, numero, titulo, &format!("{cuerpo} — {url}")).await {
            eprintln!("[notificar whatsapp] {e:#}");
        }
    }
}

async fn enviar_email(app: &Estado, para: &str, asunto: &str, texto: &str) -> anyhow::Result<()> {
    let Some(clave) = app.cfg.resend_api_key.as_deref() else {
        return Ok(());
    };
    let res = app
        .http
        .post("https://api.resend.com/emails")
        .bearer_auth(clave)
        .json(&json!({ "from": app.cfg.email_remitente, "to": [para], "subject": asunto, "text": texto }))
        .send()
        .await?;
    if !res.status().is_success() {
        anyhow::bail!("Resend {}: {}", res.status(), res.text().await.unwrap_or_default());
    }
    Ok(())
}

/// Envía el aviso al WhatsApp del encargado usando la plantilla "aviso_encargado" del primer canal de WhatsApp.
async fn whatsapp_encargado(app: &Estado, empresa: &Empresa, numero: &str, titulo: &str, cuerpo: &str) -> anyhow::Result<()> {
    let plantilla: Option<Value> = app
        .db
        .tabla("plantillas_meta")
        .select("nombre,idioma,canal_id,componentes")
        .eq("empresa_id", &empresa.id)
        .eq("uso", "aviso_encargado")
        .uno()
        .await?;
    let Some(p) = plantilla else {
        return Ok(()); // sin plantilla asignada no se puede escribir fuera de la ventana de 24 h
    };
    let canal: crate::modelos::Canal = app
        .db
        .tabla("canales")
        .eq("id", p["canal_id"].as_str().unwrap_or_default())
        .uno()
        .await?
        .ok_or_else(|| anyhow::anyhow!("canal de la plantilla inexistente"))?;
    let token = crate::motor::token_canal(app, &canal).await?;
    let cliente = crate::meta::whatsapp::Cliente { app, phone_id: &canal.id_externo, token };
    let para: String = numero.chars().filter(char::is_ascii_digit).collect();
    let vars = crate::motor::ajustar_variables(&p["componentes"], vec![titulo.to_string(), cuerpo.chars().take(900).collect()]);
    cliente.plantilla(&para, p["nombre"].as_str().unwrap_or_default(), p["idioma"].as_str().unwrap_or("es_AR"), &vars).await?;
    Ok(())
}

/// Publica un evento de negocio a los webhooks salientes y a Google Sheets.
pub async fn evento(app: &Estado, empresa: &str, tipo: &str, datos: Value) {
    let cuerpo = json!({ "evento": tipo, "empresa_id": empresa, "fecha": chrono::Utc::now().to_rfc3339(), "datos": datos });
    let texto = cuerpo.to_string();

    let hooks: Vec<Value> = app.db.tabla("webhooks_salientes").eq("empresa_id", empresa).eq("activo", true).lista().await.unwrap_or_default();
    for h in hooks {
        let suscripto = h["eventos"].as_array().map(|e| e.iter().any(|x| x.as_str() == Some(tipo))).unwrap_or(false);
        let (Some(url), Some(secreto)) = (h["url"].as_str(), h["secreto"].as_str()) else { continue };
        if !suscripto {
            continue;
        }
        let mut mac = Hmac::<Sha256>::new_from_slice(secreto.as_bytes()).expect("hmac");
        mac.update(texto.as_bytes());
        let firma = hex::encode(mac.finalize().into_bytes());
        let r = app
            .http
            .post(url)
            .header("content-type", "application/json")
            .header("x-faro-evento", tipo)
            .header("x-faro-firma", format!("sha256={firma}"))
            .body(texto.clone())
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await;
        if let Err(e) = r {
            eprintln!("[webhook saliente] {url}: {e}");
        }
    }

    // Google Sheets: una Web App de Apps Script que recibe el JSON y agrega una fila.
    let sheets: Option<Value> = app.db.tabla("integraciones").eq("empresa_id", empresa).eq("tipo", "sheets").eq("activa", true).uno().await.ok().flatten();
    if let Some(url) = sheets.as_ref().and_then(|s| s["config"]["url"].as_str()) {
        let r = app.http.post(url).json(&cuerpo).timeout(std::time::Duration::from_secs(15)).send().await;
        if let Err(e) = r {
            eprintln!("[sheets] {e}");
        }
    }
}
