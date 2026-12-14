// Acceso a Supabase con la secret key (solo servidor). Los permisos de usuario se validan antes de llamar acá.
import "server-only";
import { createClient, type SupabaseClient } from "@supabase/supabase-js";
import { config } from "./config";

let cliente: SupabaseClient | null = null;

export function db(): SupabaseClient {
  if (!cliente) {
    cliente = createClient(config.supabaseUrl, config.supabaseSecretKey, {
      auth: { persistSession: false, autoRefreshToken: false },
    });
  }
  return cliente;
}

type Resultado<T> = { data: T | null; error: { message: string; code?: string } | null };

/** Espera una consulta y lanza si falló. */
export async function q<T = any>(consulta: PromiseLike<Resultado<T>>): Promise<T> {
  const { data, error } = await consulta;
  if (error) throw new ErrorDb(error.message, error.code);
  return data as T;
}

export class ErrorDb extends Error {
  constructor(
    mensaje: string,
    public codigo?: string,
  ) {
    super(mensaje);
  }
}

export async function rpc<T = any>(funcion: string, args: Record<string, unknown> = {}): Promise<T> {
  return q<T>(db().rpc(funcion, args) as any);
}

// ---------- Secretos (Vault) ----------

export function guardarSecreto(valor: string, nombre: string): Promise<string> {
  return rpc<string>("guardar_secreto", { p_valor: valor, p_nombre: nombre });
}

export function leerSecreto(id: string): Promise<string | null> {
  return rpc<string | null>("leer_secreto", { p_id: id });
}

export async function borrarSecreto(id: string): Promise<void> {
  await rpc("borrar_secreto", { p_id: id }).catch(() => {});
}

// ---------- Storage ----------

export async function subir(bucket: string, ruta: string, mime: string, datos: ArrayBuffer | Uint8Array): Promise<void> {
  const { error } = await db().storage.from(bucket).upload(ruta, datos, { contentType: mime, upsert: true });
  if (error) throw new Error(`storage: ${error.message}`);
}

export async function bajar(bucket: string, ruta: string): Promise<ArrayBuffer> {
  const { data, error } = await db().storage.from(bucket).download(ruta);
  if (error || !data) throw new Error(`storage: ${error?.message ?? "sin datos"}`);
  return data.arrayBuffer();
}

export async function urlFirmada(bucket: string, ruta: string, segundos = 3600): Promise<string> {
  const { data, error } = await db().storage.from(bucket).createSignedUrl(ruta, segundos);
  if (error || !data) return "";
  return data.signedUrl;
}

export function urlPublicaArchivo(bucket: string, ruta: string): string {
  return db().storage.from(bucket).getPublicUrl(ruta).data.publicUrl;
}

// ---------- Ajustes del sistema ----------

export async function urlPublica(): Promise<string | undefined> {
  const fila = await q<{ valor: unknown } | null>(db().from("ajustes").select("valor").eq("clave", "url_publica").maybeSingle());
  const v = typeof fila?.valor === "string" ? fila.valor : undefined;
  return (v ?? config.urlPublica)?.replace(/\/$/, "");
}

/** En producción, registra la URL de Vercel para que el cron de Supabase sepa a dónde llamar. */
export async function registrarUrlPublica(): Promise<void> {
  if (process.env.VERCEL_ENV !== "production" || !config.urlPublica) return;
  const fila = await q<{ valor: unknown } | null>(db().from("ajustes").select("valor").eq("clave", "url_publica").maybeSingle());
  if (typeof fila?.valor !== "string") {
    await db().from("ajustes").update({ valor: config.urlPublica }).eq("clave", "url_publica");
  }
}
