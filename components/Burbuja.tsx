// Burbuja de un mensaje (servidor). Las URLs de media ya vienen firmadas.
import { FileText, ImageOff } from "lucide-react";
import type { Mensaje } from "@/lib/tipos";
import { hace } from "@/lib/tiempo";
import { Calificar } from "./Chat";
import { TextoChat } from "./ui";

const TIPOS_MEDIA = ["imagen", "audio", "video", "documento", "sticker"];

function Media({ m, url }: { m: Mensaje; url?: string }) {
  const mime: string = m.media?.mime ?? "";
  if (!url) {
    // Todavía se está descargando (o el canal no la entregó).
    return (
      <div className="media-pendiente">
        <ImageOff size={16} /> {m.media?.sin_descarga ? "Archivo no disponible" : "Cargando archivo…"}
      </div>
    );
  }
  if (m.tipo === "audio" || mime.startsWith("audio/")) {
    return <audio className="media-audio" controls preload="metadata" src={url} />;
  }
  if (m.tipo === "video" || mime.startsWith("video/")) {
    return <video className="media-video" controls preload="metadata" src={url} />;
  }
  if (m.tipo === "imagen" || m.tipo === "sticker" || mime.startsWith("image/")) {
    return (
      <a href={url} target="_blank" rel="noreferrer" title="Ver en tamaño completo">
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img className={m.tipo === "sticker" ? "media-sticker" : "media-imagen"} src={url} alt={m.texto ?? "imagen"} loading="lazy" />
      </a>
    );
  }
  return (
    <a className="media-documento" href={url} target="_blank" rel="noreferrer">
      <FileText size={22} />
      <span>{m.media?.nombre ?? "Documento"}</span>
    </a>
  );
}

export function Burbuja({ m, tz, url, calificar }: { m: Mensaje; tz: string; url?: string; calificar?: (v: 1 | -1) => Promise<void> }) {
  const opciones: string[] = Array.isArray(m.datos?.opciones) ? m.datos.opciones : [];
  const transcripcion: string | undefined = m.media?.transcripcion;
  const conMedia = Boolean(m.media) && TIPOS_MEDIA.includes(m.tipo);
  return (
    <div className={`burbuja ${m.autor}${conMedia ? " con-media" : ""}`}>
      {conMedia && <Media m={m} url={url ?? m.media?.url} />}
      {transcripcion && (
        <div className="transcripcion">
          <small>Transcripción</small> {transcripcion}
        </div>
      )}
      {m.texto && !(m.tipo === "audio" && m.texto === transcripcion) && (
        <div>
          <TextoChat texto={m.texto} />
        </div>
      )}
      {opciones.length > 0 && (
        <div className="fila" style={{ gap: 4, marginTop: 6 }}>
          {opciones.map((o) => (
            <span key={o} className="chip sin-punto">{o}</span>
          ))}
        </div>
      )}
      <div className="meta">
        {m.estado === "fallido" && <span style={{ color: "var(--peligro)" }} title={m.error ?? ""}>⚠ no enviado</span>}
        {m.autor === "bot" && calificar && <Calificar accion={calificar} actual={m.calificacion} />}
        <span>{hace(m.creado, tz)}</span>
        {m.direccion === "saliente" && m.autor !== "sistema" && <span>{m.estado === "leido" || m.estado === "entregado" ? "✓✓" : m.estado === "enviado" ? "✓" : ""}</span>}
      </div>
    </div>
  );
}
