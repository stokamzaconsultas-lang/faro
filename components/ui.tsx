// Componentes de presentación compartidos (servidor).
import type { LucideIcon } from "lucide-react";

export function Cabecera({ icono: Icono, titulo, sub, tono, imagen, children }: { icono: LucideIcon; titulo: string; sub?: string; tono?: string; imagen?: string; children?: React.ReactNode }) {
  return (
    <header className="cabecera" style={tono ? ({ "--tono": tono } as React.CSSProperties) : undefined}>
      {imagen ? (
        // eslint-disable-next-line @next/next/no-img-element
        <img className="cabecera-avatar" src={imagen} alt="" />
      ) : (
        <div className="cabecera-ico">
          <Icono />
        </div>
      )}
      <div>
        <h1>{titulo}</h1>
        {sub && <p>{sub}</p>}
      </div>
      {children && <div className="acciones">{children}</div>}
    </header>
  );
}

export function Vacio({ icono: Icono, titulo, imagen, children }: { icono: LucideIcon; titulo: string; imagen?: string; children?: React.ReactNode }) {
  return (
    <div className={`vacio${imagen ? " con-imagen" : ""}`}>
      {imagen ? (
        // eslint-disable-next-line @next/next/no-img-element
        <img className="vacio-img" src={imagen} alt="" loading="lazy" />
      ) : (
        <div className="vacio-ico">
          <Icono />
        </div>
      )}
      <b>{titulo}</b>
      {children && <div style={{ maxWidth: "46ch" }}>{children}</div>}
    </div>
  );
}

export function Chip({ children, tipo = "" }: { children: React.ReactNode; tipo?: "" | "ok" | "error" | "aviso" | "info" }) {
  return <span className={`chip ${tipo}`}>{children}</span>;
}

export function Kpi({ icono: Icono, valor, etiqueta, tono }: { icono: LucideIcon; valor: React.ReactNode; etiqueta: string; tono?: string }) {
  return (
    <div className="kpi" style={tono ? ({ "--tono": tono } as React.CSSProperties) : undefined}>
      <div className="kpi-ico">
        <Icono />
      </div>
      <div className="valor">{valor}</div>
      <div className="etiqueta">{etiqueta}</div>
    </div>
  );
}

/** Texto de chat: saltos de línea y *negritas* de WhatsApp. */
export function TextoChat({ texto }: { texto: string }) {
  const partes = texto.split(/(\*[^*\n]+\*)/g);
  return (
    <>
      {partes.map((p, i) =>
        /^\*[^*]+\*$/.test(p) ? (
          <b key={i}>{p.slice(1, -1)}</b>
        ) : (
          p.split("\n").map((l, j, arr) => (
            <span key={`${i}-${j}`}>
              {l}
              {j < arr.length - 1 && <br />}
            </span>
          ))
        ),
      )}
    </>
  );
}
