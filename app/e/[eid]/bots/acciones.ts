"use server";
import { auditar, exigir } from "@/lib/auth";
import { type Resultado, intentar, mal, marcado, numero, ok, texto } from "@/lib/acciones";
import { config } from "@/lib/config";
import { db, q } from "@/lib/db";
import { lineas } from "@/lib/formato";
import { HAIKU, MODELOS } from "@/lib/ia/claude";
import * as motor from "@/lib/motor";
import { crearDesdePlantilla } from "@/lib/plantillas";
import type { Bot } from "@/lib/tipos";

async function botDe(eid: string, bid: string): Promise<Bot> {
  const b = await q<Bot | null>(db().from("bots").select("*").eq("id", bid).eq("empresa_id", eid).maybeSingle());
  if (!b) throw new Error("Bot inexistente.");
  return b;
}

export async function crear(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const emp = await motor.empresa(eid);
    const id = await crearDesdePlantilla(eid, emp.nombre, texto(f, "plantilla") || "general", texto(f, "nombre"));
    await auditar(s, eid, "crear", "bot", id);
    return ok("Bot creado.", { ir: `/e/${eid}/bots/${id}` });
  });
}

export async function duplicar(eid: string, bid: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const { id: _id, creado: _c, ...resto } = (await botDe(eid, bid)) as any;
    delete resto.actualizado;
    const nuevo = await q<{ id: string }>(db().from("bots").insert({ ...resto, nombre: `${resto.nombre} (copia)`, version: 1 }).select("id").single());
    return ok("Duplicado.", { ir: `/e/${eid}/bots/${nuevo.id}` });
  });
}

export async function borrar(eid: string, bid: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    await q(db().from("bots").delete().eq("id", bid).eq("empresa_id", eid));
    await auditar(s, eid, "borrar", "bot", bid);
    return ok("Bot borrado.", { ir: `/e/${eid}/bots` });
  });
}

function ejemplosDesdeTexto(t: string): { cliente: string; bot: string }[] {
  const out: { cliente: string; bot: string }[] = [];
  for (const bloque of t.replace(/\r\n/g, "\n").split(/\n\s*\n/)) {
    let cliente = "";
    let bot = "";
    for (const l of bloque.split("\n")) {
      if (l.startsWith("Cliente:")) cliente = l.slice(8).trim();
      else if (l.startsWith("Bot:")) bot = l.slice(4).trim();
      else if (bot) bot += `\n${l.trim()}`;
    }
    if (cliente && bot) out.push({ cliente, bot });
  }
  return out;
}

export async function guardar(eid: string, bid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const b = await botDe(eid, bid);
    // La configuración previa queda como versión.
    await db().from("bot_versiones").insert({ bot_id: bid, version: b.version, config: b, autor_id: s.usuarioId });
    const n = (k: string, d: number) => numero(f, k) ?? d;
    const modelo = MODELOS.map((m) => m[0]).find((m) => m === texto(f, "modelo")) ?? HAIKU;
    const esfuerzo = ["low", "medium", "high"].includes(texto(f, "esfuerzo")) ? texto(f, "esfuerzo") : "low";
    const herramientas = {
      ...b.herramientas,
      derivar: marcado(f, "h_derivar"),
      leads: { activo: marcado(f, "h_leads"), campos: lineas(texto(f, "h_leads_campos")) },
      agenda: marcado(f, "h_agenda"),
      catalogo: marcado(f, "h_catalogo"),
      pedidos: marcado(f, "h_pedidos"),
      ubicacion: marcado(f, "h_ubicacion"),
      comentarios: { activo: marcado(f, "c_activo"), responder_publico: marcado(f, "c_publico"), palabras: lineas(texto(f, "c_palabras")), mensaje_dm: texto(f, "c_mensaje") },
    };
    const tope = numero(f, "tope");
    await q(
      db()
        .from("bots")
        .update({
          nombre: texto(f, "nombre"),
          nombre_asistente: texto(f, "nombre_asistente"),
          presentacion: texto(f, "presentacion"),
          mensaje_bienvenida: texto(f, "mensaje_bienvenida"),
          revela_ia: marcado(f, "revela_ia"),
          activo: marcado(f, "activo"),
          estilo: { formalidad: n("formalidad", 3), venta: n("venta", 2), trato: texto(f, "trato"), emojis: texto(f, "emojis"), largo: texto(f, "largo") },
          idioma: texto(f, "idioma") || "auto",
          info_negocio: texto(f, "info_negocio"),
          instrucciones: texto(f, "instrucciones"),
          reglas: lineas(texto(f, "reglas")),
          temas_sensibles: lineas(texto(f, "temas_sensibles")),
          ejemplos: ejemplosDesdeTexto(texto(f, "ejemplos")),
          herramientas,
          derivacion: {
            pedido: marcado(f, "d_pedido"),
            no_sabe: marcado(f, "d_no_sabe"),
            enojo: marcado(f, "d_enojo"),
            sensibles: marcado(f, "d_sensibles"),
            lead_caliente: marcado(f, "d_lead_caliente"),
            copiloto: marcado(f, "d_copiloto"),
            horas_retorno_bot: n("horas_retorno_bot", 12),
          },
          naturalidad: { agrupar_seg: Math.min(Math.max(n("agrupar_seg", 6), 0), 20), leido: marcado(f, "leido"), escribiendo: marcado(f, "escribiendo"), partir: marcado(f, "partir") },
          audio: { responder_con_audio: marcado(f, "audio"), voz_id: texto(f, "voz_id") || b.audio?.voz_id || null },
          seguimiento: {
            activo: marcado(f, "s_activo"),
            horas: texto(f, "s_horas")
              .split(",")
              .map((x) => Number(x.trim()))
              .filter((x) => x > 0),
            mensaje: texto(f, "s_mensaje"),
          },
          encuesta: { activo: marcado(f, "e_activo"), link_resena: texto(f, "e_link") },
          modelo,
          esfuerzo,
          tope_mensual_usd: tope && tope > 0 ? tope : null,
          accion_tope: texto(f, "accion_tope") === "derivar" ? "derivar" : "modelo_barato",
          version: b.version + 1,
        })
        .eq("id", bid),
    );
    await auditar(s, eid, "editar", "bot", bid, { version: b.version + 1 });
    return ok(`Guardado como versión ${b.version + 1}. Ya podés probarlo.`);
  });
}

export async function restaurar(eid: string, bid: string, version: number, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const actual = await botDe(eid, bid);
    const v = await q<any>(db().from("bot_versiones").select("config").eq("bot_id", bid).eq("version", version).maybeSingle());
    if (!v) return mal("Versión inexistente.");
    await db().from("bot_versiones").insert({ bot_id: bid, version: actual.version, config: actual, autor_id: s.usuarioId });
    const { id: _i, empresa_id: _e, creado: _c, actualizado: _a, ...config } = v.config;
    await q(db().from("bots").update({ ...config, version: actual.version + 1 }).eq("id", bid));
    await auditar(s, eid, "restaurar", "bot", bid, { version });
    return ok(`Restaurada la versión ${version}.`);
  });
}

export async function probar(eid: string, bid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    if (!config.anthropicApiKey) return mal("Falta configurar ANTHROPIC_API_KEY en el servidor para que el bot pueda responder.");
    const conv = await motor.conversacionPrueba(await botDe(eid, bid), s.usuarioId, false);
    await motor.probar(conv, texto(f, "texto"));
    return ok("");
  });
}

export async function reiniciarPrueba(eid: string, bid: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    await motor.conversacionPrueba(await botDe(eid, bid), s.usuarioId, true);
    return ok("Conversación reiniciada.");
  });
}
