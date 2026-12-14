// Burbuja de un mensaje (servidor). Las URLs de media ya vienen firmadas.
import type { Mensaje } from "@/lib/tipos";
import { hace } from "@/lib/tiempo";
import { Calificar } from "./Chat";
import { TextoChat } from "./ui";

export function Burbuja({ m, tz, url, calificar }: { m: Mensaje; tz: string; url?: string; calificar?: (v: 1 | -1) => Promise<void> }) {
  const mime: string = m.media?.mime ?? "";
  const opciones: string[] = Array.isArray(m.datos?.opciones) ? m.datos.opciones : [];
  const transcripcion: string | undefined = m.media?.transcripcion;
  return (
    <div className={`burbuja ${m.autor}`}>
      {url && (m.tipo === "imagen" || mime.startsWith("image/")) && (
        <a href={url} target="_blank" rel="noreferrer">
          {/* eslint-disable-next-line @next/next/no-img-element */}
          <img src={url} alt="imagen" loading="lazy" />
        </a>
      )}
      {url && m.tipo === "audio" && <audio controls src={url} />}
      {url && m.tipo === "video" && <video controls src={url} />}
      {url && m.tipo === "documento" && (
        <a href={url} target="_blank" rel="noreferrer">
          📎 {m.media?.nombre ?? "Archivo"}
        </a>
      )}
      {m.tipo === "audio" && m.autor === "cliente" ? (
        transcripcion && (
          <div>
            <small>🎤 </small>
            {transcripcion}
          </div>
        )
      ) : (
        m.texto && (
          <div>
            <TextoChat texto={m.texto} />
          </div>
        )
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
