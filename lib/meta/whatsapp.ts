// WhatsApp Cloud API.
import "server-only";
import { config } from "../config";
import type { Entrante, EstadoMensaje, Parseado } from "./tipos";

export function parsear(v: any): Parseado {
  const entrantes: Entrante[] = [];
  const estados: EstadoMensaje[] = [];
  for (const entrada of v.entry ?? []) {
    for (const cambio of entrada.changes ?? []) {
      const val = cambio.value ?? {};
      const canal = val.metadata?.phone_number_id ?? "";
      const nombre = val.contacts?.[0]?.profile?.name ?? null;
      for (const m of val.messages ?? []) {
        const e: Entrante = { canalTipo: "whatsapp", canalExterno: canal, contactoExterno: m.from, nombre, telefono: m.from ? `+${m.from}` : null, metaId: m.id, tipo: "texto" };
        switch (m.type) {
          case "text":
            e.texto = m.text?.body;
            break;
          case "image":
          case "audio":
          case "video":
          case "document":
          case "sticker": {
            const x = m[m.type];
            e.tipo = { image: "imagen", document: "documento", sticker: "sticker", video: "video", audio: "audio" }[m.type as string]!;
            e.texto = x?.caption ?? null;
            e.media = { meta_id: x?.id, mime: x?.mime_type, nombre: x?.filename };
            break;
          }
          case "location": {
            const l = m.location ?? {};
            e.tipo = "ubicacion";
            e.texto = `[Ubicación compartida: ${l.name ?? ""} ${l.address ?? ""} (${l.latitude}, ${l.longitude})]`;
            e.datos = l;
            break;
          }
          case "interactive": {
            const r = m.interactive?.type === "list_reply" ? m.interactive.list_reply : m.interactive?.button_reply;
            e.tipo = "interactivo";
            e.texto = r?.title;
            e.datos = r;
            break;
          }
          case "button":
            e.tipo = "interactivo";
            e.texto = m.button?.text;
            e.datos = m.button;
            break;
          case "reaction":
            continue;
          case "contacts":
            e.texto = `[Contacto compartido: ${m.contacts?.[0]?.name?.formatted_name ?? ""}]`;
            break;
          default:
            e.texto = `[Mensaje de tipo ${m.type} no soportado]`;
        }
        entrantes.push(e);
      }
      for (const s of val.statuses ?? []) {
        const err = s.errors?.[0];
        estados.push({ metaId: s.id, estado: s.status, error: err ? `${err.title}: ${err.error_data?.details ?? ""}` : null });
      }
    }
  }
  return { entrantes, comentarios: [], estados };
}

export class WhatsApp {
  constructor(
    private phoneId: string,
    private token: string,
  ) {}

  private url(ruta: string) {
    return `https://graph.facebook.com/${config.graphVersion}/${this.phoneId}${ruta}`;
  }

  private async post(cuerpo: object): Promise<string | null> {
    const r = await fetch(this.url("/messages"), {
      method: "POST",
      headers: { authorization: `Bearer ${this.token}`, "content-type": "application/json" },
      body: JSON.stringify({ messaging_product: "whatsapp", recipient_type: "individual", ...cuerpo }),
    });
    const v = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(`WhatsApp ${r.status}: ${v?.error?.message ?? "error"}`);
    return v?.messages?.[0]?.id ?? null;
  }

  texto(para: string, texto: string) {
    return this.post({ to: para, type: "text", text: { preview_url: true, body: texto } });
  }

  opciones(para: string, texto: string, opciones: string[]) {
    const body = { text: texto.slice(0, 1024) };
    const interactive =
      opciones.length <= 3 && opciones.every((o) => o.length <= 20)
        ? { type: "button", body, action: { buttons: opciones.map((o, i) => ({ type: "reply", reply: { id: `op_${i}`, title: o } })) } }
        : { type: "list", body, action: { button: "Ver opciones", sections: [{ title: "Opciones", rows: opciones.slice(0, 10).map((o, i) => ({ id: `op_${i}`, title: o.slice(0, 24) })) }] } };
    return this.post({ to: para, type: "interactive", interactive });
  }

  imagen(para: string, url: string, texto?: string) {
    return this.post({ to: para, type: "image", image: { link: url, caption: texto } });
  }

  video(para: string, url: string, texto?: string) {
    return this.post({ to: para, type: "video", video: { link: url, caption: texto } });
  }

  documento(para: string, url: string, nombre: string, texto?: string) {
    return this.post({ to: para, type: "document", document: { link: url, filename: nombre, caption: texto } });
  }

  /** Audio por link (formatos que acepta WhatsApp: ogg/opus, mp3, m4a, aac, amr). */
  audioLink(para: string, url: string) {
    return this.post({ to: para, type: "audio", audio: { link: url } });
  }

  ubicacion(para: string, nombre: string, direccion: string, lat: number, lng: number) {
    return this.post({ to: para, type: "location", location: { latitude: lat, longitude: lng, name: nombre, address: direccion } });
  }

  async audio(para: string, mp3: ArrayBuffer) {
    const form = new FormData();
    form.append("messaging_product", "whatsapp");
    form.append("type", "audio/mpeg");
    form.append("file", new Blob([mp3], { type: "audio/mpeg" }), "respuesta.mp3");
    const r = await fetch(this.url("/media"), { method: "POST", headers: { authorization: `Bearer ${this.token}` }, body: form });
    const v = await r.json();
    if (!v.id) throw new Error(`no se pudo subir el audio: ${JSON.stringify(v)}`);
    return this.post({ to: para, type: "audio", audio: { id: v.id } });
  }

  /** Plantilla aprobada. `variables` completa los {{1}}, {{2}}... del cuerpo. */
  plantilla(para: string, nombre: string, idioma: string, variables: string[] = []) {
    const template: any = { name: nombre, language: { code: idioma } };
    if (variables.length) template.components = [{ type: "body", parameters: variables.map((t) => ({ type: "text", text: t })) }];
    return this.post({ to: para, type: "template", template });
  }

  /** Marca como leído y muestra "escribiendo..." (dura hasta 25 s o hasta responder). */
  async leidoEscribiendo(mensajeId: string, escribiendo: boolean) {
    await fetch(this.url("/messages"), {
      method: "POST",
      headers: { authorization: `Bearer ${this.token}`, "content-type": "application/json" },
      body: JSON.stringify({ messaging_product: "whatsapp", status: "read", message_id: mensajeId, ...(escribiendo ? { typing_indicator: { type: "text" } } : {}) }),
    });
  }

  async bajarMedia(mediaId: string): Promise<{ datos: ArrayBuffer; mime: string }> {
    const info = await (await fetch(`https://graph.facebook.com/${config.graphVersion}/${mediaId}`, { headers: { authorization: `Bearer ${this.token}` } })).json();
    if (!info.url) throw new Error(`media sin url: ${JSON.stringify(info)}`);
    const r = await fetch(info.url, { headers: { authorization: `Bearer ${this.token}` } });
    return { datos: await r.arrayBuffer(), mime: info.mime_type ?? "application/octet-stream" };
  }
}

/** Plantillas de una cuenta de WhatsApp Business. */
export async function plantillas(wabaId: string, token: string): Promise<any[]> {
  const r = await fetch(`https://graph.facebook.com/${config.graphVersion}/${wabaId}/message_templates?limit=200`, { headers: { authorization: `Bearer ${token}` } });
  const v = await r.json();
  if (v.error) throw new Error(`Meta: ${v.error.message}`);
  return v.data ?? [];
}
