//! Agenda: disponibilidad, reservas, cancelaciones y lista de espera.

use anyhow::{Result, anyhow, bail};
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Estado;
use crate::modelos::{Bot, Empresa};

const CLAVES_DIA: [&str; 7] = ["lun", "mar", "mie", "jue", "vie", "sab", "dom"];

#[derive(Clone, Debug, Deserialize)]
pub struct Servicio {
    pub id: String,
    pub nombre: String,
    pub descripcion: Option<String>,
    pub duracion_min: i64,
    pub precio: Option<f64>,
    pub sena_modo: String,
    pub sena_monto: Option<f64>,
    pub sena_porcentaje: Option<f64>,
    pub activo: bool,
}

impl Servicio {
    /// Monto de la seña, si corresponde.
    pub fn sena(&self) -> Option<f64> {
        if self.sena_modo == "no" {
            return None;
        }
        self.sena_monto
            .filter(|m| *m > 0.0)
            .or_else(|| Some(self.precio? * self.sena_porcentaje? / 100.0))
            .filter(|m| *m > 0.0)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Profesional {
    pub id: String,
    pub nombre: String,
    pub sucursal_id: Option<String>,
    pub horario: Option<Value>,
    pub activo: bool,
}

pub async fn servicios(app: &Estado, empresa: &str) -> Result<Vec<Servicio>> {
    app.db.tabla("servicios").eq("empresa_id", empresa).eq("activo", true).orden("nombre", false).lista().await
}

/// Profesionales que prestan un servicio (si no hay asignaciones, todos los activos).
pub async fn profesionales_de(app: &Estado, empresa: &str, servicio: &str) -> Result<Vec<Profesional>> {
    let todos: Vec<Profesional> = app.db.tabla("profesionales").eq("empresa_id", empresa).eq("activo", true).lista().await?;
    let asignados: Vec<Value> = app.db.tabla("profesional_servicios").select("profesional_id").eq("servicio_id", servicio).lista().await?;
    if asignados.is_empty() {
        return Ok(todos);
    }
    let ids: Vec<&str> = asignados.iter().filter_map(|a| a["profesional_id"].as_str()).collect();
    Ok(todos.into_iter().filter(|p| ids.contains(&p.id.as_str())).collect())
}

fn franjas(horario: &Value, fecha: NaiveDate) -> Vec<(NaiveTime, NaiveTime)> {
    let clave = CLAVES_DIA[fecha.weekday().num_days_from_monday() as usize];
    horario[clave]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    let d = NaiveTime::parse_from_str(f[0].as_str()?, "%H:%M").ok()?;
                    let h = NaiveTime::parse_from_str(f[1].as_str()?, "%H:%M").ok()?;
                    (h > d).then_some((d, h))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn local_a_utc(empresa: &Empresa, fecha: NaiveDate, hora: NaiveTime) -> Option<DateTime<Utc>> {
    empresa.tz().from_local_datetime(&NaiveDateTime::new(fecha, hora)).earliest().map(|d| d.with_timezone(&Utc))
}

#[derive(Debug, Clone)]
pub struct Hueco {
    pub inicio: DateTime<Utc>,
    pub profesional_id: String,
    pub profesional: String,
}

/// Horarios libres para un servicio, desde una fecha, durante `dias` días.
pub async fn disponibilidad(
    app: &Estado,
    empresa: &Empresa,
    servicio: &Servicio,
    profesional: Option<&str>,
    desde: NaiveDate,
    dias: i64,
) -> Result<Vec<Hueco>> {
    let mut pros = profesionales_de(app, &empresa.id, &servicio.id).await?;
    if let Some(p) = profesional {
        pros.retain(|x| x.id == p);
    }
    if pros.is_empty() {
        return Ok(vec![]);
    }
    let duracion = Duration::minutes(servicio.duracion_min);
    let paso = Duration::minutes(servicio.duracion_min.clamp(15, 30));
    let ini_rango = local_a_utc(empresa, desde, NaiveTime::MIN).ok_or_else(|| anyhow!("fecha inválida"))?;
    let fin_rango = ini_rango + Duration::days(dias + 1);

    let ocupados: Vec<Value> = app
        .db
        .tabla("turnos")
        .select("profesional_id,inicio,fin")
        .eq("empresa_id", &empresa.id)
        .en("estado", &["pendiente_pago".into(), "confirmado".into()])
        .lt("inicio", fin_rango.to_rfc3339())
        .gt("fin", ini_rango.to_rfc3339())
        .lista()
        .await?;
    let bloqueos: Vec<Value> = app
        .db
        .tabla("bloqueos")
        .select("profesional_id,inicio,fin")
        .eq("empresa_id", &empresa.id)
        .lt("inicio", fin_rango.to_rfc3339())
        .gt("fin", ini_rango.to_rfc3339())
        .lista()
        .await?;
    let intervalo = |v: &Value| -> Option<(Option<String>, DateTime<Utc>, DateTime<Utc>)> {
        Some((
            v["profesional_id"].as_str().map(str::to_string),
            v["inicio"].as_str()?.parse().ok()?,
            v["fin"].as_str()?.parse().ok()?,
        ))
    };
    let ocupados: Vec<_> = ocupados.iter().chain(bloqueos.iter()).filter_map(intervalo).collect();
    let feriados = Bot::lista(&empresa.feriados);
    let minimo = Utc::now() + Duration::minutes(60);

    let mut huecos = Vec::new();
    for d in 0..dias {
        let fecha = desde + Duration::days(d);
        if feriados.contains(&fecha.format("%Y-%m-%d").to_string()) {
            continue;
        }
        for p in &pros {
            let horario = p.horario.as_ref().filter(|h| h.is_object()).unwrap_or(&empresa.horario);
            for (abre, cierra) in franjas(horario, fecha) {
                let (Some(mut t), Some(fin)) = (local_a_utc(empresa, fecha, abre), local_a_utc(empresa, fecha, cierra)) else {
                    continue;
                };
                while t + duracion <= fin {
                    let choca = ocupados.iter().any(|(pid, i, f)| {
                        (pid.is_none() || pid.as_deref() == Some(p.id.as_str())) && *i < t + duracion && *f > t
                    });
                    if t >= minimo && !choca {
                        huecos.push(Hueco { inicio: t, profesional_id: p.id.clone(), profesional: p.nombre.clone() });
                    }
                    t += paso;
                }
            }
        }
    }
    huecos.sort_by_key(|h| h.inicio);
    Ok(huecos)
}

/// Interpreta "YYYY-MM-DD HH:MM" en la zona horaria de la empresa.
pub fn parsear_local(empresa: &Empresa, texto: &str) -> Result<DateTime<Utc>> {
    let t = texto.trim().replace('T', " ");
    let ndt = NaiveDateTime::parse_from_str(&t, "%Y-%m-%d %H:%M")
        .or_else(|_| NaiveDateTime::parse_from_str(&t, "%Y-%m-%d %H:%M:%S"))
        .map_err(|_| anyhow!("formato de fecha inválido, usá AAAA-MM-DD HH:MM"))?;
    empresa.tz().from_local_datetime(&ndt).earliest().map(|d| d.with_timezone(&Utc)).ok_or_else(|| anyhow!("hora inexistente"))
}

pub fn formatear_local(empresa: &Empresa, t: DateTime<Utc>) -> String {
    t.with_timezone(&empresa.tz()).format("%Y-%m-%d %H:%M").to_string()
}

pub struct Reserva {
    pub turno_id: String,
    pub estado: String,
    pub link_pago: Option<String>,
    pub sena: Option<f64>,
}

/// Crea un turno verificando que el horario siga libre. Si el servicio pide seña, genera el link de pago.
#[allow(clippy::too_many_arguments)]
pub async fn reservar(
    app: &Estado,
    empresa: &Empresa,
    servicio: &Servicio,
    profesional_id: &str,
    inicio: DateTime<Utc>,
    contacto_id: &str,
    conversacion_id: Option<&str>,
    notas: Option<&str>,
) -> Result<Reserva> {
    let libres = disponibilidad(app, empresa, servicio, Some(profesional_id), inicio.with_timezone(&empresa.tz()).date_naive(), 1).await?;
    if !libres.iter().any(|h| h.inicio == inicio) {
        bail!("ese horario ya no está disponible");
    }
    let fin = inicio + Duration::minutes(servicio.duracion_min);
    let sena = if servicio.sena_modo == "obligatoria" { servicio.sena() } else { None };
    let estado = if sena.is_some() { "pendiente_pago" } else { "confirmado" };
    let sucursal: Option<Value> = app.db.tabla("profesionales").select("sucursal_id").eq("id", profesional_id).uno().await?;

    let turno: Value = app
        .db
        .tabla("turnos")
        .insertar(json!({
            "empresa_id": empresa.id, "servicio_id": servicio.id, "profesional_id": profesional_id,
            "sucursal_id": sucursal.and_then(|s| s["sucursal_id"].as_str().map(str::to_string)),
            "contacto_id": contacto_id, "conversacion_id": conversacion_id,
            "inicio": inicio.to_rfc3339(), "fin": fin.to_rfc3339(), "estado": estado, "notas": notas
        }))
        .await
        .map_err(|e| {
            if e.to_string().contains("23P01") { anyhow!("ese horario se acaba de ocupar") } else { e }
        })?;
    let turno_id = turno["id"].as_str().unwrap_or_default().to_string();

    let mut link_pago = None;
    if let Some(monto) = sena {
        let concepto = format!("Seña: {} — {}", servicio.nombre, formatear_local(empresa, inicio));
        link_pago = crate::externos::mercadopago::crear_cobro(app, empresa, Some(contacto_id), &concepto, monto, "turno", &turno_id).await?;
        if link_pago.is_none() {
            // Sin Mercado Pago configurado: el turno queda confirmado y la seña se cobra en el local.
            app.db.tabla("turnos").eq("id", &turno_id).actualizar(json!({ "estado": "confirmado", "notas": "Seña a cobrar en el local" })).await?;
        }
    }
    crate::notificar::evento(app, &empresa.id, "turno.creado", json!({
        "turno_id": turno_id, "servicio": servicio.nombre, "inicio": formatear_local(empresa, inicio), "contacto_id": contacto_id
    }))
    .await;
    Ok(Reserva {
        estado: if link_pago.is_some() { "pendiente_pago".into() } else { "confirmado".into() },
        turno_id,
        link_pago,
        sena,
    })
}

/// Cancela un turno y avisa a la lista de espera.
pub async fn cancelar(app: &Estado, empresa: &Empresa, turno_id: &str) -> Result<()> {
    let t: Value = app
        .db
        .tabla("turnos")
        .eq("id", turno_id)
        .eq("empresa_id", &empresa.id)
        .uno()
        .await?
        .ok_or_else(|| anyhow!("turno inexistente"))?;
    app.db.tabla("turnos").eq("id", turno_id).actualizar(json!({ "estado": "cancelado" })).await?;
    if let Some(servicio) = t["servicio_id"].as_str() {
        avisar_lista_espera(app, empresa, servicio, &t["inicio"]).await;
    }
    Ok(())
}

async fn avisar_lista_espera(app: &Estado, empresa: &Empresa, servicio: &str, inicio: &Value) {
    let Some(inicio) = inicio.as_str().and_then(|s| s.parse::<DateTime<Utc>>().ok()) else { return };
    let dia = inicio.with_timezone(&empresa.tz()).date_naive().format("%Y-%m-%d").to_string();
    let espera: Vec<Value> = app
        .db
        .tabla("lista_espera")
        .eq("empresa_id", &empresa.id)
        .eq("servicio_id", servicio)
        .eq("notificado", false)
        .lte("desde", &dia)
        .gte("hasta", &dia)
        .orden("creado", false)
        .limite(3)
        .lista()
        .await
        .unwrap_or_default();
    for e in espera {
        let Some(contacto) = e["contacto_id"].as_str() else { continue };
        let fecha = inicio.with_timezone(&empresa.tz()).format("%d/%m").to_string();
        let hora = inicio.with_timezone(&empresa.tz()).format("%H:%M").to_string();
        let texto = format!("¡Hola! Se liberó un turno el {fecha} a las {hora}. Si lo querés, respondé este mensaje y te lo reservo 🙌");
        if crate::motor::enviar_proactivo(app, &empresa.id, contacto, &texto, "lista_espera", vec![fecha, hora]).await.is_ok() {
            let _ = app.db.tabla("lista_espera").eq("id", e["id"].as_str().unwrap_or_default()).actualizar(json!({ "notificado": true })).await;
        }
    }
}

/// Feed iCal de los turnos de un profesional (para suscribirse desde Google Calendar).
pub async fn ical(app: &Estado, profesional_id: &str) -> Result<String> {
    let turnos: Vec<Value> = app
        .db
        .tabla("turnos")
        .select("id,inicio,fin,estado,notas,servicios(nombre),contactos(nombre,telefono)")
        .eq("profesional_id", profesional_id)
        .en("estado", &["pendiente_pago".into(), "confirmado".into(), "completado".into()])
        .gte("inicio", (Utc::now() - Duration::days(30)).to_rfc3339())
        .orden("inicio", false)
        .limite(1000)
        .lista()
        .await?;
    let f = |s: &str| s.parse::<DateTime<Utc>>().map(|d| d.format("%Y%m%dT%H%M%SZ").to_string()).unwrap_or_default();
    let mut out = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Faro//Turnos//ES\r\nCALSCALE:GREGORIAN\r\n");
    for t in turnos {
        let resumen = format!(
            "{} — {}",
            t["servicios"]["nombre"].as_str().unwrap_or("Turno"),
            t["contactos"]["nombre"].as_str().or(t["contactos"]["telefono"].as_str()).unwrap_or("cliente")
        );
        out.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:{}@faro\r\nDTSTAMP:{}\r\nDTSTART:{}\r\nDTEND:{}\r\nSUMMARY:{}\r\nEND:VEVENT\r\n",
            t["id"].as_str().unwrap_or_default(),
            Utc::now().format("%Y%m%dT%H%M%SZ"),
            f(t["inicio"].as_str().unwrap_or_default()),
            f(t["fin"].as_str().unwrap_or_default()),
            resumen.replace([',', ';'], " ")
        ));
    }
    out.push_str("END:VCALENDAR\r\n");
    Ok(out)
}
