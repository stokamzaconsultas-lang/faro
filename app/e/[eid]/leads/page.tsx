import { Download, Star } from "lucide-react";
import Link from "next/link";
import { Formulario } from "@/components/Formulario";
import { SelectAuto } from "@/components/SelectAuto";
import { Cabecera, Chip, Vacio } from "@/components/ui";
import { VACIO } from "@/lib/imagenes";
import { exigir, puedeOperar } from "@/lib/auth";
import { db, q } from "@/lib/db";
import * as motor from "@/lib/motor";
import { hace } from "@/lib/tiempo";
import { estadoLead } from "./acciones";

export const metadata = { title: "Leads" };
const ESTADOS = ["nuevo", "contactado", "ganado", "perdido"];

export default async function Leads({ params, searchParams }: { params: Promise<{ eid: string }>; searchParams: Promise<{ estado?: string; puntaje?: string }> }) {
  const { eid } = await params;
  const { estado = "", puntaje = "" } = await searchParams;
  const s = await exigir(eid, "ver");
  const tz = (await motor.empresa(eid)).zona_horaria;
  let consulta = db().from("leads").select("*,contactos(nombre,telefono,email,canal_tipo)").eq("empresa_id", eid);
  if (estado) consulta = consulta.eq("estado", estado);
  if (puntaje) consulta = consulta.eq("puntaje", puntaje);
  const leads = await q<any[]>(consulta.order("creado", { ascending: false }).limit(300));
  const puede = puedeOperar(s, eid);
  return (
    <>
      <Cabecera icono={Star} titulo="Leads" sub="Posibles clientes que el bot detectó, con lo que buscan y qué tan calientes están." tono="#f59e0b">
        <a className="btn" href={`/e/${eid}/leads.csv?estado=${estado}&puntaje=${puntaje}`}><Download /> Exportar CSV</a>
      </Cabecera>
      <form method="get" className="fila" style={{ marginBottom: 16 }}>
        <SelectAuto name="estado" defaultValue={estado} opciones={[["", "Todos los estados"], ...ESTADOS.map((e) => [e, e] as [string, string])]} />
        <SelectAuto name="puntaje" defaultValue={puntaje} opciones={[["", "Todos los puntajes"], ["caliente", "caliente"], ["tibio", "tibio"], ["frio", "frío"]]} />
      </form>
      {leads.length === 0 ? (
        <Vacio icono={Star} titulo="Todavía no hay leads" imagen={VACIO.leads}>El bot los guarda cuando alguien muestra interés concreto.</Vacio>
      ) : (
        <div className="tabla">
          <table>
            <thead><tr><th>Contacto</th><th>Qué busca</th><th>Puntaje</th><th>Estado</th><th>Fecha</th></tr></thead>
            <tbody>
              {leads.map((l) => {
                const c = l.contactos ?? {};
                const otros = Object.entries(l.datos ?? {}).filter(([k]) => k !== "resumen").map(([k, v]) => `${k}: ${v}`).join(" · ");
                return (
                  <tr key={l.id}>
                    <td>
                      <b>{c.nombre ?? "Sin nombre"}</b><br />
                      <small>{c.telefono ?? c.email ?? ""}</small>
                      {l.conversacion_id && (<><br /><Link href={`/e/${eid}/bandeja?c=${l.conversacion_id}`}><small>Ver chat →</small></Link></>)}
                    </td>
                    <td style={{ maxWidth: 380 }}>{l.datos?.resumen}<br /><small>{otros}</small></td>
                    <td><Chip tipo={l.puntaje === "caliente" ? "error" : l.puntaje === "tibio" ? "aviso" : ""}>{l.puntaje}</Chip></td>
                    <td>
                      {puede ? (
                        <Formulario accion={estadoLead.bind(null, eid, l.id)} silencioso>
                          <SelectAuto name="estado" defaultValue={l.estado} opciones={ESTADOS.map((e) => [e, e])} />
                        </Formulario>
                      ) : l.estado}
                    </td>
                    <td><small>{hace(l.creado, tz)}</small></td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}
