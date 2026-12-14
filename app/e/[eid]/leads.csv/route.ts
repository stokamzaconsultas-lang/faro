// Exportación de leads a CSV (con BOM para Excel y protección contra fórmulas).
import type { NextRequest } from "next/server";
import { exigir } from "@/lib/auth";
import { db, q } from "@/lib/db";

const celda = (v: unknown) => {
  let t = String(v ?? "").replace(/"/g, '""').replace(/[\r\n]/g, " ");
  if (/^[=+\-@]/.test(t)) t = `'${t}`;
  return `"${t}"`;
};

export async function GET(req: NextRequest, { params }: { params: Promise<{ eid: string }> }) {
  const { eid } = await params;
  await exigir(eid, "ver");
  const p = req.nextUrl.searchParams;
  let consulta = db().from("leads").select("*,contactos(nombre,telefono,email,canal_tipo)").eq("empresa_id", eid);
  if (p.get("estado")) consulta = consulta.eq("estado", p.get("estado")!);
  if (p.get("puntaje")) consulta = consulta.eq("puntaje", p.get("puntaje")!);
  const leads = await q<any[]>(consulta.order("creado", { ascending: false }).limit(10000));
  const filas = leads.map((l) => {
    const c = l.contactos ?? {};
    const datos = Object.entries(l.datos ?? {}).filter(([k]) => k !== "resumen").map(([k, v]) => `${k}: ${v}`).join("; ");
    return [l.creado, c.nombre, c.telefono, c.email, c.canal_tipo, l.puntaje, l.estado, l.datos?.resumen, datos].map(celda).join(",");
  });
  return new Response(`﻿fecha,nombre,telefono,email,canal,puntaje,estado,resumen,datos\n${filas.join("\n")}\n`, {
    headers: { "content-type": "text/csv; charset=utf-8", "content-disposition": 'attachment; filename="leads.csv"' },
  });
}
