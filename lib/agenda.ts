// Agenda: disponibilidad, reservas, cancelaciones, lista de espera e iCal.
import "server-only";
import { db, q } from "./db";
import type { Empresa } from "./tipos";
import { lista } from "./tipos";
import { CLAVES_DIA, diaSemana, fechaLocal, formato, localAUtc, sumarDias } from "./tiempo";

export interface Servicio {
  id: string;
  nombre: string;
  descripcion: string | null;
  duracion_min: number;
  precio: number | null;
  sena_modo: "no" | "opcional" | "obligatoria";
  sena_monto: number | null;
  sena_porcentaje: number | null;
  activo: boolean;
}

export interface Profesional {
  id: string;
  nombre: string;
  sucursal_id: string | null;
  horario: Record<string, [string, string][]> | null;
  activo: boolean;
}

export function montoSena(s: Servicio): number | null {
  if (s.sena_modo === "no") return null;
  if (s.sena_monto && s.sena_monto > 0) return Number(s.sena_monto);
  if (s.precio && s.sena_porcentaje) return (Number(s.precio) * Number(s.sena_porcentaje)) / 100;
  return null;
}

export function servicios(empresa: string): Promise<Servicio[]> {
  return q(db().from("servicios").select("*").eq("empresa_id", empresa).eq("activo", true).order("nombre"));
}

export async function servicio(empresa: string, id: string): Promise<Servicio> {
  const s = await q<Servicio | null>(db().from("servicios").select("*").eq("id", id).eq("empresa_id", empresa).maybeSingle());
  if (!s) throw new Error("servicio inexistente; usá listar_servicios");
  return s;
}

/** Profesionales que prestan un servicio (si no hay asignaciones, todos los activos). */
export async function profesionalesDe(empresa: string, servicioId: string): Promise<Profesional[]> {
  const todos = await q<Profesional[]>(db().from("profesionales").select("*").eq("empresa_id", empresa).eq("activo", true));
  const asignados = await q<{ profesional_id: string }[]>(db().from("profesional_servicios").select("profesional_id").eq("servicio_id", servicioId));
  if (!asignados.length) return todos;
  const ids = new Set(asignados.map((a) => a.profesional_id));
  return todos.filter((p) => ids.has(p.id));
}

export interface Hueco {
  inicio: Date;
  profesionalId: string;
  profesional: string;
}

/** Horarios libres para un servicio, desde una fecha (YYYY-MM-DD), durante `dias` días. */
export async function disponibilidad(empresa: Empresa, sv: Servicio, profesional: string | null, desde: string, dias: number): Promise<Hueco[]> {
  const tz = empresa.zona_horaria;
  let pros = await profesionalesDe(empresa.id, sv.id);
  if (profesional) pros = pros.filter((p) => p.id === profesional);
  if (!pros.length) return [];
  const duracion = sv.duracion_min * 60_000;
  const paso = Math.min(Math.max(sv.duracion_min, 15), 30) * 60_000;
  const ini = localAUtc(desde, "00:00", tz);
  const fin = new Date(ini.getTime() + (dias + 1) * 86_400_000);

  const [turnos, bloqueos] = await Promise.all([
    q<any[]>(
      db().from("turnos").select("profesional_id,inicio,fin").eq("empresa_id", empresa.id).in("estado", ["pendiente_pago", "confirmado"]).lt("inicio", fin.toISOString()).gt("fin", ini.toISOString()),
    ),
    q<any[]>(db().from("bloqueos").select("profesional_id,inicio,fin").eq("empresa_id", empresa.id).lt("inicio", fin.toISOString()).gt("fin", ini.toISOString())),
  ]);
  const ocupados = [...turnos, ...bloqueos].map((o) => ({ pid: o.profesional_id as string | null, i: new Date(o.inicio).getTime(), f: new Date(o.fin).getTime() }));
  const feriados = lista(empresa.feriados);
  const minimo = Date.now() + 60 * 60_000;

  const huecos: Hueco[] = [];
  for (let d = 0; d < dias; d++) {
    const fecha = sumarDias(desde, d);
    if (feriados.includes(fecha)) continue;
    for (const p of pros) {
      const horario = p.horario && Object.keys(p.horario).length ? p.horario : empresa.horario;
      for (const [abre, cierra] of horario?.[CLAVES_DIA[diaSemana(fecha)]] ?? []) {
        let t = localAUtc(fecha, abre, tz).getTime();
        const cierre = localAUtc(fecha, cierra, tz).getTime();
        for (; t + duracion <= cierre; t += paso) {
          const choca = ocupados.some((o) => (o.pid === null || o.pid === p.id) && o.i < t + duracion && o.f > t);
          if (t >= minimo && !choca) huecos.push({ inicio: new Date(t), profesionalId: p.id, profesional: p.nombre });
        }
      }
    }
  }
  return huecos.sort((a, b) => a.inicio.getTime() - b.inicio.getTime());
}

export interface Reserva {
  turnoId: string;
  linkPago: string | null;
  sena: number | null;
}

/** Crea un turno verificando que el horario siga libre. Si el servicio pide seña, genera el link de pago. */
export async function reservar(
  empresa: Empresa,
  sv: Servicio,
  profesionalId: string,
  inicio: Date,
  contactoId: string,
  conversacionId: string | null,
  notas: string | null,
): Promise<Reserva> {
  const libres = await disponibilidad(empresa, sv, profesionalId, fechaLocal(inicio, empresa.zona_horaria), 1);
  if (!libres.some((h) => h.inicio.getTime() === inicio.getTime())) throw new Error("ese horario ya no está disponible");
  const fin = new Date(inicio.getTime() + sv.duracion_min * 60_000);
  const sena = sv.sena_modo === "obligatoria" ? montoSena(sv) : null;
  const pro = await q<{ sucursal_id: string | null } | null>(db().from("profesionales").select("sucursal_id").eq("id", profesionalId).maybeSingle());
  const { data: turno, error } = await db()
    .from("turnos")
    .insert({
      empresa_id: empresa.id,
      servicio_id: sv.id,
      profesional_id: profesionalId,
      sucursal_id: pro?.sucursal_id ?? null,
      contacto_id: contactoId,
      conversacion_id: conversacionId,
      inicio: inicio.toISOString(),
      fin: fin.toISOString(),
      estado: sena ? "pendiente_pago" : "confirmado",
      notas,
    })
    .select()
    .single();
  if (error) throw new Error(error.code === "23P01" ? "ese horario se acaba de ocupar" : error.message);

  let linkPago: string | null = null;
  if (sena) {
    const { crearCobro } = await import("./externos/mercadopago");
    linkPago = await crearCobro(empresa, contactoId, `Seña: ${sv.nombre} — ${formato(inicio, empresa.zona_horaria, "diaHora")}`, sena, "turno", turno.id);
    if (!linkPago) {
      // Sin Mercado Pago configurado: el turno queda confirmado y la seña se cobra en el local.
      await db().from("turnos").update({ estado: "confirmado", notas: "Seña a cobrar en el local" }).eq("id", turno.id);
    }
  }
  const { evento } = await import("./notificar");
  await evento(empresa.id, "turno.creado", { turno_id: turno.id, servicio: sv.nombre, inicio: formato(inicio, empresa.zona_horaria, "completo"), contacto_id: contactoId });
  return { turnoId: turno.id, linkPago, sena: linkPago ? sena : null };
}

/** Cancela un turno y avisa a la lista de espera. */
export async function cancelar(empresa: Empresa, turnoId: string): Promise<void> {
  const t = await q<any>(db().from("turnos").select("*").eq("id", turnoId).eq("empresa_id", empresa.id).maybeSingle());
  if (!t) throw new Error("turno inexistente");
  await q(db().from("turnos").update({ estado: "cancelado" }).eq("id", turnoId));
  if (t.servicio_id) await avisarListaEspera(empresa, t.servicio_id, new Date(t.inicio));
}

async function avisarListaEspera(empresa: Empresa, servicioId: string, inicio: Date): Promise<void> {
  const tz = empresa.zona_horaria;
  const dia = fechaLocal(inicio, tz);
  const espera = await q<any[]>(
    db().from("lista_espera").select("*").eq("empresa_id", empresa.id).eq("servicio_id", servicioId).eq("notificado", false).lte("desde", dia).gte("hasta", dia).order("creado").limit(3),
  );
  const { enviarProactivo } = await import("./motor");
  for (const e of espera) {
    const fecha = formato(inicio, tz, "dia");
    const hora = formato(inicio, tz, "hora");
    const texto = `¡Hola! Se liberó un turno el ${fecha} a las ${hora}. Si lo querés, respondé este mensaje y te lo reservo 🙌`;
    try {
      await enviarProactivo(empresa.id, e.contacto_id, texto, "lista_espera", [fecha, hora]);
      await db().from("lista_espera").update({ notificado: true }).eq("id", e.id);
    } catch (err) {
      console.error("[lista de espera]", err);
    }
  }
}

/** Feed iCal de los turnos de un profesional (para suscribirse desde Google Calendar). */
export async function ical(profesionalId: string): Promise<string> {
  const turnos = await q<any[]>(
    db()
      .from("turnos")
      .select("id,inicio,fin,servicios(nombre),contactos(nombre,telefono)")
      .eq("profesional_id", profesionalId)
      .in("estado", ["pendiente_pago", "confirmado", "completado"])
      .gte("inicio", new Date(Date.now() - 30 * 86_400_000).toISOString())
      .order("inicio")
      .limit(1000),
  );
  const f = (s: string) => new Date(s).toISOString().replace(/[-:]/g, "").replace(/\.\d{3}/, "");
  const ahora = f(new Date().toISOString());
  const eventos = turnos.map((t) => {
    const resumen = `${t.servicios?.nombre ?? "Turno"} — ${t.contactos?.nombre ?? t.contactos?.telefono ?? "cliente"}`.replace(/[,;]/g, " ");
    return `BEGIN:VEVENT\r\nUID:${t.id}@faro\r\nDTSTAMP:${ahora}\r\nDTSTART:${f(t.inicio)}\r\nDTEND:${f(t.fin)}\r\nSUMMARY:${resumen}\r\nEND:VEVENT\r\n`;
  });
  return `BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Faro//Turnos//ES\r\nCALSCALE:GREGORIAN\r\n${eventos.join("")}END:VCALENDAR\r\n`;
}
