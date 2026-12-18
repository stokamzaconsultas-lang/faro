"use client";
// Piezas interactivas del chat: compositor con atajos, scroll al final, calificación y sugerencias.
import { FileText, Film, Mic, Paperclip, ThumbsDown, ThumbsUp, X } from "lucide-react";
import { useRouter } from "next/navigation";
import { useActionState, useEffect, useLayoutEffect, useRef, useState, useTransition } from "react";
import type { Resultado } from "@/lib/acciones";

/** Mantiene el contenedor scrolleado al final salvo que el usuario haya subido a leer. */
export function ScrollAlFinal({ id, dependencia }: { id: string; dependencia: unknown }) {
  const pegado = useRef(true);
  useEffect(() => {
    const el = document.getElementById(id);
    if (!el) return;
    const onScroll = () => (pegado.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80);
    el.addEventListener("scroll", onScroll);
    return () => el.removeEventListener("scroll", onScroll);
  }, [id]);
  useLayoutEffect(() => {
    const el = document.getElementById(id);
    if (el && pegado.current) el.scrollTop = el.scrollHeight;
  }, [id, dependencia]);
  return null;
}

export function Compositor({
  accion,
  atajos = {},
  placeholder = "Escribí tu respuesta…",
  sugerencia,
  adjuntos = false,
}: {
  accion: (p: Resultado | null, f: FormData) => Promise<Resultado>;
  atajos?: Record<string, string>;
  placeholder?: string;
  sugerencia?: string | null;
  /** Permite adjuntar imágenes, audios, videos y PDFs. */
  adjuntos?: boolean;
}) {
  const [estado, enviar, pendiente] = useActionState(accion, null);
  const router = useRouter();
  const form = useRef<HTMLFormElement>(null);
  const area = useRef<HTMLTextAreaElement>(null);
  const [archivo, setArchivo] = useState<File | null>(null);
  const [vista, setVista] = useState<string | null>(null);
  useEffect(() => {
    if (estado?.ok) {
      form.current?.reset();
      setArchivo(null);
      router.refresh();
    }
  }, [estado, router]);
  useEffect(() => {
    if (!archivo || !archivo.type.startsWith("image/")) return setVista(null);
    const url = URL.createObjectURL(archivo);
    setVista(url);
    return () => URL.revokeObjectURL(url);
  }, [archivo]);
  const muyPesado = archivo !== null && archivo.size > 4_000_000;
  return (
    <div className="compositor">
      {sugerencia && (
        <div className="sugerencia">
          <span>💡</span>
          <p>{sugerencia}</p>
          <button type="button" className="btn chico suave" onClick={() => { if (area.current) { area.current.value = sugerencia; area.current.focus(); } }}>
            Usar
          </button>
        </div>
      )}
      {archivo && (
        <div className="adjunto-previa">
          {/* eslint-disable-next-line @next/next/no-img-element */}
          {vista ? <img src={vista} alt="" /> : <span className="adjunto-ico">{archivo.type.startsWith("audio/") ? <Mic /> : archivo.type.startsWith("video/") ? <Film /> : <FileText />}</span>}
          <div style={{ flex: 1, minWidth: 0 }}>
            <b style={{ display: "block", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{archivo.name}</b>
            <small style={{ color: muyPesado ? "var(--peligro)" : undefined }}>{(archivo.size / 1_000_000).toFixed(1)} MB{muyPesado ? " · máximo 4 MB" : " · podés sumar un texto"}</small>
          </div>
          <button type="button" className="btn icono fantasma chico" aria-label="Quitar adjunto" onClick={() => { setArchivo(null); const i = form.current?.querySelector<HTMLInputElement>("input[type=file]"); if (i) i.value = ""; }}>
            <X />
          </button>
        </div>
      )}
      <form ref={form} action={enviar}>
        {adjuntos && (
          <label className="btn icono fantasma" title="Adjuntar imagen, audio, video o PDF" style={{ flex: "none", height: 46 }}>
            <Paperclip />
            <input type="file" name="archivo" hidden accept="image/*,audio/*,video/mp4,application/pdf" onChange={(e) => setArchivo(e.currentTarget.files?.[0] ?? null)} />
          </label>
        )}
        <textarea
          ref={area}
          name="texto"
          rows={1}
          required={!archivo}
          placeholder={archivo ? "Agregá un texto (opcional)…" : placeholder}
          disabled={pendiente}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              if ((e.currentTarget.value.trim() || archivo) && !muyPesado) form.current?.requestSubmit();
            }
          }}
          onInput={(e) => {
            const t = e.currentTarget;
            const m = t.value.match(/(^|\s)\/([a-z0-9_-]+) $/);
            if (m && atajos[m[2]]) t.value = t.value.slice(0, t.value.length - m[2].length - 2) + atajos[m[2]];
          }}
        />
        <button className="btn primario" disabled={pendiente || muyPesado}>
          {pendiente ? "…" : "Enviar"}
        </button>
      </form>
      {estado && !estado.ok && <div className="alerta error" style={{ margin: 0 }}>{estado.msg}</div>}
    </div>
  );
}

export function Calificar({ accion, actual }: { accion: (v: 1 | -1) => Promise<void>; actual: number | null }) {
  const [pendiente, iniciar] = useTransition();
  const router = useRouter();
  const votar = (v: 1 | -1) => iniciar(async () => { await accion(v); router.refresh(); });
  return (
    <span className="calificar" aria-busy={pendiente}>
      <button type="button" title="Buena respuesta (se usa como ejemplo)" className={actual === 1 ? "elegido" : ""} onClick={() => votar(1)}>
        <ThumbsUp size={12} />
      </button>
      <button type="button" title="Mala respuesta" className={actual === -1 ? "elegido" : ""} onClick={() => votar(-1)}>
        <ThumbsDown size={12} />
      </button>
    </span>
  );
}
