// Motor de conversaciones: recibe mensajes, decide quién responde y envía por el canal.
import "server-only";
import type Anthropic from "@anthropic-ai/sdk";
import { config } from "./config";
import { bajar, db, leerSecreto, q, rpc, subir, urlPublicaArchivo } from "./db";
import { HAIKU, registrarUso, texto as textoIA } from "./ia/claude";
import { contexto, estable } from "./ia/prompt";
import { nuevoContexto, responder, type Salida } from "./ia/turno";
import { costoTranscripcion, sintetizar, transcribir } from "./ia/voz";
import { MetaMensajeria } from "./meta/instagram";
import type { Comentario, Entrante, EstadoMensaje } from "./meta/tipos";
import { WhatsApp } from "./meta/whatsapp";
import { equipo, evento } from "./notificar";
import type { Bot, Canal, Contacto, Conversacion, Empresa, Mensaje } from "./tipos";
import { lista, nombreVisible } from "./tipos";

const esperar = (ms: number) => new Promise((r) => setTimeout(r, ms));
const ahora = () => new Date().toISOString();

// ---------- Carga de entidades ----------

async function una<T>(tabla: string, id: string, nombre: string): Promise<T> {
  const v = await q<T | null>(db().from(tabla).select("*").eq("id", id).maybeSingle());
  if (!v) throw new Error(`${nombre} inexistente`);
  return v;
}
export const empresa = (id: string) => una<Empresa>("empresas", id, "empresa");
export const bot = (id: string) => una<Bot>("bots", id, "bot");
export const conversacion = (id: string) => una<Conversacion>("conversaciones", id, "conversación");
export const contacto = (id: string) => una<Contacto>("contactos", id, "contacto");
export const canal = (id: string) => una<Canal>("canales", id, "canal");

export async function tokenCanal(c: Canal): Promise<string> {
  if (c.token_id) {
    const t = await leerSecreto(c.token_id);
    if (t) return t;
  }
  // Respaldo para el número de prueba de WhatsApp.
  if (config.whatsappToken) return config.whatsappToken;
  throw new Error(`el canal ${c.nombre} no tiene token`);
}

// ---------- Emisor (abstracción del canal de salida) ----------

export class Emisor {
  private constructor(
    private wa: WhatsApp | null,
    private meta: MetaMensajeria | null,
  ) {}

  static async de(c: Canal | null): Promise<Emisor> {
    if (!c) return new Emisor(null, null); // probador del panel: no envía, solo guarda
    const token = await tokenCanal(c);
    if (c.tipo === "whatsapp") return new Emisor(new WhatsApp(c.id_externo, token), null);
    if (c.tipo === "instagram" || c.tipo === "messenger") return new Emisor(null, new MetaMensajeria(c.tipo, c.id_externo, token));
    throw new Error(`canal ${c.tipo} sin envío implementado`);
  }

  get esWhatsApp() {
    return this.wa;
  }

  async leido(contacto: Contacto, metaId: string | null, escribiendo: boolean) {
    try {
      if (this.wa && metaId) await this.wa.leidoEscribiendo(metaId, escribiendo);
      if (this.meta) {
        await this.meta.accion(contacto.id_externo, "mark_seen");
        if (escribiendo) await this.meta.accion(contacto.id_externo, "typing_on");
      }
    } catch (e: any) {
      console.error("[leído]", e.message);
    }
  }

  async bajarMedia(id: string) {
    if (!this.wa) throw new Error("media sin URL");
    return this.wa.bajarMedia(id);
  }

  async audio(contacto: Contacto, mp3: ArrayBuffer, urlPublica: string): Promise<string | null> {
    if (this.wa) return this.wa.audio(contacto.id_externo, mp3);
    if (this.meta) return this.meta.adjunto(contacto.id_externo, "audio", urlPublica);
    return null;
  }

  /** Envía un archivo por link. En Instagram/Messenger el texto va en un mensaje aparte. */
  async archivo(contacto: Contacto, tipo: "imagen" | "audio" | "video" | "documento", url: string, nombre: string, texto: string): Promise<string | null> {
    const para = contacto.id_externo;
    if (this.wa) {
      if (tipo === "imagen") return this.wa.imagen(para, url, texto || undefined);
      if (tipo === "video") return this.wa.video(para, url, texto || undefined);
      if (tipo === "documento") return this.wa.documento(para, url, nombre, texto || undefined);
      const id = await this.wa.audioLink(para, url);
      if (texto) await this.wa.texto(para, texto);
      return id;
    }
    if (this.meta) {
      const id = await this.meta.adjunto(para, { imagen: "image", audio: "audio", video: "video", documento: "file" }[tipo], url);
      if (texto) await this.meta.texto(para, texto);
      return id;
    }
    return null;
  }

  async enviar(contacto: Contacto, s: Salida): Promise<string | null> {
    const para = contacto.id_externo;
    if (this.wa) {
      if (s.tipo === "texto") return this.wa.texto(para, s.texto);
      if (s.tipo === "opciones") return this.wa.opciones(para, s.texto, s.opciones);
      if (s.tipo === "imagen") return this.wa.imagen(para, s.url, s.texto);
      return this.wa.ubicacion(para, s.nombre, s.direccion, s.lat, s.lng);
    }
    if (this.meta) {
      if (s.tipo === "texto") return this.meta.texto(para, s.texto);
      if (s.tipo === "opciones") return this.meta.opciones(para, s.texto, s.opciones);
      if (s.tipo === "imagen") {
        const id = await this.meta.adjunto(para, "image", s.url);
        if (s.texto) await this.meta.texto(para, s.texto);
        return id;
      }
      return this.meta.texto(para, `📍 ${s.nombre}\n${s.direccion}\nhttps://maps.google.com/?q=${s.lat},${s.lng}`);
    }
    return null;
  }
}

// ---------- Recepción ----------

/** Guarda un mensaje entrante y devuelve la tarea de procesamiento (para correr en segundo plano). */
export async function recibir(e: Entrante): Promise<(() => Promise<void>) | null> {
  const c = await q<Canal | null>(db().from("canales").select("*").eq("tipo", e.canalTipo).eq("id_externo", e.canalExterno).eq("activo", true).maybeSingle());
  if (!c) {
    console.warn(`[motor] mensaje para canal desconocido ${e.canalTipo} ${e.canalExterno}`);
    return null;
  }
  const ct = await asegurarContacto(c, e);
  const conv = await asegurarConversacion(c, ct);
  const { data: insertados, error } = await db()
    .from("mensajes")
    .upsert(
      {
        conversacion_id: conv.id,
        empresa_id: c.empresa_id,
        direccion: e.eco ? "saliente" : "entrante",
        autor: e.eco ? "humano" : "cliente",
        tipo: e.tipo,
        texto: e.texto ?? null,
        media: e.media ?? null,
        datos: e.datos ?? null,
        meta_id: e.metaId,
      },
      { onConflict: "meta_id", ignoreDuplicates: true },
    )
    .select("id");
  if (error) throw new Error(error.message);
  const m = insertados?.[0];
  if (!m) return null; // duplicado (Meta reenvía webhooks) o eco de un mensaje que mandamos nosotros

  // La media se baja siempre (aunque no haya bot o atienda una persona), para verla y escucharla en la bandeja.
  const bajarMedia = async () => {
    if (e.media) await guardarMedia(c, conv.bot_id, m.id).catch((err) => console.error("[media]", err.message));
  };
  if (e.eco) {
    // Alguien del equipo respondió desde la app oficial: el chat pasa a modo humano.
    await q(db().from("conversaciones").update({ estado: "humano", ultimo_humano: ahora(), ultimo_mensaje: ahora() }).eq("id", conv.id));
    return e.media ? bajarMedia : null;
  }
  await q(db().from("conversaciones").update({ ultimo_cliente: ahora(), ultimo_mensaje: ahora(), no_leidos: conv.no_leidos + 1 }).eq("id", conv.id));
  await q(db().from("contactos").update({ ultimo_mensaje: ahora() }).eq("id", ct.id));
  return async () => {
    await bajarMedia();
    await procesar(conv.id, m.id, true);
  };
}

async function asegurarContacto(c: Canal, e: Pick<Entrante, "contactoExterno" | "nombre" | "telefono">): Promise<Contacto> {
  const existente = await q<Contacto | null>(
    db().from("contactos").select("*").eq("empresa_id", c.empresa_id).eq("canal_tipo", c.tipo).eq("id_externo", e.contactoExterno).maybeSingle(),
  );
  if (existente) return existente;
  let nombre = e.nombre ?? null;
  if (!nombre && c.tipo !== "whatsapp") {
    try {
      nombre = await new MetaMensajeria(c.tipo, c.id_externo, await tokenCanal(c)).perfil(e.contactoExterno);
    } catch {}
  }
  return q<Contacto>(
    db()
      .from("contactos")
      .upsert({ empresa_id: c.empresa_id, canal_tipo: c.tipo, id_externo: e.contactoExterno, nombre, telefono: e.telefono ?? null }, { onConflict: "empresa_id,canal_tipo,id_externo" })
      .select()
      .single(),
  );
}

/** Conversación abierta del contacto en ese canal; si no hay (o la última se cerró), crea una. */
async function asegurarConversacion(c: Canal, ct: Contacto): Promise<Conversacion> {
  const abierta = await q<Conversacion | null>(
    db().from("conversaciones").select("*").eq("contacto_id", ct.id).eq("canal_id", c.id).neq("estado", "cerrada").order("ultimo_mensaje", { ascending: false }).limit(1).maybeSingle(),
  );
  if (abierta) return abierta;
  return q<Conversacion>(db().from("conversaciones").insert({ empresa_id: c.empresa_id, bot_id: c.bot_id, canal_id: c.id, contacto_id: ct.id }).select().single());
}

export async function actualizarEstado(e: EstadoMensaje): Promise<void> {
  const estado = { sent: "enviado", delivered: "entregado", read: "leido", failed: "fallido" }[e.estado];
  if (!estado || !e.metaId) return;
  let consulta = db().from("mensajes").update({ estado, ...(e.error ? { error: e.error } : {}) }).eq("meta_id", e.metaId);
  // No retroceder de "leído" si los webhooks llegan desordenados.
  if (estado === "entregado" || estado === "enviado") consulta = consulta.neq("estado", "leido");
  await consulta;
}

// ---------- Procesamiento ----------

/** Procesa el mensaje `mensajeId`. `real` = viene de un canal (espera para agrupar). */
export async function procesar(convId: string, mensajeId: number, real: boolean): Promise<void> {
  let conv = await conversacion(convId);
  if (!conv.bot_id) return; // canal sin bot: lo atiende el equipo
  const b = await bot(conv.bot_id);
  const emp = await empresa(conv.empresa_id);
  const ct = await contacto(conv.contacto_id);
  const c = conv.canal_id ? await canal(conv.canal_id) : null;
  if (!b.activo || ct.bloqueado || !emp.activa) return;

  const msg = await una<Mensaje>("mensajes", String(mensajeId), "mensaje");
  const emisor = await Emisor.de(c);

  if (real && (b.naturalidad?.leido ?? true) && conv.estado === "bot") {
    await emisor.leido(ct, msg.meta_id, b.naturalidad?.escribiendo ?? true);
  }
  if (real) {
    // Anti-abuso: demasiados mensajes por minuto.
    const n = await rpc<number>("mensajes_ultimo_minuto", { p_conversacion: conv.id }).catch(() => 0);
    if (n > emp.limite_mensajes_min) {
      if (n === emp.limite_mensajes_min + 1) {
        await enviarYGuardar(emisor, conv, ct, { tipo: "texto", texto: "Estás enviando muchos mensajes seguidos. Esperá un momento y te respondo 🙏" }, "sistema");
      }
      return;
    }
    const recargado = await una<Mensaje>("mensajes", String(mensajeId), "mensaje");
    if (await comandos(emisor, emp, conv, ct, recargado)) return;
    if (await responderEncuesta(emisor, emp, b, conv, ct, recargado)) return;
  }

  // Modo humano: la IA no responde; vuelve sola si el equipo no contestó en X horas.
  if (conv.estado === "humano") {
    const horas = Number(b.derivacion?.horas_retorno_bot ?? 12);
    const referencia = new Date(conv.ultimo_humano ?? conv.derivada_en ?? conv.creada).getTime();
    if (horas > 0 && Date.now() - referencia > horas * 3600_000) {
      await q(db().from("conversaciones").update({ estado: "bot", sugerencia: null }).eq("id", conv.id));
      conv = { ...conv, estado: "bot" };
    } else {
      if (b.derivacion?.copiloto ?? true) await copiloto(conv.id).catch(() => {});
      return;
    }
  }
  if (conv.estado === "cerrada") await q(db().from("conversaciones").update({ estado: "bot" }).eq("id", conv.id));

  // Agrupar mensajes seguidos: si llega otro durante la espera, ese turno se encarga.
  if (real) {
    const espera = Math.min(Number(b.naturalidad?.agrupar_seg ?? 6), 20);
    if (espera > 0) {
      await esperar(espera * 1000);
      const ultimo = await q<{ id: number } | null>(
        db().from("mensajes").select("id").eq("conversacion_id", conv.id).eq("direccion", "entrante").order("id", { ascending: false }).limit(1).maybeSingle(),
      );
      if (ultimo && ultimo.id > mensajeId) return;
      if ((await conversacion(conv.id)).estado === "humano") return; // un humano tomó el chat
    }
  }

  // Tope de gasto mensual.
  let modelo = b.modelo;
  if (b.tope_mensual_usd && b.tope_mensual_usd > 0) {
    const gastado = Number(await rpc("costo_mes", { p_empresa: emp.id, p_bot: b.id }).catch(() => 0));
    if (gastado >= b.tope_mensual_usd) {
      if (b.accion_tope === "derivar") return derivar(emp, conv, ct, "tope_gasto", "Se alcanzó el tope de gasto mensual del bot");
      modelo = HAIKU;
    }
  }

  const mensajes = await historial(conv.id);
  if (!mensajes.length) return;
  const ctx = nuevoContexto({ empresa: emp, bot: b, conv, contacto: ct, canal: c, modelo });
  try {
    await responder(ctx, mensajes);
  } catch (e: any) {
    console.error("[motor] falló Claude:", e.message);
    await db().from("mensajes").insert({ conversacion_id: conv.id, empresa_id: emp.id, direccion: "saliente", autor: "sistema", texto: `El bot no pudo responder: ${e.message}`, estado: "fallido" });
    return;
  } finally {
    await registrarUso(emp.id, b.id, "anthropic", ctx.modelo, { entrada: ctx.uso.entrada, salida: ctx.uso.salida, cache_lectura: ctx.uso.cacheLectura, cache_escritura: ctx.uso.cacheEscritura }, ctx.uso.costo);
  }

  const conAudio = Boolean(b.audio?.responder_con_audio) && msg.tipo === "audio";
  const salidas = prepararSalidas(ctx.salidas, (b.naturalidad?.partir ?? true) && !conAudio);
  for (let i = 0; i < salidas.length; i++) {
    if (i > 0 && real) await esperar(900);
    const s = salidas[i];
    if (conAudio && s.tipo === "texto" && b.audio?.voz_id) {
      try {
        await enviarAudio(emisor, emp, b, ctx.conv, ctx.contacto, s.texto, b.audio.voz_id);
        continue;
      } catch (e: any) {
        console.error("[audio]", e.message, "— se envía como texto");
      }
    }
    await enviarYGuardar(emisor, ctx.conv, ctx.contacto, s, "bot").catch((e) => console.error("[motor] envío:", e.message));
  }
  if (ctx.derivado) await derivar(emp, ctx.conv, ctx.contacto, ctx.derivado.motivo, ctx.derivado.resumen);
}

/** Parte textos largos en burbujas (máx. 3) y descarta vacíos. */
function prepararSalidas(salidas: Salida[], partir: boolean): Salida[] {
  const out: Salida[] = [];
  for (const s of salidas) {
    if (s.tipo !== "texto") {
      out.push(s);
      continue;
    }
    if (!s.texto.trim()) continue;
    if (!partir) {
      out.push(s);
      continue;
    }
    const partes = s.texto.split(/\n\s*\n/).map((p) => p.trim()).filter(Boolean);
    const grupos = partes.length <= 3 ? partes : [partes[0], partes[1], partes.slice(2).join("\n\n")];
    out.push(...grupos.map((texto) => ({ tipo: "texto" as const, texto })));
  }
  return out;
}

async function enviarAudio(emisor: Emisor, emp: Empresa, b: Bot, conv: Conversacion, ct: Contacto, texto: string, vozId: string) {
  const limpio = texto.replace(/\*/g, "");
  const mp3 = await sintetizar(limpio, vozId);
  await registrarUso(emp.id, b.id, "elevenlabs", "eleven_multilingual_v2", { caracteres: limpio.length }, (limpio.length / 1000) * 0.18);
  const ruta = `${emp.id}/${conv.id}/audio-${crypto.randomUUID()}.mp3`;
  await subir("publico", ruta, "audio/mpeg", mp3);
  const metaId = await emisor.audio(ct, mp3, urlPublicaArchivo("publico", ruta));
  await guardarSaliente(conv, "bot", null, "audio", texto, { path: ruta, bucket: "publico", mime: "audio/mpeg" }, null, metaId);
}

const EXTENSIONES: Record<string, string> = {
  "image/jpeg": "jpg",
  "image/png": "png",
  "image/webp": "webp",
  "image/gif": "gif",
  "application/pdf": "pdf",
  "audio/ogg": "ogg",
  "audio/mpeg": "mp3",
  "audio/mp4": "m4a",
  "audio/aac": "aac",
  "audio/amr": "amr",
  "audio/wav": "wav",
  "video/mp4": "mp4",
  "video/3gpp": "3gp",
};

export function extension(mime: string, nombre?: string | null): string {
  const tipo = mime.split(";")[0].trim();
  return EXTENSIONES[tipo] ?? nombre?.split(".").pop()?.toLowerCase() ?? (tipo.startsWith("audio/") ? "ogg" : tipo.startsWith("video/") ? "mp4" : "bin");
}

/**
 * Descarga la media de un mensaje (imagen, audio, video, documento, sticker), la guarda en Storage
 * para verla y escucharla desde la bandeja, y transcribe los audios del cliente para el bot.
 */
export async function guardarMedia(c: Canal, botId: string | null, mensajeId: number): Promise<void> {
  const msg = await una<Mensaje>("mensajes", String(mensajeId), "mensaje");
  const media = msg.media ?? {};
  if (media.path || media.sin_descarga) return;
  let datos: ArrayBuffer;
  let mime: string;
  if (media.meta_id) {
    ({ datos, mime } = await new WhatsApp(c.id_externo, await tokenCanal(c)).bajarMedia(media.meta_id));
  } else if (media.url) {
    const r = await fetch(media.url);
    if (!r.ok) throw new Error(`no se pudo bajar la media (${r.status})`);
    mime = r.headers.get("content-type") ?? media.mime ?? "application/octet-stream";
    // Un link vencido suele devolver una página de error: no se guarda como si fuera el archivo.
    if (mime.startsWith("text/html")) throw new Error("el link de la media devolvió una página en vez del archivo");
    datos = await r.arrayBuffer();
  } else return;
  const ruta = `${c.empresa_id}/${msg.conversacion_id}/${msg.id}.${extension(mime, media.nombre)}`;
  await subir("media", ruta, mime.split(";")[0], datos);
  const nueva: Record<string, any> = { ...media, path: ruta, bucket: "media", mime: mime.split(";")[0], peso: datos.byteLength };
  if (msg.tipo === "audio" && msg.autor === "cliente") {
    try {
      const t = await transcribir(datos, mime);
      await registrarUso(c.empresa_id, botId, "groq", "whisper-large-v3-turbo", { segundos: t.segundos }, costoTranscripcion(t.segundos));
      nueva.transcripcion = t.texto;
      nueva.segundos = t.segundos;
    } catch (e: any) {
      console.error("[transcripción]", e.message);
    }
  }
  await q(db().from("mensajes").update({ media: nueva }).eq("id", msg.id));
}

/** Pasa la conversación a humanos y avisa al equipo. */
export async function derivar(emp: Empresa, conv: Conversacion, ct: Contacto, motivo: string, resumen: string): Promise<void> {
  await q(db().from("conversaciones").update({ estado: "humano", motivo_derivacion: motivo, derivada_en: ahora(), resumen }).eq("id", conv.id));
  await guardarSaliente(conv, "sistema", null, "texto", `Derivado a una persona (${motivo}): ${resumen}`);
  await equipo(emp, "Chat esperando a una persona", `${nombreVisible(ct)} — ${resumen}`, `/e/${emp.id}/bandeja?c=${conv.id}`);
  await evento(emp.id, "conversacion.derivada", { conversacion_id: conv.id, motivo, resumen, contacto: nombreVisible(ct) });
}

/** Comandos del cliente: BAJA (deja de recibir campañas) y BORRAR MIS DATOS. */
async function comandos(emisor: Emisor, emp: Empresa, conv: Conversacion, ct: Contacto, msg: Mensaje): Promise<boolean> {
  const t = (msg.texto ?? "").trim().toUpperCase().replace(/[.!]+$/, "");
  if (["BAJA", "STOP", "DESUSCRIBIR"].includes(t)) {
    await q(db().from("contactos").update({ baja_marketing: true }).eq("id", ct.id));
    await enviarYGuardar(emisor, conv, ct, { tipo: "texto", texto: "Listo, no vas a recibir más promociones. Podés seguir escribiéndonos cuando quieras." }, "bot");
    return true;
  }
  if (t === "BORRAR MIS DATOS") {
    await enviarYGuardar(emisor, conv, ct, { tipo: "texto", texto: "Recibimos tu pedido: eliminamos tus datos y el historial de esta conversación. ¡Gracias por escribirnos!" }, "bot");
    await equipo(emp, "Pedido de eliminación de datos", `Se eliminaron los datos de ${nombreVisible(ct)}`, `/e/${emp.id}`);
    await q(db().from("contactos").delete().eq("id", ct.id));
    return true;
  }
  return false;
}

/** Si el cliente responde 1-5 a una encuesta pendiente, la registra y contesta. */
async function responderEncuesta(emisor: Emisor, emp: Empresa, b: Bot, conv: Conversacion, ct: Contacto, msg: Mensaje): Promise<boolean> {
  const t = (msg.texto ?? "").trim();
  if (!/^[1-5]$/.test(t)) return false;
  const puntaje = Number(t);
  const enc = await q<any>(
    db()
      .from("encuestas")
      .select("id")
      .eq("contacto_id", ct.id)
      .is("respondida", null)
      .gt("enviada", new Date(Date.now() - 3 * 86_400_000).toISOString())
      .order("enviada", { ascending: false })
      .limit(1)
      .maybeSingle(),
  );
  if (!enc) return false;
  await q(db().from("encuestas").update({ puntaje, respondida: ahora() }).eq("id", enc.id));
  const link = b.encuesta?.link_resena;
  let respuesta: string;
  if (puntaje >= 4) respuesta = link ? `¡Gracias! 🙌 Nos ayudaría muchísimo si nos dejás una reseña: ${link}` : "¡Muchas gracias por tu calificación! 🙌";
  else {
    await equipo(emp, "Encuesta con puntaje bajo", `${nombreVisible(ct)} calificó ${puntaje}/5`, `/e/${emp.id}/bandeja?c=${conv.id}`);
    respuesta = "Gracias por contarnos. Lamentamos que no haya sido una buena experiencia: alguien del equipo te va a contactar para entender qué pasó.";
  }
  await enviarYGuardar(emisor, conv, ct, { tipo: "texto", texto: respuesta }, "bot");
  return true;
}

// ---------- Historial para Claude ----------

const MAX_HISTORIAL = 40;

export async function historial(convId: string): Promise<Anthropic.MessageParam[]> {
  const ms = (
    await q<Mensaje[]>(db().from("mensajes").select("*").eq("conversacion_id", convId).neq("autor", "sistema").order("id", { ascending: false }).limit(MAX_HISTORIAL))
  ).reverse();

  // Solo las últimas imágenes/PDF van como contenido visual (costo acotado).
  let visuales = 3;
  const bloques: { rol: "user" | "assistant"; contenido: any[] }[] = [];
  for (const m of [...ms].reverse()) {
    const rol = m.autor === "cliente" ? "user" : "assistant";
    const contenido: any[] = [];
    const media = m.media ?? {};
    if ((m.tipo === "imagen" || m.tipo === "documento") && m.autor === "cliente" && visuales > 0 && media.path && media.mime) {
      try {
        const datos = Buffer.from(await bajar(media.bucket ?? "media", media.path));
        const mime = String(media.mime).split(";")[0];
        if (mime.startsWith("image/") && datos.length < 4_500_000) {
          contenido.push({ type: "image", source: { type: "base64", media_type: mime, data: datos.toString("base64") } });
          visuales--;
        } else if (mime === "application/pdf" && datos.length < 20_000_000) {
          contenido.push({ type: "document", source: { type: "base64", media_type: "application/pdf", data: datos.toString("base64") } });
          visuales--;
        }
      } catch {}
    }
    let texto = m.texto ?? "";
    if (m.tipo === "audio" && m.autor === "cliente") texto = `[Audio del cliente] ${media.transcripcion ?? texto}`;
    else if (m.tipo === "imagen" && !contenido.length) texto = `[El cliente envió una imagen] ${texto}`;
    else if (m.tipo === "documento" && !contenido.length) texto = `[El cliente envió un documento: ${media.nombre ?? "archivo"}] ${texto}`;
    else if (m.tipo === "sticker") texto = "[sticker]";
    else if (m.tipo === "interactivo" && m.autor !== "cliente" && Array.isArray(m.datos?.opciones)) texto = `${texto}\n(opciones: ${m.datos.opciones.join(" / ")})`;
    else if (m.tipo === "ubicacion" && m.autor !== "cliente") texto = `[Enviaste la ubicación] ${texto}`;
    if (m.autor === "humano") texto = `[Respondió una persona del equipo] ${texto}`;
    if (texto.trim()) contenido.push({ type: "text", text: texto.trim() });
    if (contenido.length) bloques.push({ rol, contenido });
  }
  bloques.reverse();

  // Unir mensajes consecutivos del mismo rol.
  const out: Anthropic.MessageParam[] = [];
  for (const b of bloques) {
    const ultimo = out.at(-1);
    if (ultimo && ultimo.role === b.rol) (ultimo.content as any[]).push(...b.contenido);
    else out.push({ role: b.rol, content: b.contenido });
  }
  if (out[0]?.role === "assistant") out.unshift({ role: "user", content: [{ type: "text", text: "[Inicio de la conversación]" }] });
  // La API no acepta terminar en "assistant" (sería un prefill).
  if (out.at(-1)?.role === "assistant") return [];
  return out;
}

/** Transcripción en texto plano (resúmenes, copiloto y escenarios). */
export async function transcripcion(convId: string, limite = 60): Promise<string> {
  const ms = (await q<Mensaje[]>(db().from("mensajes").select("*").eq("conversacion_id", convId).order("id", { ascending: false }).limit(limite))).reverse();
  const quien = { cliente: "Cliente", bot: "Bot", humano: "Equipo", sistema: "Sistema" };
  return ms.map((m) => `${quien[m.autor]}: ${m.media?.transcripcion ?? m.texto ?? `[${m.tipo}]`}`).join("\n");
}

// ---------- Copiloto y resúmenes ----------

export async function copiloto(convId: string): Promise<string> {
  const conv = await conversacion(convId);
  if (!conv.bot_id) return "";
  const [b, emp, ct] = await Promise.all([bot(conv.bot_id), empresa(conv.empresa_id), contacto(conv.contacto_id)]);
  const sistema = `${estable(b, emp)}\n\n${contexto(emp, ct, "chat")}\n\n## Tu tarea ahora\nSos el copiloto de una persona del equipo que está atendiendo este chat. Escribí la próxima respuesta que debería enviar, con el estilo indicado. Devolvé solo el texto del mensaje, sin comillas ni explicaciones.`;
  const t = await transcripcion(convId, 30);
  const sugerencia = await textoIA(emp.id, b.id, HAIKU, sistema, `Conversación:\n${t}\n\nSugerí la próxima respuesta.`);
  await q(db().from("conversaciones").update({ sugerencia }).eq("id", convId));
  return sugerencia;
}

export async function resumir(convId: string): Promise<string> {
  const conv = await conversacion(convId);
  const r = await textoIA(
    conv.empresa_id,
    conv.bot_id,
    HAIKU,
    "Resumís conversaciones de atención al cliente para el equipo. Respondé en español, en 2 líneas como máximo: qué quiere el cliente y qué quedó pendiente.",
    await transcripcion(convId),
    600,
  );
  await q(db().from("conversaciones").update({ resumen: r }).eq("id", convId));
  return r;
}

// ---------- Envío ----------

/** Envía una salida y la registra en la conversación. */
export async function enviarYGuardar(emisor: Emisor, conv: Conversacion, ct: Contacto, s: Salida, autor: Mensaje["autor"], autorId: string | null = null): Promise<void> {
  const tipo = s.tipo === "texto" ? "texto" : s.tipo === "opciones" ? "interactivo" : s.tipo;
  const texto = s.tipo === "ubicacion" ? `${s.nombre} — ${s.direccion}` : (s.texto ?? "");
  const datos = s.tipo === "opciones" ? { opciones: s.opciones } : s.tipo === "ubicacion" ? { lat: s.lat, lng: s.lng } : s.tipo === "imagen" ? { url: s.url } : null;
  const media = s.tipo === "imagen" ? { url: s.url, mime: "image/jpeg" } : null;
  try {
    const metaId = await emisor.enviar(ct, s);
    await guardarSaliente(conv, autor, autorId, tipo, texto, media, datos, metaId);
  } catch (e: any) {
    const id = await guardarSaliente(conv, autor, autorId, tipo, texto, media, datos, null);
    await db().from("mensajes").update({ estado: "fallido", error: e.message }).eq("id", id);
    throw e;
  }
}

export async function guardarSaliente(
  conv: Conversacion,
  autor: Mensaje["autor"],
  autorId: string | null,
  tipo: string,
  texto: string | null,
  media: object | null = null,
  datos: object | null = null,
  metaId: string | null = null,
): Promise<number> {
  const m = await q<{ id: number }>(
    db()
      .from("mensajes")
      .insert({ conversacion_id: conv.id, empresa_id: conv.empresa_id, direccion: "saliente", autor, autor_id: autorId, tipo, texto, media, datos, meta_id: metaId, estado: conv.es_prueba ? "ok" : "enviado" })
      .select("id")
      .single(),
  );
  if (autor !== "sistema") {
    const cambios: Record<string, any> = { ultimo_mensaje: ahora() };
    if (autor === "humano") Object.assign(cambios, { ultimo_humano: ahora(), no_leidos: 0, sugerencia: null });
    await q(db().from("conversaciones").update(cambios).eq("id", conv.id));
  }
  return m.id;
}

/** ¿Está abierta la ventana de 24 h para escribir texto libre? */
export function ventanaAbierta(conv: Conversacion): boolean {
  return conv.es_prueba || (conv.ultimo_cliente !== null && Date.now() - new Date(conv.ultimo_cliente).getTime() < 24 * 3600_000);
}

/** Mensaje de una persona del equipo desde el panel. */
export async function enviarHumano(convId: string, texto: string, usuarioId: string): Promise<void> {
  const conv = await conversacion(convId);
  if (!ventanaAbierta(conv)) throw new Error("Pasaron más de 24 h desde el último mensaje del cliente: Meta solo permite enviar plantillas aprobadas.");
  const ct = await contacto(conv.contacto_id);
  const emisor = await Emisor.de(conv.canal_id ? await canal(conv.canal_id) : null);
  await enviarYGuardar(emisor, conv, ct, { tipo: "texto", texto }, "humano", usuarioId);
  if (conv.estado !== "humano") await q(db().from("conversaciones").update({ estado: "humano", asignado_a: conv.asignado_a ?? usuarioId }).eq("id", convId));
}

export type TipoArchivo = "imagen" | "audio" | "video" | "documento";

export function tipoDeMime(mime: string): TipoArchivo {
  if (mime.startsWith("image/")) return "imagen";
  if (mime.startsWith("audio/")) return "audio";
  if (mime.startsWith("video/")) return "video";
  return "documento";
}

/** Archivo enviado por una persona del equipo desde la bandeja (imagen, audio, video o documento). */
export async function enviarArchivoHumano(convId: string, datos: ArrayBuffer, mime: string, nombre: string, texto: string, usuarioId: string): Promise<void> {
  const conv = await conversacion(convId);
  if (!ventanaAbierta(conv)) throw new Error("Pasaron más de 24 h desde el último mensaje del cliente: Meta solo permite enviar plantillas aprobadas.");
  const ct = await contacto(conv.contacto_id);
  const c = conv.canal_id ? await canal(conv.canal_id) : null;
  const tipo = tipoDeMime(mime);
  const ruta = `${conv.empresa_id}/${conv.id}/equipo-${crypto.randomUUID()}.${extension(mime, nombre)}`;
  await subir("media", ruta, mime, datos);
  const media = { path: ruta, bucket: "media", mime, nombre, peso: datos.byteLength };
  let metaId: string | null = null;
  let error: string | null = null;
  if (c) {
    try {
      // Meta baja el archivo desde un link firmado que vence en una hora.
      const { urlFirmada } = await import("./db");
      metaId = await (await Emisor.de(c)).archivo(ct, tipo, await urlFirmada("media", ruta, 3600), nombre, texto);
    } catch (e: any) {
      error = e.message;
    }
  }
  const id = await guardarSaliente(conv, "humano", usuarioId, tipo, texto || null, media, null, metaId);
  if (error) {
    await db().from("mensajes").update({ estado: "fallido", error }).eq("id", id);
    throw new Error(error);
  }
  if (conv.estado !== "humano") await q(db().from("conversaciones").update({ estado: "humano", asignado_a: conv.asignado_a ?? usuarioId }).eq("id", convId));
}

/** Completa o recorta las variables según la cantidad de {{n}} del cuerpo de la plantilla. */
export function ajustarVariables(componentes: any, vars: string[]): string[] {
  const cuerpo: string = (componentes ?? []).find((x: any) => String(x.type).toLowerCase() === "body")?.text ?? "";
  let n = 0;
  while (cuerpo.includes(`{{${n + 1}}}`)) n++;
  const out = vars.slice(0, n);
  while (out.length < n) out.push("-");
  return out;
}

/** Mensaje iniciado por el negocio. Dentro de las 24 h manda `texto`; fuera, la plantilla asignada a `uso`. */
export async function enviarProactivo(empresaId: string, contactoId: string, texto: string, uso: string, variables: string[]): Promise<void> {
  const ct = await contacto(contactoId);
  const conv = await q<Conversacion | null>(
    db().from("conversaciones").select("*").eq("contacto_id", contactoId).eq("empresa_id", empresaId).not("canal_id", "is", null).order("ultimo_mensaje", { ascending: false }).limit(1).maybeSingle(),
  );
  if (!conv?.canal_id) throw new Error("el contacto no tiene conversaciones en un canal");
  const c = await canal(conv.canal_id);
  const emisor = await Emisor.de(c);
  if (ventanaAbierta(conv)) return enviarYGuardar(emisor, conv, ct, { tipo: "texto", texto }, "bot");
  const wa = emisor.esWhatsApp;
  if (!wa) throw new Error("fuera de la ventana de 24 h solo WhatsApp permite plantillas");
  const p = await q<any>(db().from("plantillas_meta").select("*").eq("canal_id", c.id).eq("uso", uso).maybeSingle());
  if (!p) throw new Error(`no hay plantilla asignada para "${uso}" en este canal`);
  const vars = ajustarVariables(p.componentes, variables);
  const id = await wa.plantilla(ct.id_externo, p.nombre, p.idioma, vars);
  await guardarSaliente(conv, "bot", null, "plantilla", texto, null, { plantilla: p.nombre, variables: vars }, id);
}

// ---------- Comentarios de Instagram ----------

export async function comentario(cm: Comentario): Promise<void> {
  const c = await q<Canal | null>(db().from("canales").select("*").eq("tipo", "instagram").eq("id_externo", cm.canalExterno).eq("activo", true).maybeSingle());
  if (!c?.bot_id) return;
  const b = await bot(c.bot_id);
  const cfg = b.herramientas?.comentarios ?? {};
  if (!cfg.activo || !b.activo) return;
  const emp = await empresa(c.empresa_id);
  const ig = new MetaMensajeria("instagram", c.id_externo, await tokenCanal(c));
  const base = estable(b, emp);
  const texto = cm.texto.toLowerCase();

  if (lista(cfg.palabras).some((p) => texto.includes(p.toLowerCase()))) {
    // Comentario con palabra clave → mensaje privado.
    const dm =
      String(cfg.mensaje_dm ?? "").trim() ||
      (await textoIA(emp.id, b.id, b.modelo, base, `Un usuario comentó en una publicación de Instagram: "${cm.texto}". Escribile el primer mensaje privado respondiendo a su interés e invitándolo a seguir la conversación. Solo el texto del mensaje.`));
    await ig.respuestaPrivada(cm.comentarioId, dm);
    const ct = await asegurarContacto(c, { contactoExterno: cm.autorId, nombre: cm.autorUsuario });
    const conv = await asegurarConversacion(c, ct);
    await guardarSaliente(conv, "sistema", null, "texto", `Comentó en una publicación: "${cm.texto}"`);
    await guardarSaliente(conv, "bot", null, "texto", dm);
    if (cfg.responder_publico) await ig.responderComentario(cm.comentarioId, "¡Te escribimos por privado! 📩").catch(() => {});
  } else if (cfg.responder_publico) {
    const r = await textoIA(
      emp.id,
      b.id,
      b.modelo,
      base,
      `Comentario público en Instagram: "${cm.texto}". Si es una consulta sobre el negocio, respondé en público en una o dos oraciones. Si es un elogio, agradecé brevemente. Si es spam, agresivo o no requiere respuesta, respondé exactamente NO_RESPONDER.`,
      800,
    );
    if (r.trim() && !r.includes("NO_RESPONDER")) await ig.responderComentario(cm.comentarioId, r.trim());
  }
}

// ---------- Probador del panel ----------

export async function conversacionPrueba(b: Bot, usuarioId: string, nueva: boolean): Promise<Conversacion> {
  const ct = await q<Contacto>(
    db()
      .from("contactos")
      .upsert({ empresa_id: b.empresa_id, canal_tipo: "prueba", id_externo: `${usuarioId}:${b.id}`, nombre: "Prueba (panel)" }, { onConflict: "empresa_id,canal_tipo,id_externo" })
      .select()
      .single(),
  );
  if (nueva) {
    await q(db().from("conversaciones").delete().eq("contacto_id", ct.id));
    await q(db().from("contactos").update({ ficha: {}, resumen: "", nombre: "Prueba (panel)" }).eq("id", ct.id));
  }
  const existente = await q<Conversacion | null>(db().from("conversaciones").select("*").eq("contacto_id", ct.id).order("creada", { ascending: false }).limit(1).maybeSingle());
  if (existente) return existente;
  return q<Conversacion>(db().from("conversaciones").insert({ empresa_id: b.empresa_id, bot_id: b.id, contacto_id: ct.id, es_prueba: true }).select().single());
}

export async function probar(conv: Conversacion, texto: string): Promise<void> {
  const m = await q<{ id: number }>(
    db().from("mensajes").insert({ conversacion_id: conv.id, empresa_id: conv.empresa_id, direccion: "entrante", autor: "cliente", tipo: "texto", texto }).select("id").single(),
  );
  await q(db().from("conversaciones").update({ ultimo_cliente: ahora(), ultimo_mensaje: ahora() }).eq("id", conv.id));
  await procesar(conv.id, m.id, false);
}
