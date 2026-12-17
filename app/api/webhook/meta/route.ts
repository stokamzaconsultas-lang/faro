// Webhook de Meta (WhatsApp, Instagram, Messenger). Responde 200 enseguida y procesa en segundo plano.
import { after, type NextRequest } from "next/server";
import { createHmac, timingSafeEqual } from "node:crypto";
import { config } from "@/lib/config";
import { registrarUrlPublica } from "@/lib/db";
import * as instagram from "@/lib/meta/instagram";
import * as whatsapp from "@/lib/meta/whatsapp";
import type { Parseado } from "@/lib/meta/tipos";
import * as motor from "@/lib/motor";

export const runtime = "nodejs";
export const maxDuration = 300;

export function GET(req: NextRequest) {
  const p = req.nextUrl.searchParams;
  const ok = p.get("hub.mode") === "subscribe" && config.metaVerifyToken && p.get("hub.verify_token") === config.metaVerifyToken;
  return new Response(ok ? (p.get("hub.challenge") ?? "") : "", { status: ok ? 200 : 403 });
}

/** Valida X-Hub-Signature-256 con el secreto de la app de Meta o el de Instagram. */
function firmaValida(firma: string | null, cuerpo: string): boolean {
  const secretos = [config.metaAppSecret, config.instagramAppSecret].filter(Boolean) as string[];
  if (!secretos.length) {
    // Solo en desarrollo se aceptan mensajes sin firma; en producción cualquiera podría falsificarlos.
    const permitido = process.env.NODE_ENV !== "production";
    console.warn(`[webhook] falta META_APP_SECRET: ${permitido ? "no se valida la firma" : "se rechaza el mensaje"}`);
    return permitido;
  }
  const recibida = Buffer.from(firma?.replace(/^sha256=/, "") ?? "", "hex");
  return secretos.some((s) => {
    const esperada = createHmac("sha256", s).update(cuerpo).digest();
    return recibida.length === esperada.length && timingSafeEqual(recibida, esperada);
  });
}

export async function POST(req: NextRequest) {
  const cuerpo = await req.text();
  if (!firmaValida(req.headers.get("x-hub-signature-256"), cuerpo)) return new Response("firma inválida", { status: 401 });
  let v: any;
  try {
    v = JSON.parse(cuerpo);
  } catch {
    return new Response("json inválido", { status: 400 });
  }
  const p: Parseado =
    v.object === "whatsapp_business_account"
      ? whatsapp.parsear(v)
      : v.object === "instagram"
        ? instagram.parsear(v, "instagram")
        : v.object === "page"
          ? instagram.parsear(v, "messenger")
          : { entrantes: [], comentarios: [], estados: [] };

  for (const e of p.estados) await motor.actualizarEstado(e);
  const tareas: (() => Promise<void>)[] = [];
  for (const e of p.entrantes) {
    try {
      const t = await motor.recibir(e);
      if (t) tareas.push(t);
    } catch (err: any) {
      console.error("[webhook]", err.message);
    }
  }
  for (const c of p.comentarios) tareas.push(() => motor.comentario(c));
  after(async () => {
    await registrarUrlPublica().catch(() => {});
    await Promise.all(tareas.map((t) => t().catch((e) => console.error("[motor]", e.message))));
  });
  return new Response("ok");
}
