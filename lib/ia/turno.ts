// Un turno de respuesta del bot: Claude + bucle de herramientas.
import "server-only";
import type Anthropic from "@anthropic-ai/sdk";
import type { Bot, Canal, Contacto, Conversacion, Empresa } from "../tipos";
import { mensaje, sumarUso, textoDe, usoVacio, type Uso } from "./claude";
import { cargarExternas, definiciones, ejecutar, type Externa } from "./herramientas";
import { contexto, estable } from "./prompt";

/** Lo que el bot le manda al cliente. */
export type Salida =
  | { tipo: "texto"; texto: string }
  | { tipo: "opciones"; texto: string; opciones: string[] }
  | { tipo: "ubicacion"; nombre: string; direccion: string; lat: number; lng: number }
  | { tipo: "imagen"; url: string; texto?: string };

export interface Contexto {
  empresa: Empresa;
  bot: Bot;
  conv: Conversacion;
  contacto: Contacto;
  canal: Canal | null;
  modelo: string;
  salidas: Salida[];
  derivado: { motivo: string; resumen: string } | null;
  uso: Uso;
  externas: Externa[];
}

export function nuevoContexto(base: Omit<Contexto, "salidas" | "derivado" | "uso" | "externas">): Contexto {
  return { ...base, salidas: [], derivado: null, uso: usoVacio(), externas: [] };
}

const MAX_VUELTAS = 8;

/** Genera la respuesta para el historial dado. Llena ctx.salidas y ctx.derivado. */
export async function responder(ctx: Contexto, mensajes: Anthropic.MessageParam[]): Promise<void> {
  ctx.externas = await cargarExternas(ctx);
  const tools = await definiciones(ctx);
  const system: Anthropic.TextBlockParam[] = [
    { type: "text", text: estable(ctx.bot, ctx.empresa), cache_control: { type: "ephemeral" } },
    { type: "text", text: contexto(ctx.empresa, ctx.contacto, ctx.canal?.tipo ?? "prueba") },
  ];

  for (let vuelta = 0; vuelta < MAX_VUELTAS; vuelta++) {
    const { respuesta, uso } = await mensaje({
      model: ctx.modelo,
      max_tokens: 8000,
      system,
      tools,
      messages: mensajes,
      output_config: { effort: ctx.bot.esfuerzo },
      cache_control: { type: "ephemeral" },
    });
    sumarUso(ctx.uso, uso);

    if (respuesta.stop_reason === "refusal") {
      ctx.salidas.push({ tipo: "texto", texto: "Disculpá, con eso no te puedo ayudar por acá. Si querés, te comunico con una persona del equipo." });
      return;
    }
    const texto = textoDe(respuesta);
    if (texto) ctx.salidas.push({ tipo: "texto", texto });
    mensajes.push({ role: "assistant", content: respuesta.content });
    if (respuesta.stop_reason !== "tool_use") return;

    const resultados: Anthropic.ToolResultBlockParam[] = [];
    for (const bloque of respuesta.content as any[]) {
      if (bloque.type !== "tool_use") continue;
      try {
        resultados.push({ type: "tool_result", tool_use_id: bloque.id, content: await ejecutar(ctx, bloque.name, bloque.input) });
      } catch (e: any) {
        console.error(`[herramienta ${bloque.name}]`, e?.message ?? e);
        resultados.push({ type: "tool_result", tool_use_id: bloque.id, content: `Error: ${e?.message ?? e}`, is_error: true });
      }
    }
    mensajes.push({ role: "user", content: resultados });
  }
}
