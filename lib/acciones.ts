// Utilidades para Server Actions: resultado uniforme y manejo de errores.
import { Prohibido } from "./auth";

export interface Resultado {
  ok: boolean;
  msg: string;
  /** Contenido extra para mostrar (por ejemplo, una contraseña generada). */
  detalle?: string;
  /** Redirigir después de una acción exitosa. */
  ir?: string;
}

export const ok = (msg: string, extra: Partial<Resultado> = {}): Resultado => ({ ok: true, msg, ...extra });
export const mal = (msg: string): Resultado => ({ ok: false, msg });

/** Ejecuta la acción y convierte cualquier error en un Resultado legible. */
export async function intentar(f: () => Promise<Resultado>): Promise<Resultado> {
  try {
    return await f();
  } catch (e: any) {
    if (e?.digest?.startsWith?.("NEXT_REDIRECT")) throw e;
    if (e instanceof Prohibido) return mal(e.message);
    console.error("[acción]", e);
    return mal(e?.message ? `Algo salió mal: ${e.message}` : "Algo salió mal.");
  }
}

export function texto(f: FormData, k: string): string {
  const v = f.get(k);
  return typeof v === "string" ? v.trim() : "";
}

export const marcado = (f: FormData, k: string) => ["on", "true", "1"].includes(texto(f, k));

export function numero(f: FormData, k: string): number | null {
  const n = Number(texto(f, k).replace(",", "."));
  return texto(f, k) !== "" && Number.isFinite(n) ? n : null;
}
