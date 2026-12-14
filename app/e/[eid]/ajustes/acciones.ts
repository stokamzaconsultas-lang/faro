"use server";
import { horarioDesdeForm } from "@/components/Horario";
import { auditar, claveAleatoria, crearUsuario, exigir, resetearClave } from "@/lib/auth";
import { type Resultado, intentar, mal, numero, ok, texto } from "@/lib/acciones";
import { db, q, urlPublica } from "@/lib/db";
import { lineas } from "@/lib/formato";

export async function guardarDatos(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const cambios = {
      nombre: texto(f, "nombre"),
      rubro: texto(f, "rubro"),
      pais: texto(f, "pais"),
      moneda: texto(f, "moneda"),
      zona_horaria: texto(f, "zona_horaria"),
      limite_mensajes_min: numero(f, "limite_mensajes_min") ?? 20,
      notificar_email: texto(f, "notificar_email") || null,
      notificar_whatsapp: texto(f, "notificar_whatsapp").replace(/\D/g, "") || null,
      retencion_meses: numero(f, "retencion_meses"),
    };
    await q(db().from("empresas").update(cambios).eq("id", eid));
    await auditar(s, eid, "editar", "empresa", eid, cambios);
    return ok("Datos guardados.");
  });
}

export async function guardarHorario(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const feriados = lineas(texto(f, "feriados")).filter((l) => /^\d{4}-\d{2}-\d{2}$/.test(l));
    await q(db().from("empresas").update({ horario: horarioDesdeForm(f), feriados }).eq("id", eid));
    await auditar(s, eid, "editar", "horario", eid);
    return ok("Horario guardado.");
  });
}

const ROLES = ["admin", "agente", "lectura"];

export async function sumarMiembro(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const email = texto(f, "email").toLowerCase();
    const rol = ROLES.includes(texto(f, "rol")) ? texto(f, "rol") : "agente";
    const existente = await q<{ id: string } | null>(db().from("perfiles").select("id").eq("email", email).maybeSingle());
    let uid = existente?.id;
    let clave: string | null = null;
    if (!uid) {
      clave = claveAleatoria();
      uid = await crearUsuario(email, clave, texto(f, "nombre"));
    }
    await q(db().from("membresias").upsert({ empresa_id: eid, usuario_id: uid, rol }, { onConflict: "empresa_id,usuario_id" }));
    await auditar(s, eid, "sumar", "miembro", uid, { email, rol });
    const url = (await urlPublica()) ?? "";
    return clave
      ? ok(`Listo. Pasale a ${email} estos datos: entra en ${url}/login con esta contraseña (puede cambiarla en Mi cuenta):`, { detalle: clave })
      : ok(`Listo: ${email} ya tenía cuenta y ahora es parte del equipo.`);
  });
}

export async function cambiarRol(eid: string, uid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const rol = texto(f, "rol");
    if (!ROLES.includes(rol)) return mal("Rol inválido.");
    if (uid === s.usuarioId && rol !== "admin" && !s.esSuperadmin) return mal("No podés quitarte el rol de administrador a vos mismo.");
    await q(db().from("membresias").update({ rol }).eq("empresa_id", eid).eq("usuario_id", uid));
    await auditar(s, eid, "cambiar_rol", "miembro", uid, { rol });
    return ok("Rol actualizado.");
  });
}

export async function quitarMiembro(eid: string, uid: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    if (uid === s.usuarioId) return mal("No podés quitarte a vos mismo.");
    await q(db().from("membresias").delete().eq("empresa_id", eid).eq("usuario_id", uid));
    await auditar(s, eid, "quitar", "miembro", uid);
    return ok("Quitado del equipo.");
  });
}

export async function nuevaClave(eid: string, uid: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const { count } = await db().from("membresias").select("usuario_id", { count: "exact", head: true }).eq("empresa_id", eid).eq("usuario_id", uid);
    if (!count) return mal("Esa persona no es parte del equipo.");
    const clave = claveAleatoria();
    await resetearClave(uid, clave);
    await auditar(s, eid, "resetear_clave", "miembro", uid);
    return ok("Contraseña nueva (pasásela a la persona; la puede cambiar en Mi cuenta):", { detalle: clave });
  });
}

export async function crearRapida(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const atajo = texto(f, "atajo").toLowerCase().replace(/[^a-z0-9_-]/g, "");
    if (!atajo || !texto(f, "texto")) return mal("Completá atajo y texto.");
    await q(db().from("respuestas_rapidas").insert({ empresa_id: eid, atajo, texto: texto(f, "texto") }));
    return ok("Respuesta rápida agregada.");
  });
}

export async function borrarRapida(eid: string, id: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    await q(db().from("respuestas_rapidas").delete().eq("id", id).eq("empresa_id", eid));
    return ok("Borrada.");
  });
}
