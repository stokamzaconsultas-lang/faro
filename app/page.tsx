import { redirect } from "next/navigation";
import { exigirSesion } from "@/lib/auth";
import { salir } from "./login/acciones";

export default async function Inicio() {
  const s = await exigirSesion();
  if (s.membresias[0]) redirect(`/e/${s.membresias[0].empresa.id}`);
  if (s.esSuperadmin) redirect("/admin/empresas");
  return (
    <main className="login" style={{ placeItems: "center", gridTemplateColumns: "1fr" }}>
      <div className="tarjeta angosta">
        <h1>Todavía no tenés empresas asignadas</h1>
        <p>Pedile a un administrador que te sume a su equipo.</p>
        <form action={salir}>
          <button className="btn">Salir</button>
        </form>
      </div>
    </main>
  );
}
