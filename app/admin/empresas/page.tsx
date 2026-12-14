import { Building2 } from "lucide-react";
import Link from "next/link";
import { Formulario } from "@/components/Formulario";
import { Cabecera, Chip } from "@/components/ui";
import { exigirSuperadmin } from "@/lib/auth";
import { db, q } from "@/lib/db";
import { PLANTILLAS } from "@/lib/plantillas";
import type { Empresa } from "@/lib/tipos";
import { alternarActiva, crearEmpresa } from "./acciones";

export const metadata = { title: "Empresas" };

export default async function Empresas() {
  await exigirSuperadmin();
  const empresas = await q<Empresa[]>(db().from("empresas").select("*").order("nombre"));
  return (
    <>
      <Cabecera icono={Building2} titulo="Empresas" sub="Todas las empresas que usan Faro." tono="#0f766e" />
      <div className="tarjeta angosta">
        <h2>Nueva empresa</h2>
        <Formulario accion={crearEmpresa} className="pila">
          <label>Nombre<input name="nombre" required placeholder="Ej: Pizzería Napoli" /></label>
          <div className="columnas">
            <label>País<select name="pais"><option value="AR">Argentina</option><option value="CL">Chile</option></select></label>
            <label>Rubro<select name="rubro">{PLANTILLAS.map(([v, t]) => <option key={v} value={v}>{t}</option>)}</select></label>
          </div>
          <div><button className="btn primario">Crear empresa</button></div>
        </Formulario>
      </div>
      <div className="tabla">
        <table>
          <thead><tr><th>Empresa</th><th>País</th><th>Rubro</th><th>Estado</th><th /></tr></thead>
          <tbody>
            {empresas.map((e) => (
              <tr key={e.id}>
                <td><Link href={`/e/${e.id}`}><b>{e.nombre}</b></Link><br /><small>{e.slug}</small></td>
                <td>{e.pais} · {e.moneda}</td>
                <td>{PLANTILLAS.find((p) => p[0] === e.rubro)?.[1] ?? e.rubro}</td>
                <td>{e.activa ? <Chip tipo="ok">activa</Chip> : <Chip tipo="error">pausada</Chip>}</td>
                <td><Formulario accion={alternarActiva.bind(null, e.id)} silencioso><button className="btn chico">{e.activa ? "Pausar" : "Activar"}</button></Formulario></td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}
