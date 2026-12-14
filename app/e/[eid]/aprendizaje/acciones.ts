"use server";
import { auditar, exigir } from "@/lib/auth";
import { type Resultado, intentar, mal, ok, texto } from "@/lib/acciones";
import { db, q } from "@/lib/db";
import { lineas } from "@/lib/formato";
import { HAIKU, json, texto as textoIA } from "@/lib/ia/claude";
import * as motor from "@/lib/motor";

export async function responder(eid: string, id: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const respuesta = texto(f, "respuesta");
    if (!respuesta) return mal("Escribí la respuesta.");
    const p = await q<any>(db().from("aprendizaje").select("*").eq("id", id).eq("empresa_id", eid).maybeSingle());
    if (!p) return mal("Pregunta inexistente.");
    if (p.bot_id) {
      const b = await motor.bot(p.bot_id);
      let info = b.info_negocio;
      if (!info.includes("## Preguntas frecuentes")) info += "\n\n## Preguntas frecuentes";
      info += `\nP: ${p.pregunta}\nR: ${respuesta}`;
      await q(db().from("bots").update({ info_negocio: info }).eq("id", b.id));
    }
    await q(db().from("aprendizaje").update({ respuesta, estado: "respondida" }).eq("id", id));
    await auditar(s, eid, "enseñar", "aprendizaje", id);
    return ok("Listo, el bot ya lo sabe.");
  });
}

export async function descartar(eid: string, id: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    await q(db().from("aprendizaje").update({ estado: "descartada" }).eq("id", id).eq("empresa_id", eid));
    return ok("Descartada.");
  });
}

export async function crearEscenario(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    await q(db().from("escenarios").insert({ empresa_id: eid, bot_id: texto(f, "bot_id"), nombre: texto(f, "nombre"), mensajes: lineas(texto(f, "mensajes")), criterio: texto(f, "criterio") }));
    return ok("Escenario guardado.");
  });
}

export async function borrarEscenario(eid: string, id: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    await q(db().from("escenarios").delete().eq("id", id).eq("empresa_id", eid));
    return ok("Escenario borrado.");
  });
}

/** Corre un escenario en una conversación de prueba aislada y lo evalúa con IA. */
export async function correr(eid: string, id: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const e = await q<any>(db().from("escenarios").select("*").eq("id", id).eq("empresa_id", eid).maybeSingle());
    if (!e) return mal("Escenario inexistente.");
    const b = await motor.bot(e.bot_id);
    const conv = await motor.conversacionPrueba(b, `escenario-${id}`, true);
    for (const m of e.mensajes ?? []) await motor.probar(conv, m);
    const transcripcion = await motor.transcripcion(conv.id, 100);
    const veredicto = await textoIA(
      eid,
      b.id,
      HAIKU,
      'Evaluás si un chatbot de atención cumplió lo esperado en una prueba. Respondé SOLO un JSON: {"aprobado": true|false, "explicacion": "una oración"}.',
      `Lo esperado: ${e.criterio}\n\nConversación:\n${transcripcion}`,
      500,
    );
    const v = json<{ aprobado?: boolean; explicacion?: string }>(veredicto, { aprobado: false, explicacion: veredicto });
    await q(db().from("escenarios").update({ ultimo_resultado: { ...v, transcripcion }, ultima_corrida: new Date().toISOString() }).eq("id", id));
    await db().from("conversaciones").delete().eq("id", conv.id);
    return v.aprobado ? ok(`✓ Aprobado — ${v.explicacion}`) : mal(`✗ No cumple — ${v.explicacion}`);
  });
}
