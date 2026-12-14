//! Cliente mínimo de Supabase: PostgREST (tablas y RPC) y Storage, con la secret key.
//! Los permisos de usuario se validan en el backend antes de llamar acá.

use anyhow::{Result, anyhow, bail};
use reqwest::{Client, Method, RequestBuilder};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

#[derive(Clone)]
pub struct Db {
    http: Client,
    base: String,
    key: String,
}

impl Db {
    pub fn new(http: Client, base: &str, key: &str) -> Self {
        Self { http, base: base.to_string(), key: key.to_string() }
    }

    fn req(&self, metodo: Method, ruta: &str) -> RequestBuilder {
        self.http.request(metodo, format!("{}{}", self.base, ruta)).header("apikey", &self.key)
    }

    pub fn tabla(&self, tabla: &str) -> Consulta {
        Consulta { db: self.clone(), tabla: tabla.to_string(), params: Vec::new() }
    }

    pub async fn rpc<T: DeserializeOwned>(&self, funcion: &str, args: Value) -> Result<T> {
        let res = self.req(Method::POST, &format!("/rest/v1/rpc/{funcion}")).json(&args).send().await?;
        leer(res).await
    }

    // ---------- Storage ----------

    pub async fn subir(&self, bucket: &str, ruta: &str, mime: &str, datos: Vec<u8>) -> Result<()> {
        let res = self
            .req(Method::POST, &format!("/storage/v1/object/{bucket}/{ruta}"))
            .header("content-type", mime)
            .header("x-upsert", "true")
            .body(datos)
            .send()
            .await?;
        if !res.status().is_success() {
            bail!("storage {}: {}", res.status(), res.text().await.unwrap_or_default());
        }
        Ok(())
    }

    pub async fn bajar(&self, bucket: &str, ruta: &str) -> Result<Vec<u8>> {
        let res = self.req(Method::GET, &format!("/storage/v1/object/{bucket}/{ruta}")).send().await?;
        if !res.status().is_success() {
            bail!("storage {}: {}", res.status(), res.text().await.unwrap_or_default());
        }
        Ok(res.bytes().await?.to_vec())
    }

    /// URL firmada temporal para ver un archivo privado desde el panel.
    pub async fn url_firmada(&self, bucket: &str, ruta: &str, segundos: u32) -> Result<String> {
        let res = self
            .req(Method::POST, &format!("/storage/v1/object/sign/{bucket}/{ruta}"))
            .json(&json!({ "expiresIn": segundos }))
            .send()
            .await?;
        let v: Value = leer(res).await?;
        let firmada = v["signedURL"].as_str().ok_or_else(|| anyhow!("sin signedURL"))?;
        Ok(format!("{}/storage/v1{}", self.base, firmada))
    }

    pub fn url_publica(&self, bucket: &str, ruta: &str) -> String {
        format!("{}/storage/v1/object/public/{bucket}/{ruta}", self.base)
    }

    // ---------- Secretos (Vault) ----------

    pub async fn guardar_secreto(&self, valor: &str, nombre: &str) -> Result<String> {
        self.rpc("guardar_secreto", json!({ "p_valor": valor, "p_nombre": nombre })).await
    }

    pub async fn leer_secreto(&self, id: &str) -> Result<Option<String>> {
        self.rpc("leer_secreto", json!({ "p_id": id })).await
    }

    pub async fn borrar_secreto(&self, id: &str) -> Result<()> {
        let _: Value = self.rpc("borrar_secreto", json!({ "p_id": id })).await.unwrap_or(Value::Null);
        Ok(())
    }
}

async fn leer<T: DeserializeOwned>(res: reqwest::Response) -> Result<T> {
    let estado = res.status();
    let cuerpo = res.text().await?;
    if !estado.is_success() {
        bail!("supabase {estado}: {cuerpo}");
    }
    let texto = if cuerpo.is_empty() { "null" } else { &cuerpo };
    serde_json::from_str(texto).map_err(|e| anyhow!("respuesta inesperada de supabase ({e}): {cuerpo}"))
}

/// Constructor de consultas PostgREST.
#[derive(Clone)]
pub struct Consulta {
    db: Db,
    tabla: String,
    params: Vec<(String, String)>,
}

impl Consulta {
    fn p(mut self, k: &str, v: String) -> Self {
        self.params.push((k.to_string(), v));
        self
    }
    pub fn select(self, cols: &str) -> Self {
        self.p("select", cols.to_string())
    }
    pub fn eq(self, col: &str, v: impl ToString) -> Self {
        self.p(col, format!("eq.{}", v.to_string()))
    }
    pub fn neq(self, col: &str, v: impl ToString) -> Self {
        self.p(col, format!("neq.{}", v.to_string()))
    }
    pub fn gt(self, col: &str, v: impl ToString) -> Self {
        self.p(col, format!("gt.{}", v.to_string()))
    }
    pub fn gte(self, col: &str, v: impl ToString) -> Self {
        self.p(col, format!("gte.{}", v.to_string()))
    }
    pub fn lt(self, col: &str, v: impl ToString) -> Self {
        self.p(col, format!("lt.{}", v.to_string()))
    }
    pub fn lte(self, col: &str, v: impl ToString) -> Self {
        self.p(col, format!("lte.{}", v.to_string()))
    }
    pub fn es_nulo(self, col: &str) -> Self {
        self.p(col, "is.null".into())
    }
    pub fn no_nulo(self, col: &str) -> Self {
        self.p(col, "not.is.null".into())
    }
    pub fn en(self, col: &str, vals: &[String]) -> Self {
        let lista = vals.iter().map(|v| format!("\"{}\"", v.replace('"', ""))).collect::<Vec<_>>().join(",");
        self.p(col, format!("in.({lista})"))
    }
    pub fn contiene(self, col: &str, vals: &[String]) -> Self {
        let lista = vals.iter().map(|v| format!("\"{}\"", v.replace('"', ""))).collect::<Vec<_>>().join(",");
        self.p(col, format!("cs.{{{lista}}}"))
    }
    pub fn ilike(self, col: &str, patron: &str) -> Self {
        self.p(col, format!("ilike.*{}*", patron.replace(['*', ',', '(', ')'], " ")))
    }
    pub fn or(self, expr: &str) -> Self {
        self.p("or", format!("({expr})"))
    }
    pub fn orden(self, col: &str, desc: bool) -> Self {
        self.p("order", format!("{col}.{}", if desc { "desc" } else { "asc" }))
    }
    pub fn limite(self, n: usize) -> Self {
        self.p("limit", n.to_string())
    }
    pub fn desde(self, n: usize) -> Self {
        self.p("offset", n.to_string())
    }

    fn ruta(&self) -> String {
        format!("/rest/v1/{}", self.tabla)
    }

    pub async fn lista<T: DeserializeOwned>(self) -> Result<Vec<T>> {
        let res = self.db.req(Method::GET, &self.ruta()).query(&self.params).send().await?;
        leer(res).await
    }

    pub async fn uno<T: DeserializeOwned>(self) -> Result<Option<T>> {
        let mut v: Vec<T> = self.limite(1).lista().await?;
        Ok(if v.is_empty() { None } else { Some(v.remove(0)) })
    }

    pub async fn contar(self) -> Result<i64> {
        let res = self
            .db
            .req(Method::HEAD, &self.ruta())
            .query(&self.params)
            .header("Prefer", "count=exact")
            .header("Range", "0-0")
            .send()
            .await?;
        let rango = res.headers().get("content-range").and_then(|h| h.to_str().ok()).unwrap_or("*/0");
        Ok(rango.rsplit('/').next().and_then(|n| n.parse().ok()).unwrap_or(0))
    }

    pub async fn insertar<T: DeserializeOwned>(self, cuerpo: Value) -> Result<T> {
        let res = self
            .db
            .req(Method::POST, &self.ruta())
            .query(&self.params)
            .header("Prefer", "return=representation")
            .json(&cuerpo)
            .send()
            .await?;
        let mut filas: Vec<T> = leer(res).await?;
        if filas.is_empty() {
            bail!("insert sin filas en {}", self.tabla);
        }
        Ok(filas.remove(0))
    }

    pub async fn insertar_varios(self, cuerpo: Value) -> Result<()> {
        let res = self.db.req(Method::POST, &self.ruta()).header("Prefer", "return=minimal").json(&cuerpo).send().await?;
        let _: Value = leer(res).await?;
        Ok(())
    }

    /// Inserta o actualiza según la restricción única de `en_conflicto` (columnas separadas por coma).
    pub async fn upsert<T: DeserializeOwned>(self, cuerpo: Value, en_conflicto: &str) -> Result<Vec<T>> {
        let res = self
            .db
            .req(Method::POST, &self.ruta())
            .query(&[("on_conflict", en_conflicto)])
            .header("Prefer", "return=representation,resolution=merge-duplicates")
            .json(&cuerpo)
            .send()
            .await?;
        leer(res).await
    }

    /// Inserta ignorando duplicados; devuelve las filas realmente insertadas.
    pub async fn insertar_si_no_existe<T: DeserializeOwned>(self, cuerpo: Value, en_conflicto: &str) -> Result<Vec<T>> {
        let res = self
            .db
            .req(Method::POST, &self.ruta())
            .query(&[("on_conflict", en_conflicto)])
            .header("Prefer", "return=representation,resolution=ignore-duplicates")
            .json(&cuerpo)
            .send()
            .await?;
        leer(res).await
    }

    pub async fn actualizar(self, cuerpo: Value) -> Result<Vec<Value>> {
        if self.params.iter().all(|(k, _)| k == "select") {
            bail!("actualizar sin filtro");
        }
        let res = self
            .db
            .req(Method::PATCH, &self.ruta())
            .query(&self.params)
            .header("Prefer", "return=representation")
            .json(&cuerpo)
            .send()
            .await?;
        leer(res).await
    }

    pub async fn borrar(self) -> Result<()> {
        if self.params.is_empty() {
            bail!("borrar sin filtro");
        }
        let res = self.db.req(Method::DELETE, &self.ruta()).query(&self.params).send().await?;
        let _: Value = leer(res).await?;
        Ok(())
    }
}
