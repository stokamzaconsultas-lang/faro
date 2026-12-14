//! Sesiones del panel con Supabase Auth. Los tokens viven en cookies HttpOnly;
//! cada token se valida contra Supabase y el resultado se cachea un minuto.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Estado;

pub const COOKIE_ACCESO: &str = "faro_at";
pub const COOKIE_REFRESCO: &str = "faro_rt";

#[derive(Default)]
pub struct Cache {
    tokens: Mutex<HashMap<String, (String, Instant)>>,
}

impl Cache {
    fn get(&self, token: &str) -> Option<String> {
        let mapa = self.tokens.lock().unwrap();
        mapa.get(token).filter(|(_, t)| t.elapsed() < Duration::from_secs(60)).map(|(u, _)| u.clone())
    }
    fn put(&self, token: &str, uid: &str) {
        let mut mapa = self.tokens.lock().unwrap();
        if mapa.len() > 2000 {
            mapa.retain(|_, (_, t)| t.elapsed() < Duration::from_secs(60));
        }
        mapa.insert(token.to_string(), (uid.to_string(), Instant::now()));
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct EmpresaMin {
    pub id: String,
    pub nombre: String,
}

#[derive(Clone, Debug)]
pub struct Membresia {
    pub empresa: EmpresaMin,
    pub rol: String,
}

#[derive(Clone, Debug)]
pub struct Sesion {
    pub usuario_id: String,
    pub email: String,
    pub nombre: String,
    pub es_superadmin: bool,
    pub membresias: Vec<Membresia>,
}

impl Sesion {
    pub fn rol_en(&self, empresa: &str) -> Option<&str> {
        if self.es_superadmin {
            return Some("admin");
        }
        self.membresias.iter().find(|m| m.empresa.id == empresa).map(|m| m.rol.as_str())
    }
    pub fn puede_ver(&self, empresa: &str) -> bool {
        self.rol_en(empresa).is_some()
    }
    /// Admin o agente: atender chats, gestionar leads, turnos y pedidos.
    pub fn puede_operar(&self, empresa: &str) -> bool {
        matches!(self.rol_en(empresa), Some("admin" | "agente"))
    }
    pub fn puede_administrar(&self, empresa: &str) -> bool {
        matches!(self.rol_en(empresa), Some("admin"))
    }
    pub fn empresa(&self, id: &str) -> Option<&EmpresaMin> {
        self.membresias.iter().map(|m| &m.empresa).find(|e| e.id == id)
    }
}

#[derive(Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
}

fn cookie(headers: &HeaderMap, nombre: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|par| par.trim().split_once('='))
        .find(|(k, _)| *k == nombre)
        .map(|(_, v)| v.to_string())
}

pub fn cookies_sesion(t: &Tokens, segura: bool) -> [HeaderValue; 2] {
    let extra = if segura { "; Secure" } else { "" };
    [
        format!("{COOKIE_ACCESO}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000{extra}", t.access_token).parse().unwrap(),
        format!("{COOKIE_REFRESCO}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000{extra}", t.refresh_token).parse().unwrap(),
    ]
}

pub fn cookies_borrar() -> [HeaderValue; 2] {
    [
        format!("{COOKIE_ACCESO}=; Path=/; HttpOnly; Max-Age=0").parse().unwrap(),
        format!("{COOKIE_REFRESCO}=; Path=/; HttpOnly; Max-Age=0").parse().unwrap(),
    ]
}

pub fn es_https(headers: &HeaderMap) -> bool {
    headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()) == Some("https")
}

// ---------- Llamadas a Supabase Auth ----------

pub async fn login(app: &Estado, email: &str, clave: &str) -> Result<Tokens> {
    let res = app
        .http
        .post(format!("{}/auth/v1/token?grant_type=password", app.cfg.supabase_url))
        .header("apikey", &app.cfg.supabase_publishable_key)
        .json(&json!({ "email": email, "password": clave }))
        .send()
        .await?;
    if !res.status().is_success() {
        bail!("Email o contraseña incorrectos.");
    }
    Ok(res.json().await?)
}

async fn refrescar(app: &Estado, refresco: &str) -> Result<Tokens> {
    let res = app
        .http
        .post(format!("{}/auth/v1/token?grant_type=refresh_token", app.cfg.supabase_url))
        .header("apikey", &app.cfg.supabase_publishable_key)
        .json(&json!({ "refresh_token": refresco }))
        .send()
        .await?;
    if !res.status().is_success() {
        bail!("sesión vencida");
    }
    Ok(res.json().await?)
}

async fn validar(app: &Estado, acceso: &str) -> Result<String> {
    if let Some(uid) = app.auth.get(acceso) {
        return Ok(uid);
    }
    let res = app
        .http
        .get(format!("{}/auth/v1/user", app.cfg.supabase_url))
        .header("apikey", &app.cfg.supabase_publishable_key)
        .bearer_auth(acceso)
        .send()
        .await?;
    if !res.status().is_success() {
        bail!("token inválido");
    }
    let u: Value = res.json().await?;
    let uid = u["id"].as_str().ok_or_else(|| anyhow!("usuario sin id"))?.to_string();
    app.auth.put(acceso, &uid);
    Ok(uid)
}

/// Cambia la contraseña del usuario logueado.
pub async fn cambiar_clave(app: &Estado, acceso: &str, nueva: &str) -> Result<()> {
    let res = app
        .http
        .put(format!("{}/auth/v1/user", app.cfg.supabase_url))
        .header("apikey", &app.cfg.supabase_publishable_key)
        .bearer_auth(acceso)
        .json(&json!({ "password": nueva }))
        .send()
        .await?;
    if !res.status().is_success() {
        bail!("no se pudo cambiar: {}", res.text().await.unwrap_or_default());
    }
    Ok(())
}

/// Crea un usuario confirmado (lo usa un admin para sumar gente al equipo). Devuelve su id.
pub async fn crear_usuario(app: &Estado, email: &str, clave: &str, nombre: &str) -> Result<String> {
    let res = app
        .http
        .post(format!("{}/auth/v1/admin/users", app.cfg.supabase_url))
        .header("apikey", &app.cfg.supabase_secret_key)
        .json(&json!({ "email": email, "password": clave, "email_confirm": true, "user_metadata": { "nombre": nombre } }))
        .send()
        .await?;
    let estado = res.status();
    let v: Value = res.json().await.unwrap_or(Value::Null);
    if !estado.is_success() {
        bail!("no se pudo crear el usuario: {}", v["msg"].as_str().or(v["message"].as_str()).unwrap_or("error"));
    }
    Ok(v["id"].as_str().unwrap_or_default().to_string())
}

pub async fn resetear_clave(app: &Estado, usuario_id: &str, clave: &str) -> Result<()> {
    let res = app
        .http
        .put(format!("{}/auth/v1/admin/users/{usuario_id}", app.cfg.supabase_url))
        .header("apikey", &app.cfg.supabase_secret_key)
        .json(&json!({ "password": clave }))
        .send()
        .await?;
    if !res.status().is_success() {
        bail!("no se pudo resetear: {}", res.text().await.unwrap_or_default());
    }
    Ok(())
}

pub fn clave_aleatoria() -> String {
    use rand::Rng;
    const C: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut r = rand::rng();
    (0..12).map(|_| C[r.random_range(0..C.len())] as char).collect()
}

async fn cargar_sesion(app: &Estado, uid: &str) -> Result<Sesion> {
    let perfil: Value = app
        .db
        .tabla("perfiles")
        .select("id,email,nombre,es_superadmin")
        .eq("id", uid)
        .uno()
        .await?
        .ok_or_else(|| anyhow!("perfil inexistente"))?;
    let es_superadmin = perfil["es_superadmin"].as_bool().unwrap_or(false);

    let membresias = if es_superadmin {
        let empresas: Vec<EmpresaMin> = app.db.tabla("empresas").select("id,nombre").orden("nombre", false).lista().await?;
        empresas.into_iter().map(|empresa| Membresia { empresa, rol: "admin".into() }).collect()
    } else {
        let filas: Vec<Value> = app
            .db
            .tabla("membresias")
            .select("rol,empresas(id,nombre,activa)")
            .eq("usuario_id", uid)
            .lista()
            .await?;
        filas
            .into_iter()
            .filter(|f| f["empresas"]["activa"].as_bool().unwrap_or(false))
            .filter_map(|f| {
                Some(Membresia {
                    empresa: serde_json::from_value(f["empresas"].clone()).ok()?,
                    rol: f["rol"].as_str()?.to_string(),
                })
            })
            .collect()
    };

    Ok(Sesion {
        usuario_id: uid.to_string(),
        email: perfil["email"].as_str().unwrap_or_default().to_string(),
        nombre: perfil["nombre"].as_str().unwrap_or_default().to_string(),
        es_superadmin,
        membresias,
    })
}

/// Token de acceso vigente (para operaciones que actúan como el usuario, como cambiar su clave).
#[derive(Clone)]
pub struct TokenAcceso(pub String);

/// Middleware: exige sesión válida; si el token venció, lo refresca y reescribe las cookies.
pub async fn requiere_sesion(State(app): State<Estado>, mut req: Request, next: Next) -> Response {
    let headers = req.headers().clone();
    let acceso = cookie(&headers, COOKIE_ACCESO);
    let refresco = cookie(&headers, COOKIE_REFRESCO);

    let mut nuevas: Option<Tokens> = None;
    let mut token_vigente = acceso.clone().unwrap_or_default();
    let mut uid = match &acceso {
        Some(t) => validar(&app, t).await.ok(),
        None => None,
    };
    if uid.is_none() {
        if let Some(rt) = &refresco {
            if let Ok(t) = refrescar(&app, rt).await {
                uid = validar(&app, &t.access_token).await.ok();
                token_vigente = t.access_token.clone();
                nuevas = Some(t);
            }
        }
    }

    let Some(uid) = uid else {
        return a_login(&req);
    };
    let sesion = match cargar_sesion(&app, &uid).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[auth] {e:#}");
            return a_login(&req);
        }
    };
    req.extensions_mut().insert(sesion);
    req.extensions_mut().insert(TokenAcceso(token_vigente));

    let mut res = next.run(req).await;
    if let Some(t) = nuevas {
        for c in cookies_sesion(&t, es_https(&headers)) {
            res.headers_mut().append(header::SET_COOKIE, c);
        }
    }
    res
}

fn a_login(req: &Request) -> Response {
    let volver = req.uri().path_and_query().map(|p| p.as_str()).unwrap_or("/");
    let destino = format!("/login?volver={}", urlencoding::encode(volver));
    if req.headers().contains_key("hx-request") {
        ([("HX-Redirect", destino)], "").into_response()
    } else {
        Redirect::to(&destino).into_response()
    }
}
