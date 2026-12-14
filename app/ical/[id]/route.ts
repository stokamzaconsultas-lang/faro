// Feed iCal de un profesional (el uuid funciona como token difícil de adivinar).
import { ical } from "@/lib/agenda";

export const runtime = "nodejs";

export async function GET(_req: Request, { params }: { params: Promise<{ id: string }> }) {
  const id = (await params).id.replace(/\.ics$/, "");
  if (!/^[0-9a-f-]{36}$/.test(id)) return new Response("no encontrado", { status: 404 });
  return new Response(await ical(id), { headers: { "content-type": "text/calendar; charset=utf-8" } });
}
