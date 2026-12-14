// Cliente de Claude con el SDK oficial, cálculo de costos y registro de uso.
import "server-only";
import Anthropic from "@anthropic-ai/sdk";
import { config } from "../config";
import { db } from "../db";

export const HAIKU = "claude-haiku-5-5";
export const SONNET = "claude-sonnet-5-5";
export const OPUS = "claude-opus-5-5";

export const MODELOS: [string, string][] = [
  [HAIKU, "Haiku 5.5 — rápido y económico"],
  [SONNET, "Sonnet 5.5 — más criterio"],
  [OPUS, "Opus 5.5 — máxima calidad"],
];

let cliente: Anthropic | null = null;
function anthropic(): Anthropic {
  if (!config.anthropicApiKey) throw new Error("falta ANTHROPIC_API_KEY");
  cliente ??= new Anthropic({ apiKey: config.anthropicApiKey, maxRetries: 3, timeout: 120_000 });
  return cliente;
}

/** USD por millón de tokens: entrada, salida, lectura de caché, escritura de caché (5 min). */
function precios(modelo: string): [number, number, number, number] {
  if (modelo.startsWith(OPUS)) return [4, 20, 0.2, 5];
  if (modelo.startsWith(SONNET)) return [2, 10, 0.2, 2.5];
  return [0.1, 0.5, 0.01, 0.125];
}

export interface Uso {
  entrada: number;
  salida: number;
  cacheLectura: number;
  cacheEscritura: number;
  costo: number;
}

export const usoVacio = (): Uso => ({ entrada: 0, salida: 0, cacheLectura: 0, cacheEscritura: 0, costo: 0 });

export function sumarUso(a: Uso, b: Uso): void {
  a.entrada += b.entrada;
  a.salida += b.salida;
  a.cacheLectura += b.cacheLectura;
  a.cacheEscritura += b.cacheEscritura;
  a.costo += b.costo;
}

function calcularUso(modelo: string, u: any): Uso {
  const [pe, ps, pl, pw] = precios(modelo);
  const uso: Uso = {
    entrada: u?.input_tokens ?? 0,
    salida: u?.output_tokens ?? 0,
    cacheLectura: u?.cache_read_input_tokens ?? 0,
    cacheEscritura: u?.cache_creation_input_tokens ?? 0,
    costo: 0,
  };
  uso.costo = (uso.entrada * pe + uso.salida * ps + uso.cacheLectura * pl + uso.cacheEscritura * pw) / 1e6;
  return uso;
}

/**
 * Llama a la Messages API. En Sonnet y Opus activa el respaldo del servidor: si un clasificador
 * de seguridad rechaza, la API reintenta sola con otro modelo.
 */
export async function mensaje(cuerpo: Record<string, any>): Promise<{ respuesta: any; uso: Uso }> {
  const modelo: string = cuerpo.model;
  const conRespaldo = modelo === SONNET || modelo === OPUS;
  const respuesta: any = conRespaldo
    ? await anthropic().beta.messages.create({ ...cuerpo, betas: ["server-side-fallback-2026-07-01"], fallbacks: "default" } as any)
    : await anthropic().messages.create(cuerpo as any);
  return { respuesta, uso: calcularUso(respuesta.model ?? modelo, respuesta.usage) };
}

/** Concatena los bloques de texto de una respuesta. */
export function textoDe(respuesta: any): string {
  return (respuesta?.content ?? [])
    .filter((b: any) => b.type === "text")
    .map((b: any) => b.text)
    .join("\n\n")
    .trim();
}

export async function registrarUso(empresa: string, bot: string | null, proveedor: string, modelo: string, detalle: object, costo: number): Promise<void> {
  const { error } = await db().from("uso").insert({ empresa_id: empresa, bot_id: bot, proveedor, modelo, detalle, costo_usd: costo });
  if (error) console.error("[uso]", error.message);
}

/** Llamada simple de texto (resúmenes, clasificaciones, sugerencias). Registra el uso. */
export async function texto(empresa: string, bot: string | null, modelo: string, sistema: string, usuario: string, maxTokens = 1500): Promise<string> {
  const { respuesta, uso } = await mensaje({
    model: modelo,
    max_tokens: maxTokens,
    system: sistema,
    output_config: { effort: "low" },
    messages: [{ role: "user", content: usuario }],
  });
  await registrarUso(empresa, bot, "anthropic", modelo, { entrada: uso.entrada, salida: uso.salida }, uso.costo);
  return textoDe(respuesta);
}

/** Extrae un objeto JSON de una respuesta de texto (tolera bloques ```json). */
export function json<T = any>(t: string, porDefecto: T): T {
  const limpio = t.trim().replace(/^```(?:json)?/, "").replace(/```$/, "").trim();
  try {
    return JSON.parse(limpio);
  } catch {
    const m = limpio.match(/\{[\s\S]*\}/);
    if (m) {
      try {
        return JSON.parse(m[0]);
      } catch {}
    }
    return porDefecto;
  }
}
