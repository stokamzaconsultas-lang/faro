"use server";
import { horarioDesdeForm } from "@/components/Horario";
import { auditar, exigir } from "@/lib/auth";
import { type Resultado, intentar, mal, marcado, numero, ok, texto } from "@/lib/acciones";
import * as agenda from "@/lib/agenda";
import { db, q } from "@/lib/db";
import * as motor from "@/lib/motor";
import { parsearLocal } from "@/lib/tiempo";

export async function crearTurno(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "operar");
    const emp = await motor.empresa(eid);
    const sv = await agenda.servicio(eid, texto(f, "servicio_id"));
    const inicio = parsearLocal(texto(f, "inicio"), emp.zona_horaria);
    const tel = texto(f, "telefono").replace(/\D/g, "");
    const ct = await q<{ id: string }>(
      db()
        .from("contactos")
        .upsert(
          { empresa_id: eid, canal_tipo: tel ? "whatsapp" : "manual", id_externo: tel || crypto.randomUUID(), nombre: texto(f, "nombre"), telefono: tel ? `+${tel}` : null },
          { onConflict: "empresa_id,canal_tipo,id_externo" },
        )
        .select("id")
        .single(),
    );
    // Cargado por el equipo: sin seña online.
    const { error } = await db()
      .from("turnos")
      .insert({
        empresa_id: eid,
        servicio_id: sv.id,
        profesional_id: texto(f, "profesional_id"),
        contacto_id: ct.id,
        inicio: inicio.toISOString(),
        fin: new Date(inicio.getTime() + sv.duracion_min * 60_000).toISOString(),
        estado: "confirmado",
        notas: texto(f, "notas") || null,
      });
    if (error) return mal(error.code === "23P01" ? "Ese profesional ya tiene un turno en ese horario." : error.message);
    await auditar(s, eid, "crear", "turno", "", { inicio: texto(f, "inicio") });
    return ok("Turno reservado.");
  });
}

export async function estadoTurno(eid: string, id: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "operar");
    const estado = texto(f, "estado");
    if (estado === "cancelado") await agenda.cancelar(await motor.empresa(eid), id);
    else if (["confirmado", "completado", "ausente"].includes(estado)) await q(db().from("turnos").update({ estado }).eq("id", id).eq("empresa_id", eid));
    else return ok("");
    await auditar(s, eid, "estado", "turno", id, { estado });
    return ok("Turno actualizado.");
  });
}

export async function guardarServicio(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const datos = {
      empresa_id: eid,
      nombre: texto(f, "nombre"),
      descripcion: texto(f, "descripcion"),
      duracion_min: Math.max(5, numero(f, "duracion_min") ?? 30),
      precio: numero(f, "precio"),
      sena_modo: ["opcional", "obligatoria"].includes(texto(f, "sena_modo")) ? texto(f, "sena_modo") : "no",
      sena_monto: numero(f, "sena_monto"),
      sena_porcentaje: numero(f, "sena_porcentaje"),
      activo: marcado(f, "activo"),
    };
    const id = texto(f, "id");
    if (id) await q(db().from("servicios").update(datos).eq("id", id).eq("empresa_id", eid));
    else await q(db().from("servicios").insert(datos));
    return ok("Servicio guardado.");
  });
}

export async function guardarProfesional(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const horario = horarioDesdeForm(f, "h_");
    const tieneHorario = Object.values(horario).some((x) => x.length);
    const datos = { empresa_id: eid, nombre: texto(f, "nombre"), sucursal_id: texto(f, "sucursal_id") || null, activo: marcado(f, "activo"), horario: tieneHorario ? horario : null };
    let id = texto(f, "id");
    if (id) await q(db().from("profesionales").update(datos).eq("id", id).eq("empresa_id", eid));
    else id = (await q<{ id: string }>(db().from("profesionales").insert(datos).select("id").single())).id;
    const servicios = [...f.keys()].filter((k) => k.startsWith("sv_")).map((k) => k.slice(3));
    await q(db().from("profesional_servicios").delete().eq("profesional_id", id));
    if (servicios.length) await q(db().from("profesional_servicios").insert(servicios.map((sv) => ({ profesional_id: id, servicio_id: sv }))));
    return ok("Profesional guardado.");
  });
}

export async function guardarSucursal(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const [lat, lng] = texto(f, "coords").split(",").map((x) => Number(x.trim()));
    const datos = { empresa_id: eid, nombre: texto(f, "nombre"), direccion: texto(f, "direccion"), lat: Number.isFinite(lat) ? lat : null, lng: Number.isFinite(lng) ? lng : null };
    const id = texto(f, "id");
    if (id) await q(db().from("sucursales").update(datos).eq("id", id).eq("empresa_id", eid));
    else await q(db().from("sucursales").insert(datos));
    return ok("Sucursal guardada.");
  });
}

export async function crearBloqueo(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const tz = (await motor.empresa(eid)).zona_horaria;
    const ini = parsearLocal(texto(f, "inicio"), tz);
    const fin = parsearLocal(texto(f, "fin"), tz);
    if (fin <= ini) return mal("El fin tiene que ser posterior al inicio.");
    await q(db().from("bloqueos").insert({ empresa_id: eid, profesional_id: texto(f, "profesional_id") || null, inicio: ini.toISOString(), fin: fin.toISOString(), motivo: texto(f, "motivo") }));
    return ok("Bloqueo agregado.");
  });
}

export async function borrar(eid: string, tabla: "servicios" | "profesionales" | "sucursales" | "bloqueos", id: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    if (!["servicios", "profesionales", "sucursales", "bloqueos"].includes(tabla)) return mal("No permitido.");
    await q(db().from(tabla).delete().eq("id", id).eq("empresa_id", eid));
    return ok("Borrado.");
  });
}
