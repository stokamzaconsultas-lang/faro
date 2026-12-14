import { notFound } from "next/navigation";
import { BarraMovil, Riel } from "@/components/Riel";
import { exigirSesion, puedeAdministrar, puedeVer } from "@/lib/auth";
import { db } from "@/lib/db";

export default async function LayoutEmpresa({ children, params }: { children: React.ReactNode; params: Promise<{ eid: string }> }) {
  const { eid } = await params;
  const s = await exigirSesion();
  if (!puedeVer(s, eid)) notFound();
  const { count } = await db().from("conversaciones").select("id", { count: "exact", head: true }).eq("empresa_id", eid).eq("estado", "humano");
  const nombre = s.membresias.find((m) => m.empresa.id === eid)?.empresa.nombre ?? "";
  return (
    <div className="app">
      <Riel
        empresa={eid}
        empresas={s.membresias.map((m) => m.empresa)}
        esAdmin={puedeAdministrar(s, eid)}
        esSuperadmin={s.esSuperadmin}
        usuario={{ nombre: s.nombre, email: s.email }}
        esperando={count ?? 0}
      />
      <main className="contenido">
        <BarraMovil titulo={nombre} />
        {children}
      </main>
    </div>
  );
}
