// Instagram (API con inicio de sesión de Instagram) y Messenger: misma forma de mensajes.
import "server-only";
import { config } from "../config";
import type { Comentario, Entrante, Parseado } from "./tipos";

export function parsear(v: any, tipo: "instagram" | "messenger"): Parseado {
  const entrantes: Entrante[] = [];
  const comentarios: Comentario[] = [];
  for (const entrada of v.entry ?? []) {
    const cuenta = String(entrada.id ?? "");
    for (const ev of entrada.messaging ?? []) {
      const m = ev.message ?? {};
      const eco = Boolean(m.is_echo);
      // En un eco el "sender" es el negocio; el cliente es el "recipient".
      const cliente = eco ? ev.recipient?.id : ev.sender?.id;
      const e: Entrante = { canalTipo: tipo, canalExterno: cuenta, contactoExterno: cliente ?? "", metaId: m.mid ?? ev.postback?.mid ?? "", tipo: "texto", eco };
      if (!e.metaId || !e.contactoExterno) continue; // lecturas, reacciones y otros eventos
      if (ev.postback) {
        e.tipo = "interactivo";
        e.texto = ev.postback.title;
      } else if (typeof m.text === "string") {
        e.texto = m.text;
        if (m.quick_reply) {
          e.tipo = "interactivo";
          e.datos = m.quick_reply;
        }
        if (m.reply_to?.story) {
          e.texto = `[Respondió a tu historia] ${m.text}`;
          e.datos = { historia: m.reply_to.story };
        }
      }
      const adj = m.attachments?.[0];
      if (adj) {
        const url = adj.payload?.url;
        switch (adj.type) {
          case "image":
            e.tipo = "imagen";
            e.media = { url, mime: "image/jpeg" };
            break;
          case "audio":
            e.tipo = "audio";
            e.media = { url, mime: "audio/mp4" };
            break;
          case "video":
          case "ig_reel":
          case "reel":
            e.tipo = "video";
            e.texto = "[El cliente compartió un video]";
            e.media = { url, mime: "video/mp4", sin_descarga: true };
            break;
          case "story_mention":
            e.tipo = "mencion";
            e.texto = "[El cliente te mencionó en su historia]";
            break;
          case "share":
          case "ig_post":
            e.texto = "[El cliente compartió una publicación]";
            break;
          case "file":
            e.tipo = "documento";
            e.media = { url, mime: "application/pdf" };
            break;
        }
      }
      entrantes.push(e);
    }
    for (const c of entrada.changes ?? []) {
      if (c.field !== "comments" && c.field !== "live_comments") continue;
      const val = c.value ?? {};
      if (val.from?.id === cuenta) continue; // respuestas de la propia cuenta
      comentarios.push({ canalExterno: cuenta, comentarioId: val.id, autorId: val.from?.id ?? "", autorUsuario: val.from?.username ?? null, texto: val.text ?? "" });
    }
  }
  return { entrantes, comentarios, estados: [] };
}

export class MetaMensajeria {
  constructor(
    private tipo: string,
    private cuentaId: string,
    private token: string,
  ) {}

  private base() {
    return this.tipo === "messenger" ? `https://graph.facebook.com/${config.graphVersion}` : `https://graph.instagram.com/${config.graphVersion}`;
  }

  private async post(cuerpo: object): Promise<string | null> {
    const url = `${this.base()}/${this.tipo === "messenger" ? "me" : this.cuentaId}/messages`;
    const r = await fetch(url, { method: "POST", headers: { authorization: `Bearer ${this.token}`, "content-type": "application/json" }, body: JSON.stringify(cuerpo) });
    const v = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(`${this.tipo} ${r.status}: ${v?.error?.message ?? "error"}`);
    return v?.message_id ?? null;
  }

  texto(para: string, texto: string) {
    return this.post({ recipient: { id: para }, message: { text: texto.slice(0, 1000) } });
  }

  opciones(para: string, texto: string, opciones: string[]) {
    const quick_replies = opciones.slice(0, 13).map((o) => ({ content_type: "text", title: o.slice(0, 20), payload: o }));
    return this.post({ recipient: { id: para }, message: { text: texto, quick_replies } });
  }

  adjunto(para: string, tipo: string, url: string) {
    return this.post({ recipient: { id: para }, message: { attachment: { type: tipo, payload: { url } } } });
  }

  async accion(para: string, accion: "mark_seen" | "typing_on") {
    await this.post({ recipient: { id: para }, sender_action: accion }).catch(() => null);
  }

  /** Respuesta privada (DM) a un comentario. */
  respuestaPrivada(comentarioId: string, texto: string) {
    return this.post({ recipient: { comment_id: comentarioId }, message: { text: texto } });
  }

  async responderComentario(comentarioId: string, texto: string) {
    const r = await fetch(`${this.base()}/${comentarioId}/replies`, {
      method: "POST",
      headers: { authorization: `Bearer ${this.token}`, "content-type": "application/json" },
      body: JSON.stringify({ message: texto }),
    });
    if (!r.ok) throw new Error(`no se pudo responder el comentario: ${await r.text()}`);
  }

  async perfil(usuarioId: string): Promise<string | null> {
    try {
      const campos = this.tipo === "messenger" ? "name" : "name,username";
      const v = await (await fetch(`${this.base()}/${usuarioId}?fields=${campos}`, { headers: { authorization: `Bearer ${this.token}` } })).json();
      return v.name ?? v.username ?? null;
    } catch {
      return null;
    }
  }
}
