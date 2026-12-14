import Link from "next/link";
import { Faro } from "./Faro";

export function Legal({ titulo, children }: { titulo: string; children: React.ReactNode }) {
  return (
    <main className="legal">
      <Link href="/" className="marca" style={{ marginBottom: 28 }}>
        <span className="marca-ico"><Faro tamano={24} /></span>
        <span className="marca-texto"><b>Faro</b></span>
      </Link>
      <div className="tarjeta">
        <h1>{titulo}</h1>
        <p className="suave">Última actualización: diciembre de 2026</p>
        {children}
      </div>
    </main>
  );
}
