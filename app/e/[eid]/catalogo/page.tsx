import { Package, RefreshCw } from "lucide-react";
import { Formulario } from "@/components/Formulario";
import { Cabecera, Chip, Vacio } from "@/components/ui";
import { VACIO } from "@/lib/imagenes";
import { exigir } from "@/lib/auth";
import { db, q } from "@/lib/db";
import * as motor from "@/lib/motor";
import * as acc from "../pedidos/acciones";

export const metadata = { title: "Catálogo" };

function FormProducto({ eid, p, categorias, moneda }: { eid: string; p?: any; categorias: any[]; moneda: string }) {
  return (
    <Formulario accion={acc.guardarProducto.bind(null, eid)} className="tarjeta compacta pila" limpiar={!p}>
      {p && <input type="hidden" name="id" value={p.id} />}
      <div className="fila" style={{ alignItems: "flex-start" }}>
        {/* eslint-disable-next-line @next/next/no-img-element */}
        {p?.imagen_url && <img src={p.imagen_url} alt="" width={80} height={80} style={{ objectFit: "cover", borderRadius: 18 }} />}
        <div className="columnas tres" style={{ flex: 1 }}>
          <label>Nombre<input name="nombre" defaultValue={p?.nombre} required /></label>
          <label>Precio ({moneda})<input type="number" step="0.01" name="precio" defaultValue={p?.precio ?? ""} /></label>
          <label>Categoría<select name="categoria_id" defaultValue={p?.categoria_id ?? ""}><option value="">—</option>{categorias.map((c) => <option key={c.id} value={c.id}>{c.nombre}</option>)}</select></label>
          <label>Stock (vacío = sin control)<input type="number" name="stock" defaultValue={p?.stock ?? ""} /></label>
          <label>Foto<input type="file" name="imagen" accept="image/*" /></label>
          <label>SKU<input name="sku" defaultValue={p?.sku ?? ""} /></label>
        </div>
      </div>
      <label>Descripción<input name="descripcion" defaultValue={p?.descripcion ?? ""} /></label>
      <div className="fila">
        <label className="check"><input type="checkbox" name="disponible" defaultChecked={p ? p.disponible : true} /> Disponible</label>
        {p?.origen && p.origen !== "panel" && <Chip tipo="info">{p.origen}</Chip>}
        <button className="btn chico primario">{p ? "Guardar" : "Agregar producto"}</button>
      </div>
    </Formulario>
  );
}

export default async function Catalogo({ params }: { params: Promise<{ eid: string }> }) {
  const { eid } = await params;
  await exigir(eid, "admin");
  const [emp, categorias, productos, tienda] = await Promise.all([
    motor.empresa(eid),
    q<any[]>(db().from("categorias").select("*").eq("empresa_id", eid).order("orden")),
    q<any[]>(db().from("productos").select("*").eq("empresa_id", eid).order("orden").limit(1000)),
    q<any[]>(db().from("integraciones").select("tipo").eq("empresa_id", eid).in("tipo", ["tiendanube", "shopify", "woocommerce"])),
  ]);
  return (
    <>
      <Cabecera icono={Package} titulo="Catálogo" sub="El bot lo consulta para informar precios y stock, mandar fotos y tomar pedidos." tono="#f97316">
        {tienda.length > 0 && (
          <Formulario accion={acc.importarTienda.bind(null, eid)}>
            <button className="btn"><RefreshCw /> Importar de {tienda[0].tipo}</button>
          </Formulario>
        )}
      </Cabecera>
      <details className="bloque">
        <summary>Categorías</summary>
        <div className="cuerpo">
          <div className="fila">
            {categorias.map((c) => (
              <Formulario key={c.id} accion={acc.borrar.bind(null, eid, "categorias", c.id)} confirmar="¿Borrar categoría?" silencioso>
                <button className="chip sin-punto" style={{ border: 0, cursor: "pointer" }} title="Borrar">{c.nombre} ✕</button>
              </Formulario>
            ))}
          </div>
          <Formulario accion={acc.crearCategoria.bind(null, eid)} className="fila" limpiar silencioso>
            <input name="nombre" placeholder="Nueva categoría" required style={{ flex: 1 }} />
            <button className="btn chico">Agregar</button>
          </Formulario>
        </div>
      </details>
      <details className="bloque" open>
        <summary>Nuevo producto</summary>
        <div className="cuerpo"><FormProducto eid={eid} categorias={categorias} moneda={emp.moneda} /></div>
      </details>
      <h2>Productos ({productos.length})</h2>
      {productos.length === 0 && <Vacio icono={Package} titulo="Todavía no hay productos" imagen={VACIO.catalogo}>Cargalos arriba o importalos desde tu tienda online en Integraciones.</Vacio>}
      <div className="pila">
        {productos.map((p) => (
          <div key={p.id} className="pila" style={{ gap: 4 }}>
            <FormProducto eid={eid} p={p} categorias={categorias} moneda={emp.moneda} />
            <Formulario accion={acc.borrar.bind(null, eid, "productos", p.id)} confirmar="¿Borrar producto?" silencioso>
              <button className="btn chico fantasma">Borrar</button>
            </Formulario>
          </div>
        ))}
      </div>
    </>
  );
}
