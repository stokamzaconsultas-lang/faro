"use client";
// Formulario que llama a una Server Action, muestra el resultado y refresca los datos.
import { useRouter } from "next/navigation";
import { useActionState, useEffect, useRef } from "react";
import type { Resultado } from "@/lib/acciones";

type Accion = (previo: Resultado | null, datos: FormData) => Promise<Resultado>;

export function Formulario({
  accion,
  children,
  className,
  limpiar = false,
  confirmar,
  silencioso = false,
  style,
}: {
  accion: Accion;
  children: React.ReactNode;
  className?: string;
  /** Vaciar el formulario si salió bien. */
  limpiar?: boolean;
  /** Pregunta de confirmación antes de enviar. */
  confirmar?: string;
  /** No mostrar el aviso de éxito (solo errores). */
  silencioso?: boolean;
  style?: React.CSSProperties;
}) {
  const [estado, enviar, pendiente] = useActionState(accion, null);
  const router = useRouter();
  const ref = useRef<HTMLFormElement>(null);

  useEffect(() => {
    if (!estado) return;
    if (estado.ok) {
      if (estado.ir) router.push(estado.ir);
      else router.refresh();
      if (limpiar) ref.current?.reset();
    }
  }, [estado, limpiar, router]);

  return (
    <form
      ref={ref}
      action={enviar}
      className={className}
      style={style}
      aria-busy={pendiente}
      onSubmit={(e) => {
        if (confirmar && !window.confirm(confirmar)) e.preventDefault();
      }}
    >
      {children}
      {estado && (!estado.ok || !silencioso) && (
        <div className={`alerta ${estado.ok ? "ok" : "error"}`} role="status" style={{ margin: "4px 0 0", gridColumn: "1 / -1" }}>
          {estado.msg}
          {estado.detalle && (
            <div style={{ marginTop: 6 }}>
              <code>{estado.detalle}</code>
            </div>
          )}
        </div>
      )}
    </form>
  );
}

/** Botón de envío que se deshabilita mientras la acción corre. */
export function Enviar({ children, className = "btn primario", name, value, formAction }: { children: React.ReactNode; className?: string; name?: string; value?: string; formAction?: any }) {
  return (
    <button className={className} name={name} value={value} formAction={formAction}>
      {children}
    </button>
  );
}
