"use server";
import { auditar, exigirSuperadmin } from "@/lib/auth";
import { type Resultado, intentar, mal, ok, texto } from "@/lib/acciones";
import { db, q } from "@/lib/db";
import { slug as hacerSlug } from "@/lib/formato";
import { crearDesdePlantilla } from "@/lib/plantillas";

export async function crearEmpresa(_p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigirSuperadmin();
    const nombre = texto(f, "nombre");
    if (!nombre) return mal("Poné un nombre.");
    const [moneda, zona] = texto(f, "pais") === "CL" ? ["CLP", "America/Santiago"] : ["ARS", "America/Argentina/Buenos_Aires"];
    const base = hacerSlug(nombre) || "empresa";
    const { count } = await db().from("empresas").select("id", { count: "exact", head: true }).ilike("slug", `${base}%`);
    const rubro = texto(f, "rubro") || "general";
    const e = await q<{ id: string }>(
      db()
        .from("empresas")
        .insert({ nombre, slug: count ? `${base}-${count + 1}` : base, pais: texto(f, "pais") || "AR", moneda, zona_horaria: zona, rubro })
        .select("id")
        .single(),
    );
    await crearDesdePlantilla(e.id, nombre, rubro);
    await auditar(s, e.id, "crear", "empresa", e.id, { nombre });
    return ok("Empresa creada.", { ir: `/e/${e.id}/ajustes` });
  });
}

export async function alternarActiva(id: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigirSuperadmin();
    const e = await q<{ activa: boolean }>(db().from("empresas").select("activa").eq("id", id).single());
    await q(db().from("empresas").update({ activa: !e.activa }).eq("id", id));
    await auditar(s, id, e.activa ? "pausar" : "activar", "empresa", id);
    return ok(e.activa ? "Empresa pausada." : "Empresa activada.");
  });
}
