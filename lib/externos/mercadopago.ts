// Mercado Pago: links de pago (Checkout Pro) y confirmación por webhook.
import "server-only";
import { db, leerSecreto, q, urlPublica } from "../db";
import type { Empresa } from "../tipos";

async function token(empresa: string): Promise<string | null> {
  const i = await q<any>(db().from("integraciones").select("secreto_id").eq("empresa_id", empresa).eq("tipo", "mercadopago").eq("activa", true).maybeSingle());
  return i?.secreto_id ? leerSecreto(i.secreto_id) : null;
}

/** Registra el pago pendiente y devuelve el link. `null` si la empresa no configuró Mercado Pago. */
export async function crearCobro(empresa: Empresa, contacto: string | null, concepto: string, monto: number, refTipo: "turno" | "pedido", refId: string): Promise<string | null> {
  const tk = await token(empresa.id);
  if (!tk) return null;
  const pago = await q<any>(
    db().from("pagos").insert({ empresa_id: empresa.id, contacto_id: contacto, concepto, referencia_tipo: refTipo, referencia_id: refId, monto, moneda: empresa.moneda }).select().single(),
  );
  const url = await urlPublica();
  if (!url) throw new Error("falta configurar la URL pública (ajustes → url_publica)");
  const r = await fetch("https://api.mercadopago.com/checkout/preferences", {
    method: "POST",
    headers: { authorization: `Bearer ${tk}`, "content-type": "application/json" },
    body: JSON.stringify({
      items: [{ title: concepto, quantity: 1, unit_price: Math.round(monto * 100) / 100, currency_id: empresa.moneda }],
      external_reference: pago.id,
      notification_url: `${url}/api/webhook/mp/${empresa.id}`,
      expires: true,
      expiration_date_to: new Date(Date.now() + 2 * 3600_000).toISOString(),
      statement_descriptor: empresa.nombre.slice(0, 22),
    }),
  });
  const pref = await r.json();
  if (!pref.init_point) throw new Error(`Mercado Pago: ${pref.message ?? "error al crear el link"}`);
  await q(db().from("pagos").update({ preferencia_id: pref.id, link: pref.init_point }).eq("id", pago.id));
  await q(db().from(refTipo === "turno" ? "turnos" : "pedidos").update({ pago_id: pago.id }).eq("id", refId));
  return pref.init_point;
}

/** Consulta el pago a la API de Mercado Pago (fuente de verdad) y confirma turno o pedido. */
export async function confirmar(empresaId: string, pagoMp: string): Promise<void> {
  const tk = await token(empresaId);
  if (!tk) throw new Error("sin token de Mercado Pago");
  const p = await (await fetch(`https://api.mercadopago.com/v1/payments/${pagoMp}`, { headers: { authorization: `Bearer ${tk}` } })).json();
  const estado = p.status === "approved" ? "aprobado" : ["rejected", "cancelled"].includes(p.status) ? "rechazado" : null;
  if (!estado) return;
  const pago = await q<any>(db().from("pagos").select("*").eq("id", p.external_reference).eq("empresa_id", empresaId).maybeSingle());
  if (!pago || pago.estado === "aprobado") return;
  await q(db().from("pagos").update({ estado, externo_id: String(pagoMp) }).eq("id", pago.id));
  if (estado !== "aprobado") return;
  let texto = "¡Recibimos tu pago! ✅";
  if (pago.referencia_tipo === "turno") {
    await q(db().from("turnos").update({ estado: "confirmado" }).eq("id", pago.referencia_id).eq("estado", "pendiente_pago"));
    texto = "¡Recibimos tu pago! Tu turno quedó confirmado ✅";
  } else if (pago.referencia_tipo === "pedido") {
    await q(db().from("pedidos").update({ estado: "confirmado" }).eq("id", pago.referencia_id).eq("estado", "nuevo"));
    texto = "¡Recibimos tu pago! Ya estamos con tu pedido ✅";
  }
  if (pago.contacto_id) {
    const { enviarProactivo } = await import("../motor");
    await enviarProactivo(empresaId, pago.contacto_id, texto, "pago", []).catch((e) => console.error("[mp aviso]", e.message));
  }
  const { evento } = await import("../notificar");
  await evento(empresaId, "pago.aprobado", { pago });
}
