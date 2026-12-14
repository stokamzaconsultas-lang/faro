import { MessagesSquare, ShoppingBag, Store, Truck } from "lucide-react";
import Link from "next/link";
import { Formulario } from "@/components/Formulario";
import { SelectAuto } from "@/components/SelectAuto";
import { Cabecera, Chip, Vacio } from "@/components/ui";
import { VACIO } from "@/lib/imagenes";
import { exigir, puedeOperar } from "@/lib/auth";
import { db, q } from "@/lib/db";
import { dinero } from "@/lib/formato";
import * as motor from "@/lib/motor";
import { hace } from "@/lib/tiempo";
import { ESTADOS_PEDIDO as ESTADOS } from "@/lib/constantes";
import { estadoPedido } from "./acciones";

export const metadata = { title: "Pedidos" };

export default async function Pedidos({ params, searchParams }: { params: Promise<{ eid: string }>; searchParams: Promise<{ estado?: string }> }) {
  const { eid } = await params;
  const { estado = "" } = await searchParams;
  const s = await exigir(eid, "ver");
  const emp = await motor.empresa(eid);
  let consulta = db().from("pedidos").select("*,contactos(nombre,telefono),pedido_items(nombre,cantidad),pagos(estado)").eq("empresa_id", eid);
  consulta = estado ? consulta.eq("estado", estado) : consulta.in("estado", ["nuevo", "confirmado", "preparando", "enviado"]);
  const pedidos = await q<any[]>(consulta.order("creado", { ascending: false }).limit(200));
  const puede = puedeOperar(s, eid);
  return (
    <>
      <Cabecera icono={ShoppingBag} titulo="Pedidos" sub="Los pedidos que arma el bot por chat. Al cambiar el estado, le avisamos al cliente." tono="#ec4899" />
      <div className="pestanas">
        <Link href={`/e/${eid}/pedidos`} className={!estado ? "activa" : ""}>En curso</Link>
        {ESTADOS.map(([v, t]) => (
          <Link key={v} href={`/e/${eid}/pedidos?estado=${v}`} className={estado === v ? "activa" : ""}>{t}</Link>
        ))}
      </div>
      {pedidos.length === 0 ? (
        <Vacio icono={ShoppingBag} titulo="No hay pedidos acá" imagen={VACIO.pedidos}>Activá “Tomar pedidos” en el bot y cargá el catálogo.</Vacio>
      ) : (
        <div className="grilla">
          {pedidos.map((p) => (
            <div key={p.id} className="tarjeta" style={{ margin: 0 }}>
              <div className="fila entre">
                <h2 style={{ margin: 0 }}>#{p.numero}</h2>
                <b style={{ fontSize: 18 }}>{dinero(p.total, emp.moneda)}</b>
              </div>
              <p className="suave" style={{ margin: "4px 0 10px" }}>
                {p.contactos?.nombre ?? p.contactos?.telefono ?? "Cliente"} · {hace(p.creado, emp.zona_horaria)}
              </p>
              <ul style={{ margin: "0 0 10px", paddingLeft: 18 }}>
                {(p.pedido_items ?? []).map((it: any, i: number) => (
                  <li key={i}>{it.cantidad} × {it.nombre}</li>
                ))}
              </ul>
              <p style={{ fontSize: 13.5 }}>
                {p.entrega === "envio" ? <><Truck size={14} style={{ verticalAlign: -2 }} /> Envío a {p.direccion ?? "(sin dirección)"}</> : <><Store size={14} style={{ verticalAlign: -2 }} /> Retira en el local</>}
                {p.notas && <><br />Notas: {p.notas}</>}
                {p.pagos?.estado && <><br />Pago online: <Chip tipo={p.pagos.estado === "aprobado" ? "ok" : "aviso"}>{p.pagos.estado}</Chip></>}
              </p>
              <div className="fila">
                {puede && (
                  <Formulario accion={estadoPedido.bind(null, eid, p.id)}>
                    <SelectAuto name="estado" defaultValue={p.estado} opciones={ESTADOS} />
                  </Formulario>
                )}
                {p.conversacion_id && (
                  <Link className="btn chico fantasma" href={`/e/${eid}/bandeja?c=${p.conversacion_id}`}><MessagesSquare /> Chat</Link>
                )}
              </div>
            </div>
          ))}
        </div>
      )}
    </>
  );
}
