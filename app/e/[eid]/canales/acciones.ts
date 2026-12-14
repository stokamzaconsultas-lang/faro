"use server";
import { auditar, exigir } from "@/lib/auth";
import { type Resultado, intentar, mal, marcado, ok, texto } from "@/lib/acciones";
import { USOS_PLANTILLA } from "@/lib/constantes";
import { borrarSecreto, db, guardarSecreto, q } from "@/lib/db";
import { WhatsApp, plantillas } from "@/lib/meta/whatsapp";
import * as motor from "@/lib/motor";
import type { Canal } from "@/lib/tipos";

async function canalDe(eid: string, id: string): Promise<Canal> {
  const c = await q<Canal | null>(db().from("canales").select("*").eq("id", id).eq("empresa_id", eid).maybeSingle());
  if (!c) throw new Error("Canal inexistente.");
  return c;
}

export async function crear(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const tipo = texto(f, "tipo");
    if (!["whatsapp", "instagram", "messenger"].includes(tipo)) return mal("Tipo inválido.");
    const idExterno = texto(f, "id_externo").replace(/[^a-zA-Z0-9]/g, "");
    if (!idExterno) return mal("Falta el ID del canal.");
    const token = texto(f, "token");
    const tokenId = token ? await guardarSecreto(token, `canal-${tipo}-${idExterno}`) : null;
    const { data, error } = await db()
      .from("canales")
      .insert({ empresa_id: eid, tipo, nombre: texto(f, "nombre"), id_externo: idExterno, bot_id: texto(f, "bot_id") || null, token_id: tokenId, datos: texto(f, "waba_id") ? { waba_id: texto(f, "waba_id") } : {} })
      .select("id")
      .single();
    if (error) return mal(error.code === "23505" ? "Ese canal ya está conectado (en esta u otra empresa)." : error.message);
    await auditar(s, eid, "crear", "canal", data.id, { tipo });
    return ok("Canal conectado.");
  });
}

export async function actualizar(eid: string, id: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const c = await canalDe(eid, id);
    const botId = texto(f, "bot_id") || null;
    const cambios: Record<string, any> = { nombre: texto(f, "nombre"), bot_id: botId, activo: marcado(f, "activo") };
    if (c.tipo === "whatsapp") cambios.datos = { ...c.datos, waba_id: texto(f, "waba_id") };
    const token = texto(f, "token");
    if (token) {
      if (c.token_id) await borrarSecreto(c.token_id);
      cambios.token_id = await guardarSecreto(token, `canal-${c.tipo}-${c.id_externo}`);
    }
    await q(db().from("canales").update(cambios).eq("id", id));
    // Las conversaciones abiertas siguen al bot del canal.
    await q(db().from("conversaciones").update({ bot_id: botId }).eq("canal_id", id).neq("estado", "cerrada"));
    await auditar(s, eid, "editar", "canal", id, { token_cambiado: Boolean(token) });
    return ok("Canal guardado.");
  });
}

export async function borrar(eid: string, id: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const c = await canalDe(eid, id);
    if (c.token_id) await borrarSecreto(c.token_id);
    await q(db().from("canales").delete().eq("id", id));
    await auditar(s, eid, "borrar", "canal", id);
    return ok("Canal borrado.");
  });
}

export async function sincronizar(eid: string, id: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const c = await canalDe(eid, id);
    if (!c.datos?.waba_id) return mal("Cargá el WABA ID del canal.");
    const lista = await plantillas(c.datos.waba_id, await motor.tokenCanal(c));
    if (lista.length) {
      await q(
        db()
          .from("plantillas_meta")
          .upsert(
            lista.map((p) => ({ empresa_id: eid, canal_id: id, nombre: p.name, idioma: p.language, categoria: p.category, estado: p.status, componentes: p.components })),
            { onConflict: "canal_id,nombre,idioma" },
          ),
      );
    }
    return ok(`Se trajeron ${lista.length} plantillas.`);
  });
}

export async function probar(eid: string, id: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const c = await canalDe(eid, id);
    const numero = texto(f, "numero").replace(/\D/g, "");
    if (numero.length < 8) return mal("Poné un número con código de país.");
    await new WhatsApp(c.id_externo, await motor.tokenCanal(c)).plantilla(numero, "hello_world", "en_US");
    return ok("Enviado. Si te llegó el mensaje, el canal está bien conectado. Respondelo para probar el bot.");
  });
}

export async function usoPlantilla(eid: string, pid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const uso = USOS_PLANTILLA.map((u) => u[0]).find((u) => u && u === texto(f, "uso")) ?? null;
    const p = await q<any>(db().from("plantillas_meta").select("canal_id").eq("id", pid).eq("empresa_id", eid).maybeSingle());
    if (!p) return mal("Plantilla inexistente.");
    // Un uso por canal (salvo campañas): se libera de las demás plantillas.
    if (uso && uso !== "campana") await q(db().from("plantillas_meta").update({ uso: null }).eq("canal_id", p.canal_id).eq("uso", uso));
    await q(db().from("plantillas_meta").update({ uso }).eq("id", pid));
    return ok("Uso actualizado.");
  });
}
