import { Bot as IconoBot, FlaskConical, RotateCcw } from "lucide-react";
import { notFound } from "next/navigation";
import { Burbuja } from "@/components/Burbuja";
import { Compositor, ScrollAlFinal } from "@/components/Chat";
import { Formulario } from "@/components/Formulario";
import { Cabecera, Vacio } from "@/components/ui";
import { VACIO, avatarBot } from "@/lib/imagenes";
import { exigir } from "@/lib/auth";
import { db, q, rpc } from "@/lib/db";
import { MODELOS } from "@/lib/ia/claude";
import { voces } from "@/lib/ia/voz";
import * as motor from "@/lib/motor";
import type { Bot, Mensaje } from "@/lib/tipos";
import { herramientaActiva, derivaPor } from "@/lib/tipos";
import { formato } from "@/lib/tiempo";
import * as acc from "../acciones";

export const metadata = { title: "Editor de bot" };

function Check({ nombre, texto, valor }: { nombre: string; texto: string; valor: boolean }) {
  return (
    <label className="check">
      <input type="checkbox" name={nombre} defaultChecked={valor} /> {texto}
    </label>
  );
}

function Seccion({ titulo, abierta = false, children }: { titulo: string; abierta?: boolean; children: React.ReactNode }) {
  return (
    <details className="bloque" open={abierta}>
      <summary>{titulo}</summary>
      <div className="cuerpo">{children}</div>
    </details>
  );
}

export default async function EditorBot({ params }: { params: Promise<{ eid: string; bid: string }> }) {
  const { eid, bid } = await params;
  const s = await exigir(eid, "admin");
  const b = await q<Bot | null>(db().from("bots").select("*").eq("id", bid).eq("empresa_id", eid).maybeSingle());
  if (!b) notFound();
  const emp = await motor.empresa(eid);
  const [versiones, listaVoces, gasto, conv] = await Promise.all([
    q<any[]>(db().from("bot_versiones").select("version,creada,perfiles(nombre)").eq("bot_id", bid).order("version", { ascending: false }).limit(15)),
    voces(),
    rpc<number>("costo_mes", { p_empresa: eid, p_bot: bid }).catch(() => 0),
    motor.conversacionPrueba(b, s.usuarioId, false),
  ]);
  const mensajes = await q<Mensaje[]>(db().from("mensajes").select("*").eq("conversacion_id", conv.id).order("id").limit(200));
  const e = b.estilo ?? {};
  const h = b.herramientas ?? {};
  const com = h.comentarios ?? {};
  const ejemplos = (b.ejemplos ?? []).map((x) => `Cliente: ${x.cliente}\nBot: ${x.bot}`).join("\n\n");

  return (
    <>
      <Cabecera icono={IconoBot} titulo={b.nombre} sub={`${b.nombre_asistente} · versión ${b.version}`} tono="#8b5cf6" imagen={avatarBot(b.id)} />
      <div style={{ display: "grid", gap: 20, gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 440px), 1fr))", alignItems: "start" }}>
        <Formulario accion={acc.guardar.bind(null, eid, bid)}>
          <Seccion titulo="1. Identidad" abierta>
            <div className="columnas">
              <label>Nombre interno<input name="nombre" defaultValue={b.nombre} required /></label>
              <label>
                Nombre del asistente <span className="ayuda">Cómo se llama ante los clientes</span>
                <input name="nombre_asistente" defaultValue={b.nombre_asistente} required />
              </label>
            </div>
            <label>Cómo se presenta (opcional)<input name="presentacion" defaultValue={b.presentacion} placeholder="Ej: Soy Sofi, del equipo de Pizzería Napoli" /></label>
            <label>Mensaje de bienvenida<textarea name="mensaje_bienvenida" defaultValue={b.mensaje_bienvenida} /></label>
            <Check nombre="revela_ia" texto="Se presenta como asistente virtual (recomendado por las políticas de Meta)" valor={b.revela_ia} />
            <Check nombre="activo" texto="Bot activo (si lo pausás, los chats quedan para el equipo)" valor={b.activo} />
          </Seccion>
          <Seccion titulo="2. Estilo">
            <div className="columnas">
              <label>Formalidad: 1 cercano · 5 formal<input type="range" name="formalidad" min={1} max={5} defaultValue={e.formalidad ?? 3} /></label>
              <label>Orientación a venta: 1 informa · 5 vende<input type="range" name="venta" min={1} max={5} defaultValue={e.venta ?? 2} /></label>
              <label>Trato<select name="trato" defaultValue={e.trato ?? "vos"}><option value="vos">Vos</option><option value="tu">Tú</option><option value="usted">Usted</option></select></label>
              <label>Emojis<select name="emojis" defaultValue={e.emojis ?? "pocos"}><option value="nunca">Nunca</option><option value="pocos">Pocos</option><option value="muchos">Muchos</option></select></label>
              <label>Largo de respuestas<select name="largo" defaultValue={e.largo ?? "corto"}><option value="corto">Corto</option><option value="medio">Medio</option><option value="largo">Largo</option></select></label>
              <label>Idioma<select name="idioma" defaultValue={b.idioma}><option value="auto">El del cliente</option><option value="español">Siempre español</option><option value="inglés">Siempre inglés</option><option value="portugués">Siempre portugués</option></select></label>
            </div>
          </Seccion>
          <Seccion titulo="3. Información del negocio" abierta>
            <p className="ayuda" style={{ margin: 0 }}>Todo lo que el bot necesita saber: qué ofrecen, precios, horarios, dirección, medios de pago, políticas, preguntas frecuentes. Lo que no esté acá, el bot no lo inventa.</p>
            <textarea name="info_negocio" className="alto" style={{ minHeight: 320 }} defaultValue={b.info_negocio} />
          </Seccion>
          <Seccion titulo="4. Instrucciones y reglas">
            <label>Instrucciones <span className="ayuda">Qué tiene que lograr el bot y cómo</span><textarea name="instrucciones" className="alto" defaultValue={b.instrucciones} /></label>
            <label>Reglas <span className="ayuda">Una por línea. Ej: “Nunca ofrezcas descuentos”</span><textarea name="reglas" defaultValue={(b.reglas ?? []).join("\n")} /></label>
            <label>Temas sensibles (siempre derivan a una persona) <span className="ayuda">Uno por línea</span><textarea name="temas_sensibles" defaultValue={(b.temas_sensibles ?? []).join("\n")} /></label>
          </Seccion>
          <Seccion titulo="5. Ejemplos de conversación">
            <p className="ayuda" style={{ margin: 0 }}>Diálogos modelo con este formato, separados por una línea en blanco. Es lo que mejor define el tono.</p>
            <textarea name="ejemplos" className="alto" defaultValue={ejemplos} placeholder={"Cliente: ¿Hacen envíos?\nBot: ¡Sí! Enviamos a todo el país 🚚 ¿A qué zona sería?"} />
          </Seccion>
          <Seccion titulo="6. Herramientas">
            <Check nombre="h_derivar" texto="Derivar a una persona del equipo" valor={h.derivar ?? true} />
            <Check nombre="h_leads" texto="Capturar leads" valor={herramientaActiva(b, "leads")} />
            <label>Datos a pedirle a los leads <span className="ayuda">Uno por línea</span><textarea name="h_leads_campos" defaultValue={(h.leads?.campos ?? []).join("\n")} /></label>
            <Check nombre="h_agenda" texto="Agendar turnos (usa la Agenda)" valor={herramientaActiva(b, "agenda")} />
            <Check nombre="h_catalogo" texto="Consultar el catálogo y enviar fotos" valor={herramientaActiva(b, "catalogo")} />
            <Check nombre="h_pedidos" texto="Tomar pedidos" valor={herramientaActiva(b, "pedidos")} />
            <Check nombre="h_ubicacion" texto="Enviar la ubicación de las sucursales" valor={herramientaActiva(b, "ubicacion")} />
            <p className="ayuda" style={{ margin: 0 }}>Las APIs propias y los conectores MCP se configuran en Integraciones.</p>
            <h3 style={{ margin: "8px 0 0" }}>Comentarios de Instagram</h3>
            <Check nombre="c_activo" texto="Atender comentarios de las publicaciones" valor={Boolean(com.activo)} />
            <Check nombre="c_publico" texto="Responder en público las consultas" valor={Boolean(com.responder_publico)} />
            <label>Palabras clave que disparan un mensaje privado <span className="ayuda">Una por línea. Ej: PRECIO, INFO</span><textarea name="c_palabras" defaultValue={(com.palabras ?? []).join("\n")} /></label>
            <label>Mensaje privado fijo (vacío = lo escribe la IA)<textarea name="c_mensaje" defaultValue={com.mensaje_dm ?? ""} /></label>
          </Seccion>
          <Seccion titulo="7. Paso a humano">
            <Check nombre="d_pedido" texto="Cuando el cliente lo pide" valor={derivaPor(b, "pedido")} />
            <Check nombre="d_no_sabe" texto="Cuando el bot no sabe resolver" valor={derivaPor(b, "no_sabe")} />
            <Check nombre="d_enojo" texto="Cliente enojado o reclamo" valor={derivaPor(b, "enojo")} />
            <Check nombre="d_sensibles" texto="Temas sensibles" valor={derivaPor(b, "sensibles")} />
            <Check nombre="d_lead_caliente" texto="Lead caliente (avisa a un vendedor)" valor={derivaPor(b, "lead_caliente")} />
            <Check nombre="d_copiloto" texto="Copiloto: sugerir respuestas al equipo mientras atiende" valor={b.derivacion?.copiloto ?? true} />
            <label>Volver al bot si el equipo no responde en (horas, 0 = nunca)<input type="number" name="horas_retorno_bot" min={0} max={168} defaultValue={b.derivacion?.horas_retorno_bot ?? 12} /></label>
          </Seccion>
          <Seccion titulo="8. Naturalidad">
            <label>Esperar a que el cliente termine de escribir (segundos)<input type="number" name="agrupar_seg" min={0} max={20} defaultValue={b.naturalidad?.agrupar_seg ?? 6} /></label>
            <Check nombre="leido" texto="Marcar como leído" valor={b.naturalidad?.leido ?? true} />
            <Check nombre="escribiendo" texto="Mostrar “escribiendo…”" valor={b.naturalidad?.escribiendo ?? true} />
            <Check nombre="partir" texto="Partir respuestas largas en varios mensajes" valor={b.naturalidad?.partir ?? true} />
          </Seccion>
          <Seccion titulo="9. Audio">
            <Check nombre="audio" texto="Si el cliente manda un audio, responder con audio" valor={Boolean(b.audio?.responder_con_audio)} />
            {listaVoces.length ? (
              <label>Voz<select name="voz_id" defaultValue={b.audio?.voz_id ?? ""}>{listaVoces.map(([id, n]) => <option key={id} value={id}>{n}</option>)}</select></label>
            ) : (
              <p className="ayuda" style={{ margin: 0 }}>Para responder con voz hay que configurar ELEVENLABS_API_KEY en el servidor.</p>
            )}
            <p className="ayuda" style={{ margin: 0 }}>Los audios que mandan los clientes siempre se transcriben y el bot los entiende.</p>
          </Seccion>
          <Seccion titulo="10. Seguimiento y encuestas">
            <Check nombre="s_activo" texto="Escribirle a los leads que dejaron de responder" valor={Boolean(b.seguimiento?.activo)} />
            <label>Cuándo (horas desde que dejó de responder, separadas por coma)<input name="s_horas" defaultValue={(b.seguimiento?.horas ?? [24, 72]).join(", ")} /></label>
            <label>Mensaje fijo (vacío = lo escribe la IA; {"{nombre}"} se reemplaza)<textarea name="s_mensaje" defaultValue={b.seguimiento?.mensaje ?? ""} /></label>
            <Check nombre="e_activo" texto="Encuesta 1-5 después de un turno o un pedido entregado" valor={Boolean(b.encuesta?.activo)} />
            <label>Link para dejar reseña (Google) <span className="ayuda">Se envía a quienes califican 4 o 5</span><input name="e_link" defaultValue={b.encuesta?.link_resena ?? ""} placeholder="https://g.page/r/..." /></label>
          </Seccion>
          <Seccion titulo="11. Modelo y costos">
            <div className="columnas">
              <label>Modelo de IA<select name="modelo" defaultValue={b.modelo}>{MODELOS.map(([v, t]) => <option key={v} value={v}>{t}</option>)}</select></label>
              <label>Esfuerzo de razonamiento<select name="esfuerzo" defaultValue={b.esfuerzo}><option value="low">Bajo (rápido)</option><option value="medium">Medio</option><option value="high">Alto</option></select></label>
              <label>Tope de gasto mensual (USD, vacío = sin tope)<input type="number" step="0.5" min={0} name="tope" defaultValue={b.tope_mensual_usd ?? ""} /></label>
              <label>Al llegar al tope<select name="accion_tope" defaultValue={b.accion_tope}><option value="modelo_barato">Pasar a Haiku (más barato)</option><option value="derivar">Derivar todo al equipo</option></select></label>
            </div>
            <p className="ayuda" style={{ margin: 0 }}>Gastado este mes: <b>US$ {Number(gasto).toFixed(2)}</b></p>
          </Seccion>
          <div className="fila" style={{ position: "sticky", bottom: 0, padding: "12px 0", background: "linear-gradient(transparent, var(--fondo) 30%)" }}>
            <button className="btn primario">Guardar (versión {b.version + 1})</button>
          </div>
        </Formulario>

        <div style={{ position: "sticky", top: 24 }}>
          <div className="fila entre" style={{ marginBottom: 8 }}>
            <h2 style={{ margin: 0 }}>
              <FlaskConical size={18} style={{ verticalAlign: -3 }} /> Probador
            </h2>
            <Formulario accion={acc.reiniciarPrueba.bind(null, eid, bid)} silencioso>
              <button className="btn chico fantasma"><RotateCcw /> Reiniciar</button>
            </Formulario>
          </div>
          <p className="ayuda">Chateá con el bot como si fueras un cliente. Usa la configuración guardada.</p>
          <div className="probador">
            <div className="mensajes" id="probador">
              {mensajes.length === 0 && <Vacio icono={FlaskConical} titulo="Escribí algo para empezar" imagen={VACIO.bots}>Probá preguntas reales de tus clientes.</Vacio>}
              {mensajes.map((m) => <Burbuja key={m.id} m={m} tz={emp.zona_horaria} />)}
            </div>
            <ScrollAlFinal id="probador" dependencia={mensajes.length} />
            <Compositor accion={acc.probar.bind(null, eid, bid)} placeholder="Escribí como si fueras un cliente…" />
          </div>
          {versiones.length > 0 && (
            <details className="bloque" style={{ marginTop: 16 }}>
              <summary>Versiones anteriores</summary>
              <div className="cuerpo">
                {versiones.map((v) => (
                  <div key={v.version} className="fila entre">
                    <span>v{v.version} · {formato(new Date(v.creada), emp.zona_horaria, "completo")} · {v.perfiles?.nombre ?? ""}</span>
                    <Formulario accion={acc.restaurar.bind(null, eid, bid, v.version)} confirmar="¿Volver a esta versión? La actual queda guardada.">
                      <button className="btn chico">Restaurar</button>
                    </Formulario>
                  </div>
                ))}
              </div>
            </details>
          )}
          <Formulario accion={acc.borrar.bind(null, eid, bid)} confirmar="¿Borrar este bot? Los canales quedan sin bot." style={{ marginTop: 16 }}>
            <button className="btn peligro chico">Borrar bot</button>
          </Formulario>
        </div>
      </div>
    </>
  );
}
