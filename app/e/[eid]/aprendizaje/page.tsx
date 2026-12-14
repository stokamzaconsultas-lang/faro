import { CheckCircle2, GraduationCap, Play, XCircle } from "lucide-react";
import Link from "next/link";
import { Formulario } from "@/components/Formulario";
import { Cabecera, Vacio } from "@/components/ui";
import { VACIO } from "@/lib/imagenes";
import { exigir } from "@/lib/auth";
import { db, q } from "@/lib/db";
import type { Bot } from "@/lib/tipos";
import * as acc from "./acciones";

export const metadata = { title: "Aprendizaje" };

export default async function Aprendizaje({ params }: { params: Promise<{ eid: string }> }) {
  const { eid } = await params;
  await exigir(eid, "admin");
  const [pendientes, escenarios, bots, malas] = await Promise.all([
    q<any[]>(db().from("aprendizaje").select("*,bots(nombre)").eq("empresa_id", eid).eq("estado", "pendiente").order("creada", { ascending: false }).limit(100)),
    q<any[]>(db().from("escenarios").select("*,bots(nombre)").eq("empresa_id", eid).order("nombre")),
    q<Pick<Bot, "id" | "nombre">[]>(db().from("bots").select("id,nombre").eq("empresa_id", eid)),
    db().from("mensajes").select("id", { count: "exact", head: true }).eq("empresa_id", eid).eq("calificacion", -1),
  ]);
  return (
    <>
      <Cabecera icono={GraduationCap} titulo="Aprendizaje" sub="Lo que el bot no supo responder y las pruebas para que no se rompa nada." tono="#14b8a6" />
      <h2>Preguntas que el bot no supo responder</h2>
      <p className="suave">Escribí la respuesta una vez y se agrega a la información del bot: la próxima vez la sabe.</p>
      {pendientes.length === 0 && <Vacio icono={GraduationCap} titulo="No hay preguntas pendientes 🎉" imagen={VACIO.aprendizaje}>Cuando el bot no sepa algo, la pregunta aparece acá para que se la enseñes.</Vacio>}
      <div className="pila">
        {pendientes.map((p) => (
          <div key={p.id} className="tarjeta compacta pila">
            <div className="fila entre">
              <b>❓ {p.pregunta}</b>
              <small>{p.bots?.nombre}</small>
            </div>
            <Formulario accion={acc.responder.bind(null, eid, p.id)} className="pila">
              <textarea name="respuesta" placeholder="La respuesta correcta…" required />
              <div><button className="btn chico primario">Enseñar al bot</button></div>
            </Formulario>
            <div className="fila">
              <Formulario accion={acc.descartar.bind(null, eid, p.id)} silencioso><button className="btn chico fantasma">Descartar</button></Formulario>
              {p.conversacion_id && <Link className="btn chico fantasma" href={`/e/${eid}/bandeja?c=${p.conversacion_id}`}>Ver chat</Link>}
            </div>
          </div>
        ))}
      </div>
      {(malas.count ?? 0) > 0 && <p className="suave">Hay {malas.count} respuestas marcadas como malas en la bandeja: revisalas para ajustar instrucciones o información.</p>}

      <h2 style={{ marginTop: 32 }}>Escenarios de prueba</h2>
      <p className="suave">Situaciones típicas y qué debería pasar. Después de cada cambio en el bot, corrélos para verificar que nada se rompió (usa IA).</p>
      <div className="pila">
        {escenarios.map((e) => {
          const r = e.ultimo_resultado;
          return (
            <div key={e.id} className="tarjeta compacta">
              <div className="fila entre"><b>{e.nombre}</b><small>{e.bots?.nombre}</small></div>
              <small>Cliente: {(e.mensajes ?? []).join(" → ")}</small><br />
              <small>Esperado: {e.criterio}</small>
              {r && (
                <div className={`alerta ${r.aprobado ? "ok" : "error"}`} style={{ margin: "10px 0 0" }}>
                  {r.aprobado ? <CheckCircle2 size={15} style={{ verticalAlign: -3 }} /> : <XCircle size={15} style={{ verticalAlign: -3 }} />} {r.aprobado ? "Aprobado" : "No cumple"} — {r.explicacion}
                  <details><summary style={{ cursor: "pointer" }}>Ver conversación</summary><pre style={{ whiteSpace: "pre-wrap", fontSize: 13 }}>{r.transcripcion}</pre></details>
                </div>
              )}
              <div className="fila" style={{ marginTop: 10 }}>
                <Formulario accion={acc.correr.bind(null, eid, e.id)}><button className="btn chico primario"><Play /> Correr</button></Formulario>
                <Formulario accion={acc.borrarEscenario.bind(null, eid, e.id)} confirmar="¿Borrar escenario?" silencioso><button className="btn chico fantasma">Borrar</button></Formulario>
              </div>
            </div>
          );
        })}
      </div>
      <details className="bloque" style={{ marginTop: 14 }}>
        <summary>Nuevo escenario</summary>
        <Formulario accion={acc.crearEscenario.bind(null, eid)} className="cuerpo" limpiar>
          <div className="columnas">
            <label>Nombre<input name="nombre" required placeholder="Pide turno un feriado" /></label>
            <label>Bot<select name="bot_id">{bots.map((b) => <option key={b.id} value={b.id}>{b.nombre}</option>)}</select></label>
          </div>
          <label>Mensajes del cliente (uno por línea, en orden)<textarea name="mensajes" required placeholder={"Hola\nQuiero turno para el 25 de diciembre"} /></label>
          <label>¿Qué debería pasar?<textarea name="criterio" required placeholder="Le explica que ese día está cerrado y ofrece otra fecha" /></label>
          <div><button className="btn">Guardar escenario</button></div>
        </Formulario>
      </details>
    </>
  );
}
