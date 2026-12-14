"use server";
import { auditar, exigir } from "@/lib/auth";
import { type Resultado, intentar, mal, marcado, numero, ok, texto } from "@/lib/acciones";
import { db, q, subir, urlPublicaArchivo } from "@/lib/db";
import { importar } from "@/lib/externos/tiendas";
import { ESTADOS_PEDIDO as ESTADOS } from "@/lib/constantes";
import * as motor from "@/lib/motor";

export async function estadoPedido(eid: string, id: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "operar");
    const estado = texto(f, "estado");
    if (!ESTADOS.some(([e]) => e === estado)) return mal("Estado inválido.");
    const p = await q<any>(db().from("pedidos").select("*").eq("id", id).eq("empresa_id", eid).maybeSingle());
    if (!p) return mal("Pedido inexistente.");
    await q(db().from("pedidos").update({ estado }).eq("id", id));
    // Aviso automático al cliente en los cambios relevantes.
    const aviso: Record<string, string> = {
      confirmado: `¡Tu pedido #${p.numero} fue confirmado! ✅`,
      preparando: `Estamos preparando tu pedido #${p.numero} 👨‍🍳`,
      enviado: `¡Tu pedido #${p.numero} está en camino! 🚚`,
      cancelado: `Tu pedido #${p.numero} fue cancelado. Si tenés dudas, escribinos.`,
    };
    let msg = "Pedido actualizado.";
    if (aviso[estado] && p.contacto_id) {
      try {
        await motor.enviarProactivo(eid, p.contacto_id, aviso[estado], "pedido", []);
        msg += " Le avisamos al cliente.";
      } catch (e: any) {
        msg += ` No se pudo avisar al cliente: ${e.message}`;
      }
    }
    await auditar(s, eid, "estado", "pedido", id, { estado });
    return ok(msg);
  });
}

export async function guardarProducto(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const datos: Record<string, any> = {
      empresa_id: eid,
      nombre: texto(f, "nombre"),
      descripcion: texto(f, "descripcion"),
      sku: texto(f, "sku") || null,
      precio: numero(f, "precio"),
      stock: numero(f, "stock"),
      categoria_id: texto(f, "categoria_id") || null,
      disponible: marcado(f, "disponible"),
    };
    const imagen = f.get("imagen");
    if (imagen instanceof File && imagen.size > 0) {
      if (imagen.size > 5_000_000) return mal("La foto pesa más de 5 MB.");
      const ext = imagen.type.includes("png") ? "png" : imagen.type.includes("webp") ? "webp" : "jpg";
      const ruta = `${eid}/productos/${crypto.randomUUID()}.${ext}`;
      await subir("publico", ruta, imagen.type || "image/jpeg", await imagen.arrayBuffer());
      datos.imagen_url = urlPublicaArchivo("publico", ruta);
    }
    const id = texto(f, "id");
    if (id) await q(db().from("productos").update(datos).eq("id", id).eq("empresa_id", eid));
    else await q(db().from("productos").insert(datos));
    return ok("Producto guardado.");
  });
}

export async function crearCategoria(eid: string, _p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    const { count } = await db().from("categorias").select("id", { count: "exact", head: true }).eq("empresa_id", eid);
    await q(db().from("categorias").insert({ empresa_id: eid, nombre: texto(f, "nombre"), orden: count ?? 0 }));
    return ok("Categoría agregada.");
  });
}

export async function borrar(eid: string, tabla: "productos" | "categorias", id: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    await exigir(eid, "admin");
    if (tabla !== "productos" && tabla !== "categorias") return mal("No permitido.");
    await q(db().from(tabla).delete().eq("id", id).eq("empresa_id", eid));
    return ok("Borrado.");
  });
}

export async function importarTienda(eid: string, _p: Resultado | null, _f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const s = await exigir(eid, "admin");
    const n = await importar(eid);
    await auditar(s, eid, "importar", "catalogo", "", { productos: n });
    return ok(`Se importaron ${n} productos.`);
  });
}
