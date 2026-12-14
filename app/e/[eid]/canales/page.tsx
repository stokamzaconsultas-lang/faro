import { RadioTower } from "lucide-react";
import { Formulario } from "@/components/Formulario";
import { SelectAuto } from "@/components/SelectAuto";
import { Cabecera, Chip, Vacio } from "@/components/ui";
import { VACIO } from "@/lib/imagenes";
import { exigir } from "@/lib/auth";
import { config } from "@/lib/config";
import { USOS_PLANTILLA } from "@/lib/constantes";
import { db, q, urlPublica } from "@/lib/db";
import type { Bot, Canal } from "@/lib/tipos";
import * as acc from "./acciones";

export const metadata = { title: "Canales" };

const NOMBRE: Record<string, string> = { whatsapp: "🟢 WhatsApp", instagram: "🟣 Instagram", messenger: "🔵 Messenger" };
const cuerpo = (c: any): string => (c ?? []).find((x: any) => String(x.type).toLowerCase() === "body")?.text ?? "";

export default async function Canales({ params }: { params: Promise<{ eid: string }> }) {
  const { eid } = await params;
  await exigir(eid, "admin");
  const [canales, bots, plantillas, url] = await Promise.all([
    q<Canal[]>(db().from("canales").select("*").eq("empresa_id", eid).order("creado")),
    q<Pick<Bot, "id" | "nombre">[]>(db().from("bots").select("id,nombre").eq("empresa_id", eid)),
    q<any[]>(db().from("plantillas_meta").select("*").eq("empresa_id", eid).order("nombre")),
    urlPublica(),
  ]);
  const SelectorBot = ({ actual }: { actual?: string | null }) => (
    <select name="bot_id" defaultValue={actual ?? ""}>
      <option value="">Sin bot (lo atiende el equipo)</option>
      {bots.map((b) => <option key={b.id} value={b.id}>{b.nombre}</option>)}
    </select>
  );
  return (
    <>
      <Cabecera icono={RadioTower} titulo="Canales" sub="Conectá WhatsApp, Instagram y Messenger, y elegí qué bot responde en cada uno." tono="#22c55e" />
      <div className="alerta info">
        <b>Datos para Meta (Webhooks):</b> URL <code>{url ?? "https://TU-DOMINIO.vercel.app"}/api/webhook/meta</code> · token de verificación <code>{config.metaVerifyToken ?? "(configurá META_VERIFY_TOKEN)"}</code> · suscribí <code>messages</code> (y en Instagram también <code>comments</code>).
      </div>
      {canales.length === 0 && <Vacio icono={RadioTower} titulo="Todavía no conectaste canales" imagen={VACIO.canales}>Seguí la guía de Meta y cargá el ID y el token acá abajo.</Vacio>}
      {canales.map((c) => (
        <div key={c.id} className="tarjeta">
          <Formulario accion={acc.actualizar.bind(null, eid, c.id)} className="pila">
            <div className="fila entre">
              <h2 style={{ margin: 0 }}>{NOMBRE[c.tipo] ?? c.tipo} · {c.nombre}</h2>
              {c.activo ? <Chip tipo="ok">activo</Chip> : <Chip tipo="error">pausado</Chip>}
            </div>
            <small>ID <code>{c.id_externo}</code>{c.datos?.waba_id && <> · WABA <code>{c.datos.waba_id}</code></>}{c.token_id && " · token guardado ✓"}</small>
            <div className="columnas">
              <label>Nombre<input name="nombre" defaultValue={c.nombre} /></label>
              <label>Bot que responde<SelectorBot actual={c.bot_id} /></label>
              <label>Reemplazar token (opcional)<input type="password" name="token" autoComplete="off" placeholder="Vacío para mantener el actual" /></label>
              {c.tipo === "whatsapp" && <label>WABA ID<input name="waba_id" defaultValue={c.datos?.waba_id ?? ""} /></label>}
            </div>
            <label className="check"><input type="checkbox" name="activo" defaultChecked={c.activo} /> Canal activo</label>
            <div><button className="btn primario chico">Guardar</button></div>
          </Formulario>
          <div className="fila" style={{ marginTop: 12 }}>
            {c.tipo === "whatsapp" && (
              <>
                <Formulario accion={acc.sincronizar.bind(null, eid, c.id)}><button className="btn chico">Traer plantillas de Meta</button></Formulario>
                <Formulario accion={acc.probar.bind(null, eid, c.id)} className="fila">
                  <input name="numero" placeholder="Tu número (ej. 5491155556666)" style={{ width: 240 }} />
                  <button className="btn chico">Enviar hello_world</button>
                </Formulario>
              </>
            )}
            <Formulario accion={acc.borrar.bind(null, eid, c.id)} confirmar="¿Borrar este canal? Los chats quedan guardados." silencioso>
              <button className="btn chico peligro">Borrar</button>
            </Formulario>
          </div>
        </div>
      ))}
      <div className="tarjeta">
        <h2>Conectar un canal</h2>
        <Formulario accion={acc.crear.bind(null, eid)} className="pila" limpiar>
          <div className="columnas">
            <label>Tipo<select name="tipo"><option value="whatsapp">WhatsApp</option><option value="instagram">Instagram</option><option value="messenger">Messenger (Facebook)</option></select></label>
            <label>Nombre<input name="nombre" required placeholder="Ej: WhatsApp ventas" /></label>
            <label>ID del canal <span className="ayuda">WhatsApp: Phone number ID · Instagram: ID de la cuenta · Messenger: ID de la página</span><input name="id_externo" required /></label>
            <label>WABA ID (solo WhatsApp)<input name="waba_id" /></label>
            <label>Token de acceso <span className="ayuda">Se guarda cifrado</span><input type="password" name="token" autoComplete="off" /></label>
            <label>Bot que responde<SelectorBot /></label>
          </div>
          <div><button className="btn primario">Conectar</button></div>
        </Formulario>
      </div>
      {plantillas.length > 0 && (
        <>
          <h2>Plantillas de WhatsApp</h2>
          <p className="suave">Se usan para escribir fuera de la ventana de 24 h. Asigná para qué se usa cada una; las variables {"{{1}}, {{2}}"}… se completan en el orden indicado.</p>
          <div className="tabla">
            <table>
              <thead><tr><th>Plantilla</th><th>Estado</th><th>Texto</th><th>Uso</th></tr></thead>
              <tbody>
                {plantillas.map((p) => (
                  <tr key={p.id}>
                    <td><b>{p.nombre}</b><br /><small>{p.idioma} · {p.categoria}</small></td>
                    <td><Chip tipo={p.estado === "APPROVED" ? "ok" : "aviso"}>{p.estado}</Chip></td>
                    <td><small>{cuerpo(p.componentes)}</small></td>
                    <td>
                      <Formulario accion={acc.usoPlantilla.bind(null, eid, p.id)} silencioso>
                        <SelectAuto name="uso" defaultValue={p.uso ?? ""} opciones={USOS_PLANTILLA} />
                      </Formulario>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
    </>
  );
}
