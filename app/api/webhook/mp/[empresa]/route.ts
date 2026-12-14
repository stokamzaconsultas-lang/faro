// Notificaciones de Mercado Pago. Se consulta el pago a la API antes de confirmar.
import type { NextRequest } from "next/server";
import { confirmar } from "@/lib/externos/mercadopago";

export const runtime = "nodejs";

export async function POST(req: NextRequest, { params }: { params: Promise<{ empresa: string }> }) {
  const { empresa } = await params;
  const cuerpo = await req.json().catch(() => ({}));
  const qp = req.nextUrl.searchParams;
  const tipo = cuerpo.type ?? qp.get("type") ?? qp.get("topic");
  const id = cuerpo.data?.id ?? qp.get("data.id") ?? qp.get("id");
  if (tipo === "payment" && id) await confirmar(empresa, String(id)).catch((e) => console.error("[mercadopago]", e.message));
  return new Response("ok");
}
