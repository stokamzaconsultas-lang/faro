import { BarraMovil, Riel } from "@/components/Riel";
import { exigirSesion } from "@/lib/auth";

export default async function LayoutCuenta({ children }: { children: React.ReactNode }) {
  const s = await exigirSesion();
  return (
    <div className="app">
      <Riel empresa={null} empresas={s.membresias.map((m) => m.empresa)} esAdmin={false} esSuperadmin={s.esSuperadmin} usuario={{ nombre: s.nombre, email: s.email }} />
      <main className="contenido">
        <BarraMovil titulo="Faro" />
        {children}
      </main>
    </div>
  );
}
