// Tareas programadas: las dispara Supabase (pg_cron + pg_net) cada minuto.
import type { NextRequest } from "next/server";
import { ejecutar } from "@/lib/cron";
import { db, q, registrarUrlPublica } from "@/lib/db";

export const runtime = "nodejs";
export const maxDuration = 300;

async function manejar(req: NextRequest) {
  const fila = await q<{ valor: unknown } | null>(db().from("ajustes").select("valor").eq("clave", "cron_secreto").maybeSingle());
  if (typeof fila?.valor !== "string" || req.headers.get("x-cron-secreto") !== fila.valor) return new Response("no", { status: 401 });
  await registrarUrlPublica().catch(() => {});
  return new Response((await ejecutar()).join("\n"));
}

export { manejar as GET, manejar as POST };
