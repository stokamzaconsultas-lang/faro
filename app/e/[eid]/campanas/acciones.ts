"use server";
import { auditar, exigir } from "@/lib/auth";
import { type Resultado, intentar, mal, ok, texto } from "@/lib/acciones";
import { db, q } from "@/lib/db";
import { lineas } from "@/lib/formato";
import * as motor from "@/lib/motor";
import { parsearLocal } from "@/lib/tiempo";

export async function crear(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const [canal, plantilla, idioma] = texto(f, "plantilla").split("|");
    if (!canal || !plantilla || !idioma) return mal("Elegí una plantilla.");
    const tz = (await motor.empresa(eid)).zona_horaria;
    const programada = texto(f, "programada") ? parsearLocal(texto(f, "programada"), tz) : new Date();
    const etiquetas = texto(f, "etiquetas").split(",").map((x) => x.trim().toLowerCase()).filter(Boolean);
    const c = await q<{ id: string }>(
      db()
        .from("campanas")
        .insert({ empresa_id: eid, canal_id: canal, nombre: texto(f, "nombre"), plantilla, idioma, variables: lineas(texto(f, "variables")), segmento: { etiquetas }, estado: "programada", programada_para: programada.toISOString() })
        .select("id")
        .single(),
    );
    await auditar(s, eid, "crear", "campana", c.id, { plantilla });
    return ok("Campaña programada. Se envía de a lotes, un lote por minuto.");
  });
}

export async function cancelar(eid: string, id: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    await q(db().from("campanas").update({ estado: "cancelada" }).eq("id", id).eq("empresa_id", eid));
    return ok("Campaña cancelada.");
  });
}
