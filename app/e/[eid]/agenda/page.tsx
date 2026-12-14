import { CalendarDays, CalendarPlus } from "lucide-react";
import Link from "next/link";
import { Formulario } from "@/components/Formulario";
import { SelectAuto } from "@/components/SelectAuto";
import { Cabecera, Chip, Vacio } from "@/components/ui";
import { VACIO } from "@/lib/imagenes";
import * as agenda from "@/lib/agenda";
import { exigir, puedeAdministrar, puedeOperar } from "@/lib/auth";
import { db, q } from "@/lib/db";
import * as motor from "@/lib/motor";
import { DIAS, fechaLocal, formato, localAUtc, partes, sumarDias } from "@/lib/tiempo";
import { PestanasAgenda } from "@/components/PestanasAgenda";
import { crearTurno, estadoTurno } from "./acciones";

export const metadata = { title: "Agenda" };

export default async function Agenda({ params, searchParams }: { params: Promise<{ eid: string }>; searchParams: Promise<{ desde?: string }> }) {
  const { eid } = await params;
  const s = await exigir(eid, "ver");
  const emp = await motor.empresa(eid);
  const tz = emp.zona_horaria;
  const hoy = fechaLocal(new Date(), tz);
  const pedido = (await searchParams).desde;
  const desde = pedido && /^\d{4}-\d{2}-\d{2}$/.test(pedido) ? pedido : hoy;
  const ini = localAUtc(desde, "00:00", tz);
  const fin = new Date(ini.getTime() + 14 * 86_400_000);
  const [turnos, servicios, profesionales] = await Promise.all([
    q<any[]>(
      db()
        .from("turnos")
        .select("*,servicios(nombre),profesionales(nombre),contactos(nombre,telefono)")
        .eq("empresa_id", eid)
        .gte("inicio", ini.toISOString())
        .lt("inicio", fin.toISOString())
        .neq("estado", "cancelado")
        .order("inicio"),
    ),
    agenda.servicios(eid),
    q<any[]>(db().from("profesionales").select("id,nombre").eq("empresa_id", eid).eq("activo", true)),
  ]);
  const porDia = new Map<string, any[]>();
  for (const t of turnos) {
    const d = fechaLocal(new Date(t.inicio), tz);
    porDia.set(d, [...(porDia.get(d) ?? []), t]);
  }
  const puede = puedeOperar(s, eid);
  const colores: Record<string, string> = { pendiente_pago: "#f59e0b", completado: "#10b981", ausente: "#ef4444" };

  return (
    <>
      <Cabecera icono={CalendarDays} titulo="Agenda" sub="Los turnos que reserva el bot y los que cargás a mano." tono="#10b981" />
      {puedeAdministrar(s, eid) && <PestanasAgenda eid={eid} activa="turnos" />}
      <div className="fila" style={{ marginBottom: 12 }}>
        <Link className="btn chico" href={`/e/${eid}/agenda?desde=${sumarDias(desde, -14)}`}>← Anteriores</Link>
        <b>{desde.slice(8, 10)}/{desde.slice(5, 7)} al {sumarDias(desde, 13).slice(8, 10)}/{sumarDias(desde, 13).slice(5, 7)}</b>
        <Link className="btn chico" href={`/e/${eid}/agenda?desde=${sumarDias(desde, 14)}`}>Siguientes →</Link>
        {desde !== hoy && <Link className="btn chico fantasma" href={`/e/${eid}/agenda`}>Hoy</Link>}
      </div>
      {servicios.length === 0 && (
        <div className="alerta info">
          Todavía no hay servicios. {puedeAdministrar(s, eid) && <Link href={`/e/${eid}/agenda/config`}>Cargá servicios y profesionales</Link>} para que el bot pueda dar turnos.
        </div>
      )}
      {porDia.size === 0 && <Vacio icono={CalendarDays} titulo="Sin turnos en estas dos semanas" imagen={VACIO.agenda}>Cuando el bot o el equipo reserven, aparecen acá.</Vacio>}
      {[...porDia.entries()].map(([dia, ts]) => (
        <div className="dia" key={dia}>
          <h3>{DIAS[partes(localAUtc(dia, "12:00", tz), tz).diaSemana]} {dia.slice(8, 10)}/{dia.slice(5, 7)}</h3>
          {ts.map((t) => (
            <div className="turno" key={t.id} style={{ "--color-turno": colores[t.estado] } as React.CSSProperties}>
              <span className="hora">{formato(new Date(t.inicio), tz, "hora")}–{formato(new Date(t.fin), tz, "hora")}</span>
              <div style={{ flex: 1, minWidth: 180 }}>
                <b>{t.servicios?.nombre ?? "Turno"}</b> · {t.contactos?.nombre ?? t.contactos?.telefono ?? "Cliente"}
                <br />
                <small>{t.profesionales?.nombre ?? ""}{t.notas ? ` · ${t.notas}` : ""}</small>
              </div>
              {t.estado === "pendiente_pago" ? <Chip tipo="aviso">esperando seña</Chip> : t.estado === "completado" ? <Chip tipo="ok">completado</Chip> : t.estado === "ausente" ? <Chip tipo="error">ausente</Chip> : <Chip tipo="info">confirmado</Chip>}
              {puede && (
                <Formulario accion={estadoTurno.bind(null, eid, t.id)} silencioso>
                  <SelectAuto name="estado" opciones={[["", "Cambiar…"], ["confirmado", "Confirmado"], ["completado", "Completado"], ["ausente", "Ausente"], ["cancelado", "Cancelar"]]} />
                </Formulario>
              )}
            </div>
          ))}
        </div>
      ))}
      {puede && servicios.length > 0 && (
        <details className="bloque" style={{ marginTop: 20 }}>
          <summary><CalendarPlus size={18} /> Cargar un turno a mano</summary>
          <Formulario accion={crearTurno.bind(null, eid)} className="cuerpo" limpiar>
            <div className="columnas">
              <label>Servicio<select name="servicio_id" required>{servicios.map((sv) => <option key={sv.id} value={sv.id}>{sv.nombre} ({sv.duracion_min} min)</option>)}</select></label>
              <label>Profesional<select name="profesional_id" required>{profesionales.map((p) => <option key={p.id} value={p.id}>{p.nombre}</option>)}</select></label>
              <label>Fecha y hora<input type="datetime-local" name="inicio" required /></label>
              <label>Nombre del cliente<input name="nombre" required /></label>
              <label>Teléfono (WhatsApp, con código de país)<input name="telefono" placeholder="5491155556666" /></label>
              <label>Notas<input name="notas" /></label>
            </div>
            <div><button className="btn primario">Reservar</button></div>
          </Formulario>
        </details>
      )}
    </>
  );
}
