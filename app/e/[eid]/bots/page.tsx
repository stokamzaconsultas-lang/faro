import { Bot as IconoBot, Plus } from "lucide-react";
import Link from "next/link";
import { Formulario } from "@/components/Formulario";
import { Cabecera, Chip } from "@/components/ui";
import { exigir } from "@/lib/auth";
import { db, q } from "@/lib/db";
import { PLANTILLAS } from "@/lib/plantillas";
import { avatarBot, portadaPlantilla } from "@/lib/imagenes";
import type { Bot } from "@/lib/tipos";
import { crear, duplicar } from "./acciones";

export const metadata = { title: "Bots" };

export default async function Bots({ params }: { params: Promise<{ eid: string }> }) {
  const { eid } = await params;
  await exigir(eid, "admin");
  const [bots, canales] = await Promise.all([
    q<Bot[]>(db().from("bots").select("*").eq("empresa_id", eid).order("creado")),
    q<any[]>(db().from("canales").select("bot_id,tipo,nombre").eq("empresa_id", eid)),
  ]);
  return (
    <>
      <Cabecera icono={IconoBot} titulo="Bots" sub="Cada bot tiene su tono, su información y sus herramientas. Asignalos a los canales que quieras." tono="#8b5cf6" />
      <div className="grilla">
        {bots.map((b) => {
          const cs = canales.filter((c) => c.bot_id === b.id).map((c) => `${c.nombre} (${c.tipo})`);
          return (
            <div key={b.id} className="tarjeta interactiva" style={{ margin: 0, overflow: "hidden" }}>
              {/* eslint-disable-next-line @next/next/no-img-element */}
              <img className="portada" src={portadaPlantilla(b.plantilla)} alt="" loading="lazy" />
              <div className="fila entre">
                <div className="fila" style={{ flexWrap: "nowrap" }}>
                  {/* eslint-disable-next-line @next/next/no-img-element */}
                  <img className="avatar-bot" src={avatarBot(b.id)} alt="" />
                  <h2 style={{ margin: 0 }}>{b.nombre}</h2>
                </div>
                {b.activo ? <Chip tipo="ok">activo</Chip> : <Chip tipo="error">pausado</Chip>}
              </div>
              <p className="suave" style={{ margin: "6px 0" }}>
                {b.nombre_asistente} · {PLANTILLAS.find((p) => p[0] === b.plantilla)?.[1] ?? "General"} · v{b.version}
              </p>
              <p>
                <small>Canales: {cs.length ? cs.join(", ") : "ninguno todavía"}</small>
              </p>
              <div className="fila">
                <Link className="btn primario chico" href={`/e/${eid}/bots/${b.id}`}>
                  Configurar y probar
                </Link>
                <Formulario accion={duplicar.bind(null, eid, b.id)} silencioso>
                  <button className="btn chico">Duplicar</button>
                </Formulario>
              </div>
            </div>
          );
        })}
        <div className="tarjeta" style={{ margin: 0, gridColumn: "1 / -1" }}>
          <h2>
            <Plus size={18} style={{ verticalAlign: -3 }} /> Nuevo bot
          </h2>
          <Formulario accion={crear.bind(null, eid)} className="pila">
            <label>
              Nombre interno
              <input name="nombre" required placeholder="Ej: Ventas Instagram" />
            </label>
            <div className="pila" style={{ gap: 8 }}>
              <span style={{ fontWeight: 500, fontSize: 13.5 }}>Plantilla</span>
              <div className="plantillas-grid">
                {PLANTILLAS.map(([v, txt], i) => (
                  <label key={v} className="plantilla-op">
                    <input type="radio" name="plantilla" value={v} defaultChecked={i === 0} />
                    {/* eslint-disable-next-line @next/next/no-img-element */}
                    <img src={portadaPlantilla(v)} alt="" loading="lazy" />
                    <span>{txt}</span>
                  </label>
                ))}
              </div>
            </div>
            <button className="btn">Crear</button>
          </Formulario>
        </div>
      </div>
    </>
  );
}
