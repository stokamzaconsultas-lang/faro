// Tareas programadas. Supabase (pg_cron + pg_net) llama a /api/cron cada minuto.
import "server-only";
import { db, q } from "./db";
import { HAIKU, json, texto as textoIA } from "./ia/claude";
import { estable } from "./ia/prompt";
import * as motor from "./motor";
import { WhatsApp } from "./meta/whatsapp";
import type { Bot, Conversacion, Empresa } from "./tipos";
import { lista } from "./tipos";
import { formato } from "./tiempo";

const H = 3600_000;
const iso = (ms: number) => new Date(Date.now() + ms).toISOString();

export async function ejecutar(): Promise<string[]> {
  const informe: string[] = [];
  const tareas: [string, () => Promise<number>][] = [
    ["pagos_vencidos", vencerPagos],
    ["recordatorios", recordatorios],
    ["encuestas", encuestas],
    ["seguimientos", seguimientos],
    ["retorno_bot", retornoBot],
    ["campanas", campanas],
    ["temas", temas],
    ["cerrar_inactivas", cerrarInactivas],
  ];
  if (new Date().getUTCMinutes() === 7) tareas.push(["retencion", retencion]);
  for (const [nombre, f] of tareas) {
    try {
      informe.push(`${nombre}: ${await f()}`);
    } catch (e: any) {
      console.error(`[cron ${nombre}]`, e.message);
      informe.push(`${nombre}: error`);
    }
  }
  return informe;
}

async function empresas(): Promise<Map<string, Empresa>> {
  const v = await q<Empresa[]>(db().from("empresas").select("*").eq("activa", true));
  return new Map(v.map((e) => [e.id, e]));
}

/** Bot de la conversación o, si no hay, el primero activo de la empresa. */
async function botDe(empresa: string, convBot: string | null): Promise<Bot | null> {
  if (convBot) {
    const b = await motor.bot(convBot).catch(() => null);
    if (b) return b;
  }
  return q<Bot | null>(db().from("bots").select("*").eq("empresa_id", empresa).eq("activo", true).order("creado").limit(1).maybeSingle());
}

async function vencerPagos(): Promise<number> {
  const limite = iso(-2 * H);
  const vencidos = await q<any[]>(db().from("turnos").update({ estado: "cancelado", notas: "Seña no pagada a tiempo" }).eq("estado", "pendiente_pago").lt("creado", limite).select("id"));
  await q(db().from("pagos").update({ estado: "vencido" }).eq("estado", "pendiente").lt("creado", limite));
  return vencidos.length;
}

async function recordatorios(): Promise<number> {
  const emps = await empresas();
  const turnos = await q<any[]>(
    db()
      .from("turnos")
      .select("id,empresa_id,contacto_id,inicio,servicios(nombre),contactos(nombre)")
      .eq("estado", "confirmado")
      .eq("recordatorio_enviado", false)
      .gte("inicio", iso(20 * H))
      .lte("inicio", iso(26 * H))
      .limit(50),
  );
  let n = 0;
  for (const t of turnos) {
    const e = emps.get(t.empresa_id);
    if (!e || !t.contacto_id) continue;
    const nombre = t.contactos?.nombre ?? "";
    const servicio = t.servicios?.nombre ?? "tu turno";
    const inicio = new Date(t.inicio);
    const [fecha, hora] = [formato(inicio, e.zona_horaria, "dia"), formato(inicio, e.zona_horaria, "hora")];
    const texto = `¡Hola${nombre ? ` ${nombre}` : ""}! Te recordamos tu turno de *${servicio}* mañana ${fecha} a las ${hora}. ¿Nos confirmás que venís? Si no podés, avisanos y lo reprogramamos 🙌`;
    // Se marca primero para no repetir si el envío falla de forma persistente.
    await q(db().from("turnos").update({ recordatorio_enviado: true }).eq("id", t.id));
    try {
      await motor.enviarProactivo(e.id, t.contacto_id, texto, "recordatorio", [nombre, servicio, fecha, hora]);
      n++;
    } catch (err: any) {
      console.error("[recordatorio]", err.message);
    }
  }
  return n;
}

async function encuestas(): Promise<number> {
  const emps = await empresas();
  const terminados = await q<any[]>(db().from("turnos").update({ estado: "completado" }).eq("estado", "confirmado").lt("fin", new Date().toISOString()).select());
  const entregados = await q<any[]>(db().from("pedidos").select("*").eq("estado", "entregado").eq("encuesta_enviada", false).limit(30));
  const candidatos = [
    ...terminados.filter((t) => !t.encuesta_enviada).map((t) => ({ tabla: "turnos", ...t })),
    ...entregados.map((p) => ({ tabla: "pedidos", ...p })),
  ];
  let n = 0;
  for (const c of candidatos) {
    await q(db().from(c.tabla).update({ encuesta_enviada: true }).eq("id", c.id));
    const e = emps.get(c.empresa_id);
    if (!e || !c.contacto_id) continue;
    const convBot = c.conversacion_id ? (await motor.conversacion(c.conversacion_id).catch(() => null))?.bot_id ?? null : null;
    const b = await botDe(c.empresa_id, convBot);
    if (!b?.encuesta?.activo) continue;
    const texto = `¡Gracias por elegir ${e.nombre}! ¿Cómo calificarías tu experiencia del 1 al 5? (respondé solo con el número)`;
    try {
      await motor.enviarProactivo(e.id, c.contacto_id, texto, "encuesta", [e.nombre]);
      await q(db().from("encuestas").insert({ empresa_id: e.id, contacto_id: c.contacto_id, conversacion_id: c.conversacion_id, referencia_tipo: c.tabla === "turnos" ? "turno" : "pedido", referencia_id: c.id }));
      n++;
    } catch {}
  }
  return n;
}

async function seguimientos(): Promise<number> {
  const leads = await q<any[]>(
    db()
      .from("leads")
      .select("id,empresa_id,bot_id,contacto_id,conversacion_id,seguimientos,actualizado,contactos(nombre,ultimo_mensaje)")
      .eq("estado", "nuevo")
      .lte("proximo_seguimiento", new Date().toISOString())
      .limit(20),
  );
  let n = 0;
  for (const l of leads) {
    const b = await botDe(l.empresa_id, l.bot_id);
    const horas: number[] = b?.seguimiento?.horas ?? [];
    const hechos: number = l.seguimientos ?? 0;
    // Si el cliente volvió a escribir después del último contacto, no hace falta seguimiento.
    const respondio = l.contactos?.ultimo_mensaje && l.contactos.ultimo_mensaje > l.actualizado;
    if (!b?.seguimiento?.activo || respondio || hechos >= horas.length) {
      await q(db().from("leads").update({ proximo_seguimiento: null }).eq("id", l.id));
      continue;
    }
    const nombre = l.contactos?.nombre ?? "";
    let texto = (b.seguimiento.mensaje ?? "").trim().replace("{nombre}", nombre);
    if (!texto && l.conversacion_id) {
      const e = await motor.empresa(b.empresa_id);
      texto = await textoIA(
        e.id,
        b.id,
        b.modelo,
        estable(b, e),
        `Conversación previa:\n${await motor.transcripcion(l.conversacion_id, 20)}\n\nEl cliente dejó de responder. Escribí un mensaje breve y amable de seguimiento (1-2 oraciones), sin presionar, retomando lo que le interesaba. Solo el texto.`,
        800,
      ).catch(() => "¡Hola! ¿Pudiste ver lo que charlamos? Si tenés alguna duda, escribime 🙂");
    }
    if (!texto) continue;
    const proximo = horas[hechos + 1] !== undefined ? iso((horas[hechos + 1] - horas[hechos]) * H) : null;
    await q(db().from("leads").update({ seguimientos: hechos + 1, proximo_seguimiento: proximo }).eq("id", l.id));
    try {
      await motor.enviarProactivo(l.empresa_id, l.contacto_id, texto, "seguimiento", [nombre]);
      n++;
    } catch (e: any) {
      console.error("[seguimiento]", e.message);
    }
  }
  return n;
}

async function retornoBot(): Promise<number> {
  const convs = await q<Conversacion[]>(db().from("conversaciones").select("*").eq("estado", "humano").lt("ultimo_mensaje", iso(-H)).limit(100));
  const horasPorBot = new Map<string, number>();
  let n = 0;
  for (const c of convs) {
    if (!c.bot_id) continue;
    if (!horasPorBot.has(c.bot_id)) horasPorBot.set(c.bot_id, Number((await motor.bot(c.bot_id).catch(() => null))?.derivacion?.horas_retorno_bot ?? 12));
    const horas = horasPorBot.get(c.bot_id)!;
    const ref = new Date(c.ultimo_humano ?? c.derivada_en ?? c.creada).getTime();
    if (horas > 0 && Date.now() - ref > horas * H) {
      await q(db().from("conversaciones").update({ estado: "bot", sugerencia: null }).eq("id", c.id));
      n++;
    }
  }
  return n;
}

async function campanas(): Promise<number> {
  // Arrancar las programadas.
  for (const c of await q<any[]>(db().from("campanas").select("*").eq("estado", "programada").lte("programada_para", new Date().toISOString()))) {
    const canal = await motor.canal(c.canal_id);
    let consulta = db().from("contactos").select("id").eq("empresa_id", c.empresa_id).eq("canal_tipo", canal.tipo).eq("baja_marketing", false).eq("bloqueado", false);
    const etiquetas = lista(c.segmento?.etiquetas);
    if (etiquetas.length) consulta = consulta.contains("etiquetas", etiquetas);
    const contactos = await q<{ id: string }[]>(consulta.limit(10000));
    const filas = contactos.map((x) => ({ campana_id: c.id, contacto_id: x.id }));
    for (let i = 0; i < filas.length; i += 500) {
      await q(db().from("campana_envios").upsert(filas.slice(i, i + 500), { onConflict: "campana_id,contacto_id", ignoreDuplicates: true }));
    }
    await q(db().from("campanas").update({ estado: "enviando", total: filas.length }).eq("id", c.id));
  }
  // Enviar un lote por minuto de cada campaña en curso.
  let n = 0;
  for (const c of await q<any[]>(db().from("campanas").select("*").eq("estado", "enviando"))) {
    const canal = await motor.canal(c.canal_id);
    const wa = new WhatsApp(canal.id_externo, await motor.tokenCanal(canal));
    const pendientes = await q<any[]>(db().from("campana_envios").select("id,contacto_id,contactos(id_externo,nombre)").eq("campana_id", c.id).eq("estado", "pendiente").limit(40));
    if (!pendientes.length) {
      await q(db().from("campanas").update({ estado: "terminada" }).eq("id", c.id));
      continue;
    }
    let ok = c.enviados ?? 0;
    let mal = c.fallidos ?? 0;
    for (const p of pendientes) {
      const nombre = p.contactos?.nombre ?? "";
      const vars = lista(c.variables).map((v) => v.replace("{nombre}", nombre));
      try {
        const metaId = await wa.plantilla(p.contactos?.id_externo, c.plantilla, c.idioma, vars);
        ok++;
        await q(db().from("campana_envios").update({ estado: "enviado", meta_id: metaId, enviado: new Date().toISOString() }).eq("id", p.id));
      } catch (e: any) {
        mal++;
        await q(db().from("campana_envios").update({ estado: "fallido", error: e.message }).eq("id", p.id));
      }
      n++;
    }
    await q(db().from("campanas").update({ enviados: ok, fallidos: mal }).eq("id", c.id));
  }
  return n;
}

/** Clasifica el tema de conversaciones terminadas y actualiza la memoria larga del contacto. */
async function temas(): Promise<number> {
  const convs = await q<Conversacion[]>(
    db().from("conversaciones").select("*").is("tema", null).eq("es_prueba", false).lt("ultimo_mensaje", iso(-30 * 60_000)).gt("ultimo_mensaje", iso(-7 * 24 * H)).limit(8),
  );
  let n = 0;
  for (const c of convs) {
    const t = await motor.transcripcion(c.id, 40);
    if (!t.split("\n").some((l) => l.startsWith("Cliente:"))) {
      await q(db().from("conversaciones").update({ tema: "sin consulta" }).eq("id", c.id));
      continue;
    }
    const previos = await q<{ tema: string }[]>(db().from("conversaciones").select("tema").eq("empresa_id", c.empresa_id).not("tema", "is", null).order("ultimo_mensaje", { ascending: false }).limit(200));
    const existentes = [...new Set(previos.map((p) => p.tema))].sort();
    const r = await textoIA(
      c.empresa_id,
      c.bot_id,
      HAIKU,
      'Clasificás conversaciones de atención al cliente. Respondé SOLO un JSON: {"tema": "...", "resumen": "..."}. tema: 1 a 3 palabras en minúscula (reusá uno de los temas existentes si corresponde). resumen: una oración con lo importante del cliente para recordarlo en el futuro.',
      `Temas existentes: ${existentes.join(", ") || "(ninguno)"}\n\nConversación:\n${t}`,
      400,
    );
    const v = json<{ tema?: string; resumen?: string }>(r, { tema: "otros" });
    await q(db().from("conversaciones").update({ tema: String(v.tema ?? "otros").toLowerCase().slice(0, 40) }).eq("id", c.id));
    if (v.resumen) {
      const ct = await motor.contacto(c.contacto_id);
      const memoria = `${ct.resumen ?? ""} ${v.resumen}`.trim().slice(-800);
      await q(db().from("contactos").update({ resumen: memoria }).eq("id", ct.id));
    }
    n++;
  }
  return n;
}

async function cerrarInactivas(): Promise<number> {
  const r = await q<any[]>(db().from("conversaciones").update({ estado: "cerrada" }).eq("estado", "bot").eq("es_prueba", false).lt("ultimo_mensaje", iso(-72 * H)).select("id"));
  return r.length;
}

async function retencion(): Promise<number> {
  let n = 0;
  for (const e of (await empresas()).values()) {
    if (!e.retencion_meses) continue;
    await q(db().from("conversaciones").delete().eq("empresa_id", e.id).lt("ultimo_mensaje", iso(-30 * e.retencion_meses * 24 * H)));
    n++;
  }
  return n;
}
