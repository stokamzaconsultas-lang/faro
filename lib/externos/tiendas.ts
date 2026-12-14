// Tiendas online: importar catálogo y consultar pedidos en Tiendanube, Shopify y WooCommerce.
import "server-only";
import { db, leerSecreto, q } from "../db";

interface Tienda {
  tipo: string;
  config: Record<string, string>;
  token: string;
}

async function tienda(empresa: string): Promise<Tienda> {
  const i = await q<any>(db().from("integraciones").select("*").eq("empresa_id", empresa).in("tipo", ["tiendanube", "shopify", "woocommerce"]).eq("activa", true).limit(1).maybeSingle());
  if (!i) throw new Error("no hay tienda online conectada");
  return { tipo: i.tipo, config: i.config ?? {}, token: i.secreto_id ? ((await leerSecreto(i.secreto_id)) ?? "") : "" };
}

const cfg = (t: Tienda, k: string) => String(t.config[k] ?? "").replace(/\/$/, "");

async function get(t: Tienda, ruta: string): Promise<any> {
  let url: string;
  const headers: Record<string, string> = {};
  if (t.tipo === "tiendanube") {
    url = `https://api.tiendanube.com/v1/${cfg(t, "tienda_id")}${ruta}`;
    headers.authentication = `bearer ${t.token}`;
    headers["user-agent"] = "Faro (soporte@faro.app)";
  } else if (t.tipo === "shopify") {
    url = `https://${cfg(t, "dominio")}/admin/api/2025-01${ruta}`;
    headers["x-shopify-access-token"] = t.token;
  } else {
    const [ck, cs] = t.token.split(":");
    if (!cs) throw new Error("WooCommerce: el secreto debe ser clave:secreto");
    url = `${cfg(t, "url")}/wp-json/wc/v3${ruta}`;
    headers.authorization = `Basic ${Buffer.from(`${ck}:${cs}`).toString("base64")}`;
  }
  const r = await fetch(url, { headers });
  if (!r.ok) throw new Error(`${t.tipo} respondió ${r.status}: ${(await r.text()).slice(0, 200)}`);
  return r.json();
}

const limpiarHtml = (s?: string | null) =>
  (s ?? "")
    .replace(/<[^>]*>/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 600);

/** Importa (o reemplaza) los productos de la tienda en el catálogo. Devuelve cuántos. */
export async function importar(empresa: string): Promise<number> {
  const t = await tienda(empresa);
  const filas: any[] = [];
  if (t.tipo === "tiendanube") {
    for (const p of await get(t, "/products?per_page=200")) {
      const v = p.variants?.[0] ?? {};
      filas.push({
        empresa_id: empresa,
        origen: "tiendanube",
        externo_id: String(p.id),
        nombre: p.name?.es ?? Object.values(p.name ?? {})[0] ?? "Producto",
        descripcion: limpiarHtml(p.description?.es),
        precio: v.price ? Number(v.price) : null,
        stock: v.stock ?? null,
        disponible: p.published ?? true,
        imagen_url: p.images?.[0]?.src ?? null,
        sku: v.sku ?? null,
      });
    }
  } else if (t.tipo === "shopify") {
    for (const p of (await get(t, "/products.json?limit=250")).products ?? []) {
      const v = p.variants?.[0] ?? {};
      filas.push({
        empresa_id: empresa,
        origen: "shopify",
        externo_id: String(p.id),
        nombre: p.title,
        descripcion: limpiarHtml(p.body_html),
        precio: v.price ? Number(v.price) : null,
        stock: v.inventory_quantity ?? null,
        disponible: p.status === "active",
        imagen_url: p.image?.src ?? null,
        sku: v.sku ?? null,
      });
    }
  } else {
    for (const p of await get(t, "/products?per_page=100")) {
      filas.push({
        empresa_id: empresa,
        origen: "woocommerce",
        externo_id: String(p.id),
        nombre: p.name,
        descripcion: limpiarHtml(p.short_description),
        precio: p.price ? Number(p.price) : null,
        stock: p.stock_quantity ?? null,
        disponible: p.stock_status !== "outofstock",
        imagen_url: p.images?.[0]?.src ?? null,
        sku: p.sku ?? null,
      });
    }
  }
  // Reemplazo completo de lo importado de esta tienda (lo cargado a mano no se toca).
  await q(db().from("productos").delete().eq("empresa_id", empresa).eq("origen", t.tipo));
  for (let i = 0; i < filas.length; i += 100) await q(db().from("productos").insert(filas.slice(i, i + 100)));
  return filas.length;
}

/** Estado de un pedido de la tienda, para que el bot se lo cuente al cliente. */
export async function estadoPedido(empresa: string, numero: string): Promise<string> {
  const t = await tienda(empresa);
  const n = numero.replace(/[^a-zA-Z0-9]/g, "");
  if (t.tipo === "tiendanube") {
    const o = (await get(t, `/orders?q=${n}`))?.[0];
    if (!o) throw new Error(`no se encontró el pedido ${n}`);
    return JSON.stringify({ numero: o.number, estado: o.status, pago: o.payment_status, envio: o.shipping_status, seguimiento: o.shipping_tracking_number, total: o.total });
  }
  if (t.tipo === "shopify") {
    const o = (await get(t, `/orders.json?name=%23${n}&status=any`)).orders?.[0];
    if (!o) throw new Error(`no se encontró el pedido ${n}`);
    return JSON.stringify({ numero: o.name, pago: o.financial_status, envio: o.fulfillment_status, seguimiento: o.fulfillments?.[0]?.tracking_url, total: o.total_price });
  }
  const o = await get(t, `/orders/${n}`);
  return JSON.stringify({ numero: o.number, estado: o.status, total: o.total });
}
