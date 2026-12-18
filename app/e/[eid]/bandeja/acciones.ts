"use server";
import { auditar, exigir } from "@/lib/auth";
import { type Resultado, intentar, mal, marcado, ok, texto } from "@/lib/acciones";
import { db, q } from "@/lib/db";
import { lineas } from "@/lib/formato";
import * as motor from "@/lib/motor";
import type { Mensaje } from "@/lib/tipos";

async function convDe(eid: string, cid: string) {
  const c = await q<any>(db().from("conversaciones").select("*").eq("id", cid).eq("empresa_id", eid).maybeSingle());
  if (!c) throw new Error("Conversación inexistente.");
  return c;
}

export async function enviar(eid: string, cid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "operar");
    await convDe(eid, cid);
    const t = texto(f, "texto");
    const archivo = f.get("archivo");
    if (archivo instanceof File && archivo.size > 0) {
      if (archivo.size > 4_000_000) return mal("El archivo pesa más de 4 MB.");
      const mime = archivo.type || "application/octet-stream";
      await motor.enviarArchivoHumano(cid, await archivo.arrayBuffer(), mime, archivo.name || "archivo", t, s.usuarioId);
      return ok("Enviado.");
    }
    if (!t) return mal("Escribí un mensaje o adjuntá un archivo.");
    await motor.enviarHumano(cid, t, s.usuarioId);
    return ok("Enviado.");
  });
}

export async function accion(eid: string, cid: string, cual: "tomar" | "liberar" | "cerrar" | "resumir" | "sugerir", _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "operar");
    const c = await convDe(eid, cid);
    const ahora = new Date().toISOString();
    if (cual === "tomar") {
      await q(db().from("conversaciones").update({ estado: "humano", asignado_a: s.usuarioId, derivada_en: c.derivada_en ?? ahora, ultimo_humano: ahora }).eq("id", cid));
      if (!c.resumen) await motor.resumir(cid).catch(() => {});
    } else if (cual === "liberar") {
      await q(db().from("conversaciones").update({ estado: "bot", sugerencia: null }).eq("id", cid));
    } else if (cual === "cerrar") {
      await q(db().from("conversaciones").update({ estado: "cerrada", sugerencia: null }).eq("id", cid));
    } else if (cual === "resumir") {
      await motor.resumir(cid);
    } else {
      await motor.copiloto(cid);
    }
    await auditar(s, eid, cual, "conversacion", cid);
    return ok({ tomar: "Tomaste el chat.", liberar: "El bot vuelve a atender.", cerrar: "Chat cerrado.", resumir: "Resumen actualizado.", sugerir: "Sugerencia lista." }[cual]);
  });
}

export async function nota(eid: string, cid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "operar");
    await convDe(eid, cid);
    await q(db().from("notas").insert({ conversacion_id: cid, empresa_id: eid, autor_id: s.usuarioId, texto: texto(f, "texto") }));
    return ok("Nota agregada.");
  });
}

const separar = (t: string) =>
  t
    .split(",")
    .map((x) => x.trim().toLowerCase())
    .filter(Boolean);

export async function etiquetasYAsignacion(eid: string, cid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "operar");
    await convDe(eid, cid);
    await q(db().from("conversaciones").update({ etiquetas: separar(texto(f, "etiquetas")), asignado_a: texto(f, "usuario") || null }).eq("id", cid));
    return ok("Guardado.");
  });
}

export async function calificar(eid: string, mid: number, valor: 1 | -1): Promise<void> {
  await exigir(eid, "operar");
  const m = await q<Mensaje | null>(db().from("mensajes").select("*").eq("id", mid).eq("empresa_id", eid).maybeSingle());
  if (!m) return;
  await q(db().from("mensajes").update({ calificacion: valor }).eq("id", mid));
  // Las respuestas buenas se suman como ejemplo del bot (máx. 12, las más nuevas).
  if (valor !== 1 || !m.texto) return;
  const conv = await motor.conversacion(m.conversacion_id);
  if (!conv.bot_id) return;
  const previo = await q<Mensaje | null>(
    db().from("mensajes").select("*").eq("conversacion_id", m.conversacion_id).eq("autor", "cliente").lt("id", mid).order("id", { ascending: false }).limit(1).maybeSingle(),
  );
  if (!previo?.texto) return;
  const b = await motor.bot(conv.bot_id);
  const ejemplos = [...(b.ejemplos ?? [])];
  if (ejemplos.some((e) => e.bot === m.texto)) return;
  ejemplos.push({ cliente: previo.texto, bot: m.texto });
  await q(db().from("bots").update({ ejemplos: ejemplos.slice(-12) }).eq("id", b.id));
}

export async function guardarContacto(eid: string, id: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "operar");
    const ficha: Record<string, string> = {};
    for (const l of lineas(texto(f, "ficha"))) {
      const i = l.indexOf(":");
      if (i > 0) ficha[l.slice(0, i).trim()] = l.slice(i + 1).trim();
    }
    await q(
      db()
        .from("contactos")
        .update({
          nombre: texto(f, "nombre") || null,
          email: texto(f, "email") || null,
          telefono: texto(f, "telefono") || null,
          etiquetas: separar(texto(f, "etiquetas")),
          ficha,
          baja_marketing: marcado(f, "baja_marketing"),
          bloqueado: marcado(f, "bloqueado"),
        })
        .eq("id", id)
        .eq("empresa_id", eid),
    );
    await auditar(s, eid, "editar", "contacto", id);
    return ok("Ficha guardada.");
  });
}
