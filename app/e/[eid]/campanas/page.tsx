import { Megaphone } from "lucide-react";
import { Formulario } from "@/components/Formulario";
import { Cabecera, Chip, Vacio } from "@/components/ui";
import { VACIO } from "@/lib/imagenes";
import { exigir } from "@/lib/auth";
import { db, q } from "@/lib/db";
import * as motor from "@/lib/motor";
import { formato } from "@/lib/tiempo";
import { cancelar, crear } from "./acciones";

export const metadata = { title: "Campañas" };

export default async function Campanas({ params }: { params: Promise<{ eid: string }> }) {
  const { eid } = await params;
  await exigir(eid, "admin");
  const [emp, campanas, plantillas, conEtiquetas] = await Promise.all([
    motor.empresa(eid),
    q<any[]>(db().from("campanas").select("*").eq("empresa_id", eid).order("creada", { ascending: false }).limit(50)),
    q<any[]>(db().from("plantillas_meta").select("canal_id,nombre,idioma,canales(nombre)").eq("empresa_id", eid).eq("estado", "APPROVED")),
    q<any[]>(db().from("contactos").select("etiquetas").eq("empresa_id", eid).neq("etiquetas", "{}").limit(2000)),
  ]);
  const etiquetas = [...new Set(conEtiquetas.flatMap((c) => c.etiquetas as string[]))].sort();
  return (
    <>
      <Cabecera icono={Megaphone} titulo="Campañas" sub="Mensajes masivos por WhatsApp con plantillas aprobadas por Meta." tono="#e11d48" />
      <div className="alerta aviso">Meta cobra cada mensaje de plantilla de marketing. Solo se envía a quienes no pidieron la baja: si alguien responde BAJA, deja de recibirlas.</div>
      {plantillas.length === 0 ? (
        <Vacio icono={Megaphone} titulo="No hay plantillas aprobadas" imagen={VACIO.campanas}>Creálas en el Administrador de WhatsApp de Meta y traelas desde Canales.</Vacio>
      ) : (
        <details className="bloque" open>
          <summary>Nueva campaña</summary>
          <Formulario accion={crear.bind(null, eid)} className="cuerpo" confirmar="¿Confirmás el envío de la campaña?" limpiar>
            <div className="columnas">
              <label>Nombre<input name="nombre" required placeholder="Promo invierno" /></label>
              <label>Plantilla<select name="plantilla" required>{plantillas.map((p) => <option key={`${p.canal_id}|${p.nombre}|${p.idioma}`} value={`${p.canal_id}|${p.nombre}|${p.idioma}`}>{p.nombre} ({p.idioma}) — {p.canales?.nombre}</option>)}</select></label>
            </div>
            <label>Variables de la plantilla <span className="ayuda">Una por línea, en orden ({"{{1}}, {{2}}"}…). Podés usar {"{nombre}"}.</span><textarea name="variables" /></label>
            <label>Enviar a contactos con estas etiquetas (vacío = todos) <span className="ayuda">Separadas por coma. Existentes: {etiquetas.join(", ") || "ninguna"}</span><input name="etiquetas" /></label>
            <label>Programar para (vacío = ahora)<input type="datetime-local" name="programada" /></label>
            <div><button className="btn primario">Crear campaña</button></div>
          </Formulario>
        </details>
      )}
      {campanas.length > 0 && (
        <div className="tabla">
          <table>
            <thead><tr><th>Campaña</th><th>Estado</th><th>Progreso</th><th>Programada</th><th /></tr></thead>
            <tbody>
              {campanas.map((c) => (
                <tr key={c.id}>
                  <td><b>{c.nombre}</b><br /><small>{c.plantilla}</small></td>
                  <td><Chip tipo={c.estado === "terminada" ? "ok" : c.estado === "enviando" ? "info" : c.estado === "cancelada" ? "error" : "aviso"}>{c.estado}</Chip></td>
                  <td>{c.enviados} / {c.total}{c.fallidos > 0 && <span style={{ color: "var(--peligro)" }}> · {c.fallidos} fallidos</span>}</td>
                  <td><small>{c.programada_para ? formato(new Date(c.programada_para), emp.zona_horaria, "completo") : ""}</small></td>
                  <td>{["programada", "enviando"].includes(c.estado) && <Formulario accion={cancelar.bind(null, eid, c.id)} silencioso><button className="btn chico peligro">Cancelar</button></Formulario>}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}
