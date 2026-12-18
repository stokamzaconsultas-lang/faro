import { ArrowLeft, Inbox, MessagesSquare, Sparkles } from "lucide-react";
import Link from "next/link";
import { AutoRefrescar } from "@/components/AutoRefrescar";
import { Burbuja } from "@/components/Burbuja";
import { Compositor, ScrollAlFinal } from "@/components/Chat";
import { Formulario } from "@/components/Formulario";
import { Cabecera, Chip, Vacio } from "@/components/ui";
import { VACIO } from "@/lib/imagenes";
import { exigir, puedeOperar } from "@/lib/auth";
import { db, q, urlFirmada, urlPublicaArchivo } from "@/lib/db";
import * as motor from "@/lib/motor";
import type { Contacto, Conversacion, Mensaje } from "@/lib/tipos";
import { nombreVisible } from "@/lib/tipos";
import { hace } from "@/lib/tiempo";
import * as acc from "./acciones";

export const metadata = { title: "Bandeja" };

const FILTROS: [string, string][] = [
  ["todos", "Todos"],
  ["esperando", "Esperan a una persona"],
  ["mios", "Míos"],
  ["bot", "Con el bot"],
  ["cerradas", "Cerrados"],
];

const ETIQUETA_MEDIA: Record<string, string> = { imagen: "📷 Foto", audio: "🎤 Audio", video: "🎬 Video", documento: "📎 Documento", sticker: "Sticker", ubicacion: "📍 Ubicación" };

const icono = (t: string) => ({ whatsapp: "🟢", instagram: "🟣", messenger: "🔵", prueba: "🧪" })[t] ?? "💬";

export default async function Bandeja({ params, searchParams }: { params: Promise<{ eid: string }>; searchParams: Promise<{ c?: string; f?: string; q?: string }> }) {
  const { eid } = await params;
  const { c: cid, f = "todos", q: buscar = "" } = await searchParams;
  const s = await exigir(eid, "ver");
  const emp = await motor.empresa(eid);
  const tz = emp.zona_horaria;

  let consulta = db().from("conversaciones").select("*,contactos(nombre,telefono,id_externo,canal_tipo)").eq("empresa_id", eid).eq("es_prueba", false);
  if (f === "esperando") consulta = consulta.eq("estado", "humano");
  else if (f === "mios") consulta = consulta.eq("asignado_a", s.usuarioId).neq("estado", "cerrada");
  else if (f === "bot") consulta = consulta.eq("estado", "bot");
  else if (f === "cerradas") consulta = consulta.eq("estado", "cerrada");
  else consulta = consulta.neq("estado", "cerrada");
  if (buscar.trim()) {
    const limpio = buscar.replace(/[,()*]/g, " ");
    const ids = await q<{ id: string }[]>(db().from("contactos").select("id").eq("empresa_id", eid).or(`nombre.ilike.*${limpio}*,telefono.ilike.*${limpio}*`).limit(50));
    consulta = consulta.in("contacto_id", ids.length ? ids.map((i) => i.id) : ["00000000-0000-0000-0000-000000000000"]);
  }
  const convs = await q<any[]>(consulta.order("ultimo_mensaje", { ascending: false }).limit(80));
  const ultimos = new Map<string, string>();
  if (convs.length) {
    const ms = await q<any[]>(db().from("mensajes").select("conversacion_id,texto,tipo,autor").in("conversacion_id", convs.map((x) => x.id)).neq("autor", "sistema").order("id", { ascending: false }).limit(400));
    for (const m of ms) {
      if (!ultimos.has(m.conversacion_id)) ultimos.set(m.conversacion_id, `${m.autor === "bot" ? "🤖 " : m.autor === "humano" ? "Vos: " : ""}${m.texto ?? ETIQUETA_MEDIA[m.tipo] ?? `[${m.tipo}]`}`);
    }
  }
  const qs = (extra: string) => `/e/${eid}/bandeja?f=${f}${buscar ? `&q=${encodeURIComponent(buscar)}` : ""}${extra}`;

  return (
    <>
      <AutoRefrescar ms={4000} />
      <Cabecera icono={Inbox} titulo="Bandeja" sub="Todas las conversaciones de WhatsApp, Instagram y Messenger, en vivo." tono="#0ea5e9">
        <form method="get" action={`/e/${eid}/bandeja`}>
          <input type="hidden" name="f" value={f} />
          <input type="search" name="q" defaultValue={buscar} placeholder="Buscar contacto" style={{ width: 220 }} />
        </form>
      </Cabecera>
      <div className="pestanas">
        {FILTROS.map(([v, t]) => (
          <Link key={v} href={`/e/${eid}/bandeja?f=${v}`} className={f === v ? "activa" : ""}>
            {t}
          </Link>
        ))}
      </div>
      <div className={`bandeja${cid ? " con-chat" : ""}`}>
        <div className="lista-chats">
          {convs.length === 0 && <Vacio icono={MessagesSquare} titulo="No hay chats acá" imagen={VACIO.bandeja}>Cuando te escriban, aparecen en esta lista.</Vacio>}
          {convs.map((c) => {
            const ct = c.contactos ?? {};
            return (
              <Link key={c.id} href={qs(`&c=${c.id}`)} className={`chat-item${c.id === cid ? " activo" : ""}`}>
                <div className="linea1">
                  <span>
                    {icono(ct.canal_tipo)} {ct.nombre || ct.telefono || ct.id_externo}
                  </span>
                  <small style={{ fontWeight: 400 }}>{hace(c.ultimo_mensaje, tz)}</small>
                </div>
                <div className="linea2">
                  <span>{ultimos.get(c.id) ?? ""}</span>
                  <span className="fila" style={{ gap: 4, flexWrap: "nowrap" }}>
                    {c.estado === "humano" && <Chip tipo="aviso">persona</Chip>}
                    {c.no_leidos > 0 && <span className="badge">{c.no_leidos}</span>}
                  </span>
                </div>
              </Link>
            );
          })}
        </div>
        <div className="panel-chat">
          {cid ? (
            <PanelChat eid={eid} cid={cid} tz={tz} puede={puedeOperar(s, eid)} volver={qs("")} />
          ) : (
            <div style={{ margin: "auto", padding: 24 }}>
              <Vacio icono={Inbox} titulo="Elegí un chat" imagen={VACIO.bandeja}>Vas a ver la conversación, la ficha del cliente y las sugerencias de la IA.</Vacio>
            </div>
          )}
        </div>
      </div>
    </>
  );
}

async function urlMedia(m: Mensaje): Promise<string | undefined> {
  if (!m.media) return undefined;
  if (m.media.path) return m.media.bucket === "publico" ? urlPublicaArchivo("publico", m.media.path) : await urlFirmada(m.media.bucket ?? "media", m.media.path);
  return m.media.url;
}

async function PanelChat({ eid, cid, tz, puede, volver }: { eid: string; cid: string; tz: string; puede: boolean; volver: string }) {
  const conv = await q<Conversacion | null>(db().from("conversaciones").select("*").eq("id", cid).eq("empresa_id", eid).maybeSingle());
  if (!conv) return <Vacio icono={Inbox} titulo="Chat no encontrado" />;
  const [ct, mensajes, notas, rapidas, miembros] = await Promise.all([
    motor.contacto(conv.contacto_id) as Promise<Contacto>,
    q<Mensaje[]>(db().from("mensajes").select("*").eq("conversacion_id", cid).order("id", { ascending: false }).limit(150)),
    q<any[]>(db().from("notas").select("texto,creada,perfiles(nombre)").eq("conversacion_id", cid).order("id")),
    q<any[]>(db().from("respuestas_rapidas").select("atajo,texto").eq("empresa_id", eid)),
    q<any[]>(db().from("membresias").select("usuario_id,perfiles(nombre)").eq("empresa_id", eid).neq("rol", "lectura")),
  ]);
  if (conv.no_leidos > 0) await db().from("conversaciones").update({ no_leidos: 0 }).eq("id", cid);
  mensajes.reverse();
  const urls = await Promise.all(mensajes.map(urlMedia));
  const ventana = motor.ventanaAbierta(conv);
  const atajos = Object.fromEntries(rapidas.map((r) => [r.atajo, r.texto]));
  const ficha = Object.entries(ct.ficha ?? {})
    .map(([k, v]) => `${k}: ${v}`)
    .join("\n");

  return (
    <>
      <div className="chat-cabecera">
        <Link href={volver} className="btn icono fantasma chico" aria-label="Volver">
          <ArrowLeft />
        </Link>
        <div style={{ flex: 1, minWidth: 0 }}>
          <b>
            {icono(ct.canal_tipo)} {nombreVisible(ct)}
          </b>
          <br />
          <small>
            {ct.telefono ?? ""} {ct.etiquetas.join(" · ")}
          </small>
        </div>
        {conv.estado === "humano" ? <Chip tipo="aviso">Atiende una persona</Chip> : conv.estado === "cerrada" ? <Chip>Cerrado</Chip> : <Chip tipo="info">Atiende el bot</Chip>}
        {puede && (
          <>
            {conv.estado === "humano" ? (
              <Formulario accion={acc.accion.bind(null, eid, cid, "liberar")} silencioso>
                <button className="btn chico">Devolver al bot</button>
              </Formulario>
            ) : (
              <Formulario accion={acc.accion.bind(null, eid, cid, "tomar")} silencioso>
                <button className="btn chico primario">Tomar chat</button>
              </Formulario>
            )}
            {conv.estado !== "cerrada" && (
              <Formulario accion={acc.accion.bind(null, eid, cid, "cerrar")} silencioso>
                <button className="btn chico fantasma">Cerrar</button>
              </Formulario>
            )}
          </>
        )}
      </div>
      {conv.resumen && (
        <div className="resumen-ia">
          <Sparkles size={14} style={{ verticalAlign: -2 }} /> <b>Resumen:</b> {conv.resumen}
        </div>
      )}
      <details style={{ background: "var(--blanco)", borderBottom: "1px solid var(--linea)" }}>
        <summary style={{ padding: "10px 16px", cursor: "pointer", fontWeight: 600, fontSize: 14 }}>Ficha, notas y asignación</summary>
        <div className="pila" style={{ padding: "8px 16px 16px" }}>
          {puede && (
            <div className="fila">
              <Formulario accion={acc.accion.bind(null, eid, cid, "resumir")}>
                <button className="btn chico suave">
                  <Sparkles /> Resumir con IA
                </button>
              </Formulario>
              {conv.estado === "humano" && (
                <Formulario accion={acc.accion.bind(null, eid, cid, "sugerir")}>
                  <button className="btn chico suave">💡 Sugerir respuesta</button>
                </Formulario>
              )}
            </div>
          )}
          <Formulario accion={acc.etiquetasYAsignacion.bind(null, eid, cid)} className="columnas">
            <label>
              Etiquetas del chat
              <input name="etiquetas" defaultValue={conv.etiquetas.join(", ")} placeholder="venta, reclamo, vip" disabled={!puede} />
            </label>
            <label>
              Asignado a
              <select name="usuario" defaultValue={conv.asignado_a ?? ""} disabled={!puede}>
                <option value="">Nadie</option>
                {miembros.map((m) => (
                  <option key={m.usuario_id} value={m.usuario_id}>
                    {m.perfiles?.nombre ?? m.usuario_id}
                  </option>
                ))}
              </select>
            </label>
            {puede && (
              <div>
                <button className="btn chico">Guardar</button>
              </div>
            )}
          </Formulario>
          <Formulario accion={acc.guardarContacto.bind(null, eid, ct.id)} className="pila">
            <b>Ficha del contacto</b>
            <div className="columnas">
              <label>Nombre<input name="nombre" defaultValue={ct.nombre ?? ""} disabled={!puede} /></label>
              <label>Email<input name="email" defaultValue={ct.email ?? ""} disabled={!puede} /></label>
              <label>Teléfono<input name="telefono" defaultValue={ct.telefono ?? ""} disabled={!puede} /></label>
              <label>Etiquetas (para campañas)<input name="etiquetas" defaultValue={ct.etiquetas.join(", ")} disabled={!puede} /></label>
            </div>
            <label>
              Lo que el bot sabe (clave: valor, uno por línea)
              <textarea name="ficha" defaultValue={ficha} disabled={!puede} />
            </label>
            {ct.resumen && <small>Historial: {ct.resumen}</small>}
            {puede && (
              <div className="fila">
                <label className="check"><input type="checkbox" name="baja_marketing" defaultChecked={ct.baja_marketing} /> No enviarle campañas</label>
                <label className="check"><input type="checkbox" name="bloqueado" defaultChecked={ct.bloqueado} /> Bloqueado (el bot lo ignora)</label>
                <button className="btn chico">Guardar ficha</button>
              </div>
            )}
          </Formulario>
          <div>
            <b>Notas internas</b>
            <div className="pila" style={{ gap: 6, margin: "8px 0" }}>
              {notas.map((n, i) => (
                <div key={i} className="alerta aviso" style={{ margin: 0 }}>
                  {n.texto} <small>— {n.perfiles?.nombre ?? ""}</small>
                </div>
              ))}
            </div>
            {puede && (
              <Formulario accion={acc.nota.bind(null, eid, cid)} className="fila" limpiar silencioso>
                <input name="texto" placeholder="Nota que el cliente no ve" required style={{ flex: 1 }} />
                <button className="btn chico">Agregar</button>
              </Formulario>
            )}
          </div>
        </div>
      </details>
      <div className="mensajes" id="mensajes">
        {mensajes.map((m, i) => (
          <Burbuja key={m.id} m={m} tz={tz} url={urls[i]} calificar={puede ? acc.calificar.bind(null, eid, m.id) : undefined} />
        ))}
      </div>
      <ScrollAlFinal id="mensajes" dependencia={mensajes.length} />
      {puede &&
        (ventana ? (
          <Compositor adjuntos accion={acc.enviar.bind(null, eid, cid)} atajos={atajos} placeholder="Escribí tu respuesta… (/atajo para respuestas rápidas)" sugerencia={conv.estado === "humano" ? conv.sugerencia : null} />
        ) : (
          <div className="compositor">
            <div className="alerta aviso" style={{ margin: 0 }}>Pasaron más de 24 h desde el último mensaje del cliente: Meta solo permite enviar plantillas aprobadas (Campañas).</div>
          </div>
        ))}
    </>
  );
}
