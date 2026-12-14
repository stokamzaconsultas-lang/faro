"use server";
import { auditar, exigir } from "@/lib/auth";
import { type Resultado, intentar, mal, marcado, ok, texto } from "@/lib/acciones";
import { db, guardarSecreto, leerSecreto, q } from "@/lib/db";
import { lineas } from "@/lib/formato";
import { listar } from "@/lib/ia/mcp";

export async function guardarHerramienta(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const parametros = lineas(texto(f, "parametros")).map((l) => {
      const [nombre, tipo = "texto", descripcion = "", requerido = "no"] = l.split("|").map((x) => x.trim());
      return { nombre, tipo, descripcion, requerido: requerido.startsWith("s") };
    });
    let headers = {};
    if (texto(f, "headers")) {
      try {
        headers = JSON.parse(texto(f, "headers"));
      } catch {
        return mal("Los headers tienen que ser un JSON válido.");
      }
    }
    const datos: Record<string, any> = {
      empresa_id: eid,
      bot_id: texto(f, "bot_id") || null,
      nombre: texto(f, "nombre"),
      descripcion: texto(f, "descripcion"),
      parametros: parametros.filter((p) => p.nombre),
      metodo: texto(f, "metodo") || "POST",
      url: texto(f, "url"),
      headers,
      activa: marcado(f, "activa"),
    };
    if (texto(f, "token")) datos.secreto_id = await guardarSecreto(texto(f, "token"), `herramienta-${datos.nombre}`);
    const id = texto(f, "id");
    if (id) await q(db().from("herramientas").update(datos).eq("id", id).eq("empresa_id", eid));
    else await q(db().from("herramientas").insert(datos));
    await auditar(s, eid, "guardar", "herramienta", datos.nombre);
    return ok("Herramienta guardada. Probala desde el probador del bot.");
  });
}

async function refrescarMcp(c: any): Promise<number> {
  const token = c.secreto_id ? await leerSecreto(c.secreto_id) : null;
  const herramientas = await listar(c.url, token);
  await q(db().from("conectores_mcp").update({ herramientas_cache: herramientas }).eq("id", c.id));
  return herramientas.length;
}

export async function guardarMcp(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const secreto = texto(f, "token") ? await guardarSecreto(texto(f, "token"), `mcp-${texto(f, "nombre")}`) : null;
    const c = await q<any>(
      db().from("conectores_mcp").insert({ empresa_id: eid, nombre: texto(f, "nombre"), url: texto(f, "url"), secreto_id: secreto, bot_id: texto(f, "bot_id") || null }).select().single(),
    );
    try {
      return ok(`Conector agregado con ${await refrescarMcp(c)} herramientas.`);
    } catch (e: any) {
      return ok(`Conector agregado, pero no se pudieron leer sus herramientas: ${e.message}`);
    }
  });
}

export async function actualizarMcp(eid: string, id: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const c = await q<any>(db().from("conectores_mcp").select("*").eq("id", id).eq("empresa_id", eid).maybeSingle());
    if (!c) return mal("Conector inexistente.");
    return ok(`Se encontraron ${await refrescarMcp(c)} herramientas.`);
  });
}

export async function permitidasMcp(eid: string, id: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const elegidas = [...f.keys()].filter((k) => k.startsWith("t_")).map((k) => k.slice(2));
    await q(db().from("conectores_mcp").update({ permitidas: elegidas }).eq("id", id).eq("empresa_id", eid));
    return ok("Selección guardada.");
  });
}

export async function guardarWebhook(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const eventos = [...f.keys()].filter((k) => k.startsWith("ev_")).map((k) => k.slice(3));
    await q(db().from("webhooks_salientes").insert({ empresa_id: eid, url: texto(f, "url"), eventos }));
    return ok("Webhook agregado.");
  });
}

export async function guardarServicio(eid: string, tipo: "mercadopago" | "sheets" | "tienda", _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    let real: string = tipo;
    let config: Record<string, string> = {};
    let token = texto(f, "token");
    if (tipo === "sheets") {
      if (!texto(f, "url").startsWith("https://script.google.com/")) return mal("La URL tiene que ser de script.google.com.");
      config = { url: texto(f, "url") };
      token = "";
    } else if (tipo === "tienda") {
      real = texto(f, "plataforma");
      const clave = { tiendanube: "tienda_id", shopify: "dominio", woocommerce: "url" }[real];
      if (!clave) return mal("Plataforma inválida.");
      // Una sola tienda por empresa.
      await q(db().from("integraciones").delete().eq("empresa_id", eid).in("tipo", ["tiendanube", "shopify", "woocommerce"]));
      config = { [clave]: texto(f, "direccion") };
    }
    const secreto = token ? await guardarSecreto(token, `${real}-${eid}`) : null;
    await q(db().from("integraciones").upsert({ empresa_id: eid, tipo: real, config, secreto_id: secreto, activa: true }, { onConflict: "empresa_id,tipo" }));
    await auditar(s, eid, "conectar", "integracion", real);
    return ok("Integración guardada.");
  });
}

export async function borrar(eid: string, tabla: "herramientas" | "conectores_mcp" | "webhooks_salientes" | "integraciones", id: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    if (!["herramientas", "conectores_mcp", "webhooks_salientes", "integraciones"].includes(tabla)) return mal("No permitido.");
    await q(db().from(tabla).delete().eq("id", id).eq("empresa_id", eid));
    await auditar(s, eid, "borrar", tabla, id);
    return ok("Borrado.");
  });
}
