import { AlertTriangle, CalendarCheck, Clock, Flame, MessagesSquare, ShoppingBag, Sparkles, Star, Wallet } from "lucide-react";
import Link from "next/link";
import { Kpi, Vacio } from "@/components/ui";
import { VACIO } from "@/lib/imagenes";
import { exigir, puedeAdministrar } from "@/lib/auth";
import { db, q, rpc } from "@/lib/db";
import { dinero } from "@/lib/formato";
import { empresa as cargarEmpresa } from "@/lib/motor";
import { hace } from "@/lib/tiempo";

export default async function InicioEmpresa({ params, searchParams }: { params: Promise<{ eid: string }>; searchParams: Promise<{ dias?: string }> }) {
  const { eid } = await params;
  const s = await exigir(eid, "ver");
  const dias = Math.min(Math.max(Number((await searchParams).dias ?? 30) || 30, 1), 365);
  const emp = await cargarEmpresa(eid);
  const hasta = new Date();
  const desde = new Date(Date.now() - dias * 86_400_000);
  const [m, canales, esperando, avisos] = await Promise.all([
    rpc<any>("metricas_empresa", { p_empresa: eid, p_desde: desde.toISOString(), p_hasta: hasta.toISOString() }),
    db().from("canales").select("id", { count: "exact", head: true }).eq("empresa_id", eid),
    db().from("conversaciones").select("id", { count: "exact", head: true }).eq("empresa_id", eid).eq("estado", "humano"),
    q<any[]>(db().from("notificaciones").select("*").eq("empresa_id", eid).order("creada", { ascending: false }).limit(8)),
  ]);
  const n = (k: string) => Number(m?.[k] ?? 0);
  const convs = n("conversaciones");
  const resueltas = convs ? Math.round(((convs - n("derivadas")) / convs) * 100) : 0;
  const temas = Object.entries((m?.temas ?? {}) as Record<string, number>);
  const maxTema = Math.max(1, ...temas.map(([, v]) => v));

  return (
    <>
      <section className="bienvenida" style={{ "--imagen": "url(/img/bienvenida.jpg)" } as React.CSSProperties}>
        <small style={{ fontWeight: 600, letterSpacing: ".12em", textTransform: "uppercase", color: "var(--primario-hondo)" }}>Hola{s.nombre ? `, ${s.nombre}` : ""}</small>
        <h1>{emp.nombre}</h1>
        <p>Así viene la atención de tu negocio en los últimos {dias} días.</p>
        <div className="fila">
          <div className="pestanas" style={{ margin: 0 }}>
            {[7, 30, 90].map((d) => (
              <Link key={d} href={`/e/${eid}?dias=${d}`} className={d === dias ? "activa" : ""}>
                {d} días
              </Link>
            ))}
          </div>
          <Link className="btn primario chico" href={`/e/${eid}/bandeja`}>Ir a la bandeja</Link>
        </div>
      </section>

      {(canales.count ?? 0) === 0 && puedeAdministrar(s, eid) && (
        <div className="alerta info">
          Para empezar: configurá el bot en <Link href={`/e/${eid}/bots`}>Bots</Link> y conectá WhatsApp o Instagram en <Link href={`/e/${eid}/canales`}>Canales</Link>.
        </div>
      )}
      {(esperando.count ?? 0) > 0 && (
        <Link href={`/e/${eid}/bandeja?f=esperando`} className="alerta aviso" style={{ display: "flex", gap: 10, alignItems: "center", textDecoration: "none" }}>
          <AlertTriangle size={18} /> {esperando.count} chat(s) esperando a una persona →
        </Link>
      )}

      <h2>Atención</h2>
      <div className="kpis">
        <Kpi icono={MessagesSquare} valor={convs} etiqueta="Conversaciones" />
        <Kpi icono={Sparkles} valor={`${resueltas}%`} etiqueta="Resueltas solo por el bot" tono="#8b5cf6" />
        <Kpi icono={AlertTriangle} valor={n("derivadas")} etiqueta="Derivadas a una persona" tono="#f59e0b" />
        <Kpi icono={Clock} valor={m?.resp_humano_min != null ? `${m.resp_humano_min} min` : "—"} etiqueta="Respuesta humana promedio" tono="#0ea5e9" />
      </div>
      <h2>Resultados</h2>
      <div className="kpis">
        <Kpi icono={Star} valor={n("leads")} etiqueta="Leads" tono="#f59e0b" />
        <Kpi icono={Flame} valor={n("leads_calientes")} etiqueta="Leads calientes" tono="#e11d48" />
        <Kpi icono={CalendarCheck} valor={n("turnos")} etiqueta="Turnos reservados" tono="#10b981" />
        <Kpi icono={ShoppingBag} valor={n("pedidos")} etiqueta="Pedidos" tono="#ec4899" />
        <Kpi icono={Wallet} valor={dinero(n("vendido"), emp.moneda)} etiqueta="Vendido por chat" tono="#14b8a6" />
      </div>

      <div className="columnas">
        <section className="tarjeta">
          <h2>Temas más consultados</h2>
          {temas.length === 0 ? (
            <p className="suave">Se calculan solos a medida que terminan las conversaciones.</p>
          ) : (
            <div className="barras">
              {temas.map(([t, v]) => (
                <div className="barra-fila" key={t}>
                  <span>{t}</span>
                  <div className="pista">
                    <div className="relleno" style={{ width: `${Math.round((v / maxTema) * 100)}%` }} />
                  </div>
                  <span>{v}</span>
                </div>
              ))}
            </div>
          )}
        </section>
        <section className="tarjeta">
          <h2>Últimos avisos</h2>
          {avisos.length === 0 ? (
            <Vacio icono={Sparkles} titulo="Todo tranquilo" imagen={VACIO.avisos}>Acá vas a ver derivaciones, leads calientes y pedidos nuevos.</Vacio>
          ) : (
            avisos.map((a) => (
              <div key={a.id} style={{ padding: "10px 0", borderBottom: "1px solid var(--linea)" }}>
                {a.link ? <Link href={a.link}><b>{a.titulo}</b></Link> : <b>{a.titulo}</b>}
                <br />
                <small>
                  {a.cuerpo} · {hace(a.creada, emp.zona_horaria)}
                </small>
              </div>
            ))
          )}
        </section>
      </div>
    </>
  );
}
