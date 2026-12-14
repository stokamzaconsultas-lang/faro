import { CalendarDays } from "lucide-react";
import { Formulario } from "@/components/Formulario";
import { Horario } from "@/components/Horario";
import { Cabecera } from "@/components/ui";
import { exigir } from "@/lib/auth";
import { db, q, urlPublica } from "@/lib/db";
import * as motor from "@/lib/motor";
import { formato } from "@/lib/tiempo";
import { PestanasAgenda } from "@/components/PestanasAgenda";
import * as acc from "../acciones";

export const metadata = { title: "Configurar agenda" };

function FormServicio({ eid, sv }: { eid: string; sv?: any }) {
  return (
    <Formulario accion={acc.guardarServicio.bind(null, eid)} className="tarjeta compacta pila" limpiar={!sv}>
      {sv && <input type="hidden" name="id" value={sv.id} />}
      <div className="columnas tres">
        <label>Nombre<input name="nombre" defaultValue={sv?.nombre} required /></label>
        <label>Duración (min)<input type="number" name="duracion_min" min={5} step={5} defaultValue={sv?.duracion_min ?? 30} required /></label>
        <label>Precio<input type="number" step="0.01" name="precio" defaultValue={sv?.precio ?? ""} /></label>
        <label>Seña<select name="sena_modo" defaultValue={sv?.sena_modo ?? "no"}><option value="no">No requiere</option><option value="opcional">Opcional</option><option value="obligatoria">Obligatoria (link de pago)</option></select></label>
        <label>Monto de seña<input type="number" step="0.01" name="sena_monto" defaultValue={sv?.sena_monto ?? ""} /></label>
        <label>o % del precio<input type="number" step="1" name="sena_porcentaje" defaultValue={sv?.sena_porcentaje ?? ""} /></label>
      </div>
      <label>Descripción<input name="descripcion" defaultValue={sv?.descripcion ?? ""} /></label>
      <div className="fila">
        <label className="check"><input type="checkbox" name="activo" defaultChecked={sv ? sv.activo : true} /> Activo</label>
        <button className="btn chico primario">{sv ? "Guardar" : "Agregar servicio"}</button>
      </div>
    </Formulario>
  );
}

export default async function ConfigAgenda({ params }: { params: Promise<{ eid: string }> }) {
  const { eid } = await params;
  await exigir(eid, "admin");
  const [servicios, profesionales, sucursales, bloqueos, emp, url] = await Promise.all([
    q<any[]>(db().from("servicios").select("*").eq("empresa_id", eid).order("nombre")),
    q<any[]>(db().from("profesionales").select("*,profesional_servicios(servicio_id)").eq("empresa_id", eid).order("nombre")),
    q<any[]>(db().from("sucursales").select("*").eq("empresa_id", eid).order("nombre")),
    q<any[]>(db().from("bloqueos").select("*,profesionales(nombre)").eq("empresa_id", eid).gte("fin", new Date().toISOString()).order("inicio")),
    motor.empresa(eid),
    urlPublica(),
  ]);
  const tz = emp.zona_horaria;
  return (
    <>
      <Cabecera icono={CalendarDays} titulo="Agenda" sub="Servicios, profesionales y horarios que usa el bot para dar turnos." tono="#10b981" />
      <PestanasAgenda eid={eid} activa="config" />
      <details className="bloque" open>
        <summary>Servicios</summary>
        <div className="cuerpo">
          {servicios.map((sv) => (
            <div key={sv.id} className="pila" style={{ gap: 6 }}>
              <FormServicio eid={eid} sv={sv} />
              <Formulario accion={acc.borrar.bind(null, eid, "servicios", sv.id)} confirmar="¿Borrar servicio?" silencioso>
                <button className="btn chico fantasma">Borrar “{sv.nombre}”</button>
              </Formulario>
            </div>
          ))}
          <h3 style={{ margin: "8px 0 0" }}>Nuevo servicio</h3>
          <FormServicio eid={eid} />
        </div>
      </details>
      <details className="bloque" open>
        <summary>Profesionales</summary>
        <div className="cuerpo">
          <p className="ayuda" style={{ margin: 0 }}>Cada profesional usa el horario de la empresa salvo que le cargues uno propio. Si no marcás servicios, hace todos.</p>
          {profesionales.map((p) => {
            const hace: string[] = (p.profesional_servicios ?? []).map((x: any) => x.servicio_id);
            return (
              <Formulario key={p.id} accion={acc.guardarProfesional.bind(null, eid)} className="tarjeta compacta pila">
                <input type="hidden" name="id" value={p.id} />
                <div className="columnas">
                  <label>Nombre<input name="nombre" defaultValue={p.nombre} required /></label>
                  <label>Sucursal<select name="sucursal_id" defaultValue={p.sucursal_id ?? ""}><option value="">—</option>{sucursales.map((su) => <option key={su.id} value={su.id}>{su.nombre}</option>)}</select></label>
                </div>
                <div className="fila">{servicios.map((sv) => <label key={sv.id} className="check"><input type="checkbox" name={`sv_${sv.id}`} defaultChecked={hace.includes(sv.id)} /> {sv.nombre}</label>)}</div>
                <label className="check"><input type="checkbox" name="activo" defaultChecked={p.activo} /> Activo</label>
                <details><summary style={{ cursor: "pointer", fontWeight: 500 }}>Horario propio (opcional)</summary><div style={{ marginTop: 10 }}><Horario horario={p.horario} prefijo="h_" /></div></details>
                <small>Para verlo en Google Calendar (Otros calendarios → Desde URL): <code>{url}/ical/{p.id}.ics</code></small>
                <div><button className="btn chico primario">Guardar</button></div>
              </Formulario>
            );
          })}
          <Formulario accion={acc.guardarProfesional.bind(null, eid)} className="fila" limpiar>
            <input name="nombre" placeholder="Nombre del profesional" required style={{ flex: 1 }} />
            <input type="hidden" name="activo" value="on" />
            <button className="btn">Agregar profesional</button>
          </Formulario>
        </div>
      </details>
      <details className="bloque">
        <summary>Sucursales</summary>
        <div className="cuerpo">
          {sucursales.map((su) => (
            <Formulario key={su.id} accion={acc.guardarSucursal.bind(null, eid)} className="columnas tres">
              <input type="hidden" name="id" value={su.id} />
              <label>Nombre<input name="nombre" defaultValue={su.nombre} required /></label>
              <label>Dirección<input name="direccion" defaultValue={su.direccion ?? ""} /></label>
              <label>Coordenadas (lat, lng)<input name="coords" defaultValue={su.lat != null ? `${su.lat}, ${su.lng}` : ""} /></label>
              <div><button className="btn chico">Guardar</button></div>
            </Formulario>
          ))}
          <Formulario accion={acc.guardarSucursal.bind(null, eid)} className="columnas tres" limpiar>
            <label>Nombre<input name="nombre" required /></label>
            <label>Dirección<input name="direccion" /></label>
            <label>Coordenadas (lat, lng) <span className="ayuda">En Google Maps: clic derecho sobre el lugar</span><input name="coords" placeholder="-34.6037, -58.3816" /></label>
            <div><button className="btn">Agregar sucursal</button></div>
          </Formulario>
        </div>
      </details>
      <details className="bloque">
        <summary>Bloqueos (vacaciones, días sin atención)</summary>
        <div className="cuerpo">
          {bloqueos.map((b) => (
            <div key={b.id} className="fila entre">
              <span>{formato(new Date(b.inicio), tz, "completo")} → {formato(new Date(b.fin), tz, "completo")} · {b.profesionales?.nombre ?? "Todos"} · {b.motivo ?? ""}</span>
              <Formulario accion={acc.borrar.bind(null, eid, "bloqueos", b.id)} silencioso><button className="btn chico fantasma">Quitar</button></Formulario>
            </div>
          ))}
          <Formulario accion={acc.crearBloqueo.bind(null, eid)} className="columnas" limpiar>
            <label>Desde<input type="datetime-local" name="inicio" required /></label>
            <label>Hasta<input type="datetime-local" name="fin" required /></label>
            <label>Profesional<select name="profesional_id"><option value="">Todos</option>{profesionales.map((p) => <option key={p.id} value={p.id}>{p.nombre}</option>)}</select></label>
            <label>Motivo<input name="motivo" placeholder="Vacaciones" /></label>
            <div><button className="btn">Bloquear</button></div>
          </Formulario>
        </div>
      </details>
    </>
  );
}
