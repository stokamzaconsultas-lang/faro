import { Settings } from "lucide-react";
import { Formulario } from "@/components/Formulario";
import { Horario } from "@/components/Horario";
import { SelectAuto } from "@/components/SelectAuto";
import { Cabecera } from "@/components/ui";
import { exigir } from "@/lib/auth";
import { db, q } from "@/lib/db";
import * as motor from "@/lib/motor";
import { PLANTILLAS } from "@/lib/plantillas";
import * as acc from "./acciones";

export const metadata = { title: "Empresa y equipo" };
const ZONAS = ["America/Argentina/Buenos_Aires", "America/Santiago", "America/Montevideo", "America/Bogota", "America/Mexico_City", "America/New_York", "Europe/Madrid"];

export default async function Ajustes({ params }: { params: Promise<{ eid: string }> }) {
  const { eid } = await params;
  await exigir(eid, "admin");
  const [e, miembros, rapidas] = await Promise.all([
    motor.empresa(eid),
    q<any[]>(db().from("membresias").select("rol,usuario_id,perfiles(nombre,email)").eq("empresa_id", eid)),
    q<any[]>(db().from("respuestas_rapidas").select("*").eq("empresa_id", eid).order("atajo")),
  ]);
  return (
    <>
      <Cabecera icono={Settings} titulo="Empresa y equipo" sub="Datos, horarios de atención humana, avisos, privacidad y personas del equipo." tono="#64748b" />
      <details className="bloque" open>
        <summary>Datos y avisos</summary>
        <Formulario accion={acc.guardarDatos.bind(null, eid)} className="cuerpo">
          <div className="columnas">
            <label>Nombre<input name="nombre" defaultValue={e.nombre} required /></label>
            <label>Rubro<select name="rubro" defaultValue={e.rubro}>{PLANTILLAS.map(([v, t]) => <option key={v} value={v}>{t}</option>)}</select></label>
            <label>País<select name="pais" defaultValue={e.pais}><option value="AR">Argentina</option><option value="CL">Chile</option></select></label>
            <label>Moneda<select name="moneda" defaultValue={e.moneda}>{["ARS", "CLP", "USD"].map((m) => <option key={m}>{m}</option>)}</select></label>
            <label>Zona horaria<select name="zona_horaria" defaultValue={e.zona_horaria}>{ZONAS.map((z) => <option key={z}>{z}</option>)}</select></label>
            <label>Límite de mensajes por minuto (anti-abuso)<input type="number" name="limite_mensajes_min" min={3} max={200} defaultValue={e.limite_mensajes_min} /></label>
          </div>
          <h3 style={{ margin: "6px 0 0" }}>Avisos al equipo</h3>
          <p className="ayuda" style={{ margin: 0 }}>Cuando un chat se deriva, entra un lead caliente o un pedido nuevo, avisamos por acá además del panel.</p>
          <div className="columnas">
            <label>Email del encargado<input type="email" name="notificar_email" defaultValue={e.notificar_email ?? ""} /></label>
            <label>WhatsApp del encargado <span className="ayuda">Con código de país. Requiere asignar la plantilla “aviso_encargado” en Canales.</span><input name="notificar_whatsapp" defaultValue={e.notificar_whatsapp ?? ""} placeholder="5491155556666" /></label>
          </div>
          <h3 style={{ margin: "6px 0 0" }}>Privacidad</h3>
          <label>Borrar conversaciones después de (meses) <span className="ayuda">Vacío = no se borran. Recomendado para salud: 6 a 12.</span><input type="number" name="retencion_meses" min={1} max={120} defaultValue={e.retencion_meses ?? ""} /></label>
          <div><button className="btn primario">Guardar</button></div>
        </Formulario>
      </details>
      <details className="bloque">
        <summary>Horario de atención humana y feriados</summary>
        <Formulario accion={acc.guardarHorario.bind(null, eid)} className="cuerpo">
          <p className="ayuda" style={{ margin: 0 }}>El bot atiende 24/7. Este horario define cuándo hay personas para los chats derivados y los turnos de la agenda (salvo que un profesional tenga horario propio).</p>
          <Horario horario={e.horario} />
          <label>Feriados y días cerrados <span className="ayuda">Una fecha por línea, formato AAAA-MM-DD</span><textarea name="feriados" defaultValue={(e.feriados ?? []).join("\n")} placeholder="2026-12-25" /></label>
          <div><button className="btn primario">Guardar horario</button></div>
        </Formulario>
      </details>
      <details className="bloque" open>
        <summary>Equipo</summary>
        <div className="cuerpo">
          <div className="tabla" style={{ boxShadow: "none" }}>
            <table>
              <thead><tr><th>Persona</th><th>Rol</th><th /></tr></thead>
              <tbody>
                {miembros.map((m) => (
                  <tr key={m.usuario_id}>
                    <td><b>{m.perfiles?.nombre}</b><br /><small>{m.perfiles?.email}</small></td>
                    <td>
                      <Formulario accion={acc.cambiarRol.bind(null, eid, m.usuario_id)}>
                        <SelectAuto name="rol" defaultValue={m.rol} opciones={[["admin", "Administrador"], ["agente", "Agente"], ["lectura", "Solo lectura"]]} />
                      </Formulario>
                    </td>
                    <td>
                      <div className="fila">
                        <Formulario accion={acc.nuevaClave.bind(null, eid, m.usuario_id)} confirmar="¿Generar una contraseña nueva para esta persona?"><button className="btn chico">Nueva clave</button></Formulario>
                        <Formulario accion={acc.quitarMiembro.bind(null, eid, m.usuario_id)} confirmar="¿Quitar a esta persona del equipo?"><button className="btn chico peligro">Quitar</button></Formulario>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <h3 style={{ margin: "6px 0 0" }}>Sumar a alguien</h3>
          <Formulario accion={acc.sumarMiembro.bind(null, eid)} className="columnas tres" limpiar>
            <label>Nombre<input name="nombre" required /></label>
            <label>Email<input type="email" name="email" required /></label>
            <label>Rol<select name="rol"><option value="agente">Agente (atiende chats)</option><option value="admin">Administrador</option><option value="lectura">Solo lectura</option></select></label>
            <div><button className="btn primario">Sumar</button></div>
          </Formulario>
          <p className="ayuda" style={{ margin: 0 }}>Administrador: configura bots, canales e integraciones. Agente: atiende chats, leads, turnos y pedidos. Solo lectura: ve sin modificar.</p>
        </div>
      </details>
      <details className="bloque">
        <summary>Respuestas rápidas</summary>
        <div className="cuerpo">
          <p className="ayuda" style={{ margin: 0 }}>En la bandeja, escribí /atajo y un espacio para insertar el texto.</p>
          {rapidas.map((r) => (
            <div key={r.id} className="fila entre tarjeta compacta">
              <div><code>/{r.atajo}</code> {r.texto}</div>
              <Formulario accion={acc.borrarRapida.bind(null, eid, r.id)} silencioso><button className="btn chico fantasma">Borrar</button></Formulario>
            </div>
          ))}
          <Formulario accion={acc.crearRapida.bind(null, eid)} className="columnas" limpiar>
            <label>Atajo<input name="atajo" required pattern="[a-z0-9_-]+" placeholder="precios" /></label>
            <label>Texto<textarea name="texto" required /></label>
            <div><button className="btn">Agregar</button></div>
          </Formulario>
        </div>
      </details>
    </>
  );
}
