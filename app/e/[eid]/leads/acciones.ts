"use server";
import { exigir } from "@/lib/auth";
import { type Resultado, intentar, ok, texto } from "@/lib/acciones";
import { db, q } from "@/lib/db";

export async function estadoLead(eid: string, id: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "operar");
    const estado = ["nuevo", "contactado", "ganado", "perdido"].includes(texto(f, "estado")) ? texto(f, "estado") : "nuevo";
    await q(db().from("leads").update({ estado, ...(estado !== "nuevo" ? { proximo_seguimiento: null } : {}) }).eq("id", id).eq("empresa_id", eid));
    return ok("Lead actualizado.");
  });
}
