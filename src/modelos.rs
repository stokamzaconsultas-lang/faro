//! Tipos de las tablas principales.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Empresa {
    pub id: String,
    pub nombre: String,
    pub slug: String,
    pub pais: String,
    pub moneda: String,
    pub zona_horaria: String,
    pub activa: bool,
    pub rubro: String,
    pub horario: Value,
    pub feriados: Value,
    pub retencion_meses: Option<i32>,
    pub notificar_whatsapp: Option<String>,
    pub notificar_email: Option<String>,
    pub limite_mensajes_min: i32,
}

impl Empresa {
    pub fn tz(&self) -> chrono_tz::Tz {
        self.zona_horaria.parse().unwrap_or(chrono_tz::America::Argentina::Buenos_Aires)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Bot {
    pub id: String,
    pub empresa_id: String,
    pub nombre: String,
    pub activo: bool,
    pub plantilla: String,
    pub nombre_asistente: String,
    pub presentacion: String,
    pub revela_ia: bool,
    pub estilo: Value,
    pub idioma: String,
    pub info_negocio: String,
    pub instrucciones: String,
    pub reglas: Value,
    pub temas_sensibles: Value,
    pub ejemplos: Value,
    pub mensaje_bienvenida: String,
    pub herramientas: Value,
    pub naturalidad: Value,
    pub derivacion: Value,
    pub audio: Value,
    pub seguimiento: Value,
    pub encuesta: Value,
    pub modelo: String,
    pub esfuerzo: String,
    pub tope_mensual_usd: Option<f64>,
    pub accion_tope: String,
    pub version: i32,
}

impl Bot {
    pub fn herramienta(&self, nombre: &str) -> bool {
        match &self.herramientas[nombre] {
            Value::Bool(b) => *b,
            Value::Object(o) => o.get("activo").and_then(Value::as_bool).unwrap_or(true),
            _ => false,
        }
    }
    pub fn deriva_por(&self, motivo: &str) -> bool {
        self.derivacion[motivo].as_bool().unwrap_or(false)
    }
    pub fn lista(v: &Value) -> Vec<String> {
        v.as_array()
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).filter(|s| !s.trim().is_empty()).collect())
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Canal {
    pub id: String,
    pub empresa_id: String,
    pub bot_id: Option<String>,
    pub tipo: String,
    pub nombre: String,
    pub id_externo: String,
    pub datos: Value,
    pub token_id: Option<String>,
    pub activo: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Contacto {
    pub id: String,
    pub empresa_id: String,
    pub canal_tipo: String,
    pub id_externo: String,
    pub nombre: Option<String>,
    pub telefono: Option<String>,
    pub email: Option<String>,
    pub ficha: Value,
    pub resumen: String,
    pub etiquetas: Vec<String>,
    pub bloqueado: bool,
    pub baja_marketing: bool,
    pub ultimo_mensaje: Option<DateTime<Utc>>,
}

impl Contacto {
    pub fn nombre_visible(&self) -> String {
        self.nombre.clone().filter(|n| !n.is_empty()).or_else(|| self.telefono.clone()).unwrap_or_else(|| self.id_externo.clone())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Conversacion {
    pub id: String,
    pub empresa_id: String,
    pub bot_id: Option<String>,
    pub canal_id: Option<String>,
    pub contacto_id: String,
    pub estado: String,
    pub asignado_a: Option<String>,
    pub motivo_derivacion: Option<String>,
    pub derivada_en: Option<DateTime<Utc>>,
    pub ultimo_humano: Option<DateTime<Utc>>,
    pub ultimo_cliente: Option<DateTime<Utc>>,
    pub ultimo_mensaje: DateTime<Utc>,
    pub resumen: Option<String>,
    pub sugerencia: Option<String>,
    pub tema: Option<String>,
    pub etiquetas: Vec<String>,
    pub no_leidos: i32,
    pub es_prueba: bool,
    pub creada: DateTime<Utc>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Mensaje {
    pub id: i64,
    pub conversacion_id: String,
    pub empresa_id: String,
    pub direccion: String,
    pub autor: String,
    pub autor_id: Option<String>,
    pub tipo: String,
    pub texto: Option<String>,
    pub media: Option<Value>,
    pub datos: Option<Value>,
    pub meta_id: Option<String>,
    pub estado: String,
    pub error: Option<String>,
    pub calificacion: Option<i16>,
    pub creado: DateTime<Utc>,
}
