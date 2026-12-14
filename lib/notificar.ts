// Avisos al equipo (panel, email, WhatsApp) y eventos hacia sistemas externos (webhooks, Google Sheets).
import "server-only";
import { createHmac } from "node:crypto";
import { config } from "./config";
import { db, q, urlPublica } from "./db";
import type { Canal, Empresa } from "./tipos";

/** Avisa al equipo de una empresa por todos los medios configurados. */
export async function equipo(empresa: Empresa, titulo: string, cuerpo: string, link: string): Promise<void> {
  await db().from("notificaciones").insert({ empresa_id: empresa.id, tipo: "aviso", titulo, cuerpo, link });
  const url = `${(await urlPublica()) ?? ""}${link}`;
  if (empresa.notificar_email) {
    await enviarEmail(empresa.notificar_email, `[Faro] ${titulo}`, `${cuerpo}\n\nAbrir: ${url}`).catch((e) => console.error("[email]", e.message));
  }
  if (empresa.notificar_whatsapp) {
    await whatsappEncargado(empresa, empresa.notificar_whatsapp, titulo, `${cuerpo} — ${url}`).catch((e) => console.error("[whatsapp encargado]", e.message));
  }
}

async function enviarEmail(para: string, asunto: string, texto: string): Promise<void> {
  if (!config.resendApiKey) return;
  const r = await fetch("https://api.resend.com/emails", {
    method: "POST",
    headers: { authorization: `Bearer ${config.resendApiKey}`, "content-type": "application/json" },
    body: JSON.stringify({ from: config.emailRemitente, to: [para], subject: asunto, text: texto }),
  });
  if (!r.ok) throw new Error(`Resend ${r.status}: ${await r.text()}`);
}

/** Aviso por WhatsApp con la plantilla "aviso_encargado" (fuera de la ventana de 24 h solo se pueden plantillas). */
async function whatsappEncargado(empresa: Empresa, numero: string, titulo: string, cuerpo: string): Promise<void> {
  const p = await q<any>(db().from("plantillas_meta").select("nombre,idioma,canal_id,componentes").eq("empresa_id", empresa.id).eq("uso", "aviso_encargado").maybeSingle());
  if (!p) return;
  const canal = await q<Canal | null>(db().from("canales").select("*").eq("id", p.canal_id).maybeSingle());
  if (!canal) return;
  const { tokenCanal, ajustarVariables } = await import("./motor");
  const { WhatsApp } = await import("./meta/whatsapp");
  const wa = new WhatsApp(canal.id_externo, await tokenCanal(canal));
  await wa.plantilla(numero.replace(/\D/g, ""), p.nombre, p.idioma, ajustarVariables(p.componentes, [titulo, cuerpo.slice(0, 900)]));
}

/** Publica un evento de negocio a los webhooks salientes y a Google Sheets. */
export async function evento(empresa: string, tipo: string, datos: object): Promise<void> {
  const cuerpo = { evento: tipo, empresa_id: empresa, fecha: new Date().toISOString(), datos };
  const texto = JSON.stringify(cuerpo);
  const hooks = await q<any[]>(db().from("webhooks_salientes").select("*").eq("empresa_id", empresa).eq("activo", true)).catch(() => []);
  await Promise.all(
    hooks
      .filter((h) => (h.eventos ?? []).includes(tipo))
      .map((h) =>
        fetch(h.url, {
          method: "POST",
          headers: {
            "content-type": "application/json",
            "x-faro-evento": tipo,
            "x-faro-firma": `sha256=${createHmac("sha256", h.secreto).update(texto).digest("hex")}`,
          },
          body: texto,
          signal: AbortSignal.timeout(10_000),
        }).catch((e) => console.error("[webhook saliente]", h.url, e.message)),
      ),
  );
  // Google Sheets: una Web App de Apps Script que recibe el JSON y agrega una fila.
  const sheets = await q<any>(db().from("integraciones").select("config").eq("empresa_id", empresa).eq("tipo", "sheets").eq("activa", true).maybeSingle()).catch(() => null);
  if (sheets?.config?.url) {
    await fetch(sheets.config.url, { method: "POST", headers: { "content-type": "application/json" }, body: texto, signal: AbortSignal.timeout(15_000) }).catch((e) =>
      console.error("[sheets]", e.message),
    );
  }
}
