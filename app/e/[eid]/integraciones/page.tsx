import { Plug } from "lucide-react";
import { Formulario } from "@/components/Formulario";
import { Cabecera } from "@/components/ui";
import { exigir } from "@/lib/auth";
import { EVENTOS_WEBHOOK } from "@/lib/constantes";
import { db, q, urlPublica } from "@/lib/db";
import type { Bot } from "@/lib/tipos";
import * as acc from "./acciones";

export const metadata = { title: "Integraciones" };

const APPS_SCRIPT = `function doPost(e) {
  var hoja = SpreadsheetApp.getActiveSpreadsheet().getSheetByName('Faro') ||
             SpreadsheetApp.getActiveSpreadsheet().insertSheet('Faro');
  var d = JSON.parse(e.postData.contents);
  if (hoja.getLastRow() === 0) hoja.appendRow(['Fecha', 'Evento', 'Datos']);
  hoja.appendRow([d.fecha, d.evento, JSON.stringify(d.datos)]);
  return ContentService.createTextOutput('ok');
}`;

export default async function Integraciones({ params }: { params: Promise<{ eid: string }> }) {
  const { eid } = await params;
  await exigir(eid, "admin");
  const [bots, herramientas, mcps, hooks, servicios, url] = await Promise.all([
    q<Pick<Bot, "id" | "nombre">[]>(db().from("bots").select("id,nombre").eq("empresa_id", eid)),
    q<any[]>(db().from("herramientas").select("*").eq("empresa_id", eid).order("nombre")),
    q<any[]>(db().from("conectores_mcp").select("*").eq("empresa_id", eid).order("nombre")),
    q<any[]>(db().from("webhooks_salientes").select("*").eq("empresa_id", eid)),
    q<any[]>(db().from("integraciones").select("*").eq("empresa_id", eid)),
    urlPublica(),
  ]);
  const servicio = (t: string) => servicios.find((x) => x.tipo === t);
  const tienda = servicios.find((x) => ["tiendanube", "shopify", "woocommerce"].includes(x.tipo));
  const SelectorBot = ({ actual }: { actual?: string | null }) => (
    <select name="bot_id" defaultValue={actual ?? ""}>
      <option value="">Todos los bots</option>
      {bots.map((b) => <option key={b.id} value={b.id}>{b.nombre}</option>)}
    </select>
  );
  const FormHerramienta = ({ h }: { h?: any }) => (
    <Formulario accion={acc.guardarHerramienta.bind(null, eid)} className="tarjeta compacta pila" limpiar={!h}>
      {h && <input type="hidden" name="id" value={h.id} />}
      <div className="columnas">
        <label>Nombre (minúsculas y _)<input name="nombre" pattern="[a-z][a-z0-9_]{1,40}" required defaultValue={h?.nombre} placeholder="consultar_stock" /></label>
        <label>Bot<SelectorBot actual={h?.bot_id} /></label>
        <label>Método<select name="metodo" defaultValue={h?.metodo ?? "POST"}>{["POST", "GET", "PUT", "PATCH"].map((m) => <option key={m}>{m}</option>)}</select></label>
        <label>URL<input type="url" name="url" required defaultValue={h?.url} placeholder="https://api.miempresa.com/stock" /></label>
      </div>
      <label>Cuándo usarla (se lo explica al bot)<textarea name="descripcion" required defaultValue={h?.descripcion} /></label>
      <label>Parámetros <span className="ayuda">Uno por línea: nombre | texto/numero/si_no | descripción | si/no (requerido)</span>
        <textarea name="parametros" placeholder="producto | texto | Nombre o código del producto | si" defaultValue={(h?.parametros ?? []).map((p: any) => `${p.nombre} | ${p.tipo} | ${p.descripcion} | ${p.requerido ? "si" : "no"}`).join("\n")} />
      </label>
      <div className="columnas">
        <label>Headers extra (JSON)<input name="headers" defaultValue={h?.headers && Object.keys(h.headers).length ? JSON.stringify(h.headers) : ""} placeholder='{"X-Cuenta": "123"}' /></label>
        <label>Token (Bearer, opcional)<input type="password" name="token" autoComplete="off" placeholder={h?.secreto_id ? "Guardado — vacío para mantener" : ""} /></label>
      </div>
      <div className="fila">
        <label className="check"><input type="checkbox" name="activa" defaultChecked={h ? h.activa : true} /> Activa</label>
        <button className="btn chico primario">Guardar herramienta</button>
      </div>
      <small>Con POST, Faro envía {"{"}&quot;parametros&quot;: {"{…}"}, &quot;contacto&quot;: {"{…}"}{"}"}. Con GET, los parámetros van en la URL. La respuesta se le pasa al bot.</small>
    </Formulario>
  );

  return (
    <>
      <Cabecera icono={Plug} titulo="Integraciones" sub="Conectá tus sistemas para que el bot consulte datos y registre lo que pasa." tono="#6366f1" />
      <details className="bloque" open>
        <summary>Herramientas propias (APIs)</summary>
        <div className="cuerpo">
          <p className="ayuda" style={{ margin: 0 }}>El bot llama a tu API cuando hace falta: consultar stock, crear un lead en tu CRM, ver el estado de un envío…</p>
          {herramientas.map((h) => (
            <div key={h.id} className="pila" style={{ gap: 4 }}>
              <FormHerramienta h={h} />
              <Formulario accion={acc.borrar.bind(null, eid, "herramientas", h.id)} confirmar="¿Borrar herramienta?" silencioso><button className="btn chico fantasma">Borrar</button></Formulario>
            </div>
          ))}
          <h3 style={{ margin: "6px 0 0" }}>Nueva herramienta</h3>
          <FormHerramienta />
        </div>
      </details>
      <details className="bloque">
        <summary>Conectores MCP</summary>
        <div className="cuerpo">
          <p className="ayuda" style={{ margin: 0 }}>Conectá un servidor MCP (HTTP) y el bot podrá usar sus herramientas. Elegí cuáles habilitar.</p>
          {mcps.map((c) => (
            <div key={c.id} className="tarjeta compacta pila">
              <div className="fila entre"><b>{c.nombre}</b><small>{c.url}</small></div>
              {Array.isArray(c.herramientas_cache) ? (
                <Formulario accion={acc.permitidasMcp.bind(null, eid, c.id)} className="pila" style={{ gap: 6 }}>
                  {c.herramientas_cache.map((h: any) => (
                    <label key={h.name} className="check">
                      <input type="checkbox" name={`t_${h.name}`} defaultChecked={!c.permitidas || c.permitidas.includes(h.name)} />
                      <span><b>{h.name}</b> <small>{String(h.description ?? "").slice(0, 140)}</small></span>
                    </label>
                  ))}
                  <div><button className="btn chico">Guardar selección</button></div>
                </Formulario>
              ) : (
                <small>Sin herramientas cargadas todavía.</small>
              )}
              <div className="fila">
                <Formulario accion={acc.actualizarMcp.bind(null, eid, c.id)}><button className="btn chico">Actualizar herramientas</button></Formulario>
                <Formulario accion={acc.borrar.bind(null, eid, "conectores_mcp", c.id)} confirmar="¿Borrar conector?" silencioso><button className="btn chico peligro">Borrar</button></Formulario>
              </div>
            </div>
          ))}
          <Formulario accion={acc.guardarMcp.bind(null, eid)} className="columnas" limpiar>
            <label>Nombre (minúsculas)<input name="nombre" pattern="[a-z][a-z0-9_]{1,20}" required placeholder="crm" /></label>
            <label>URL del servidor MCP<input type="url" name="url" required placeholder="https://mcp.ejemplo.com/mcp" /></label>
            <label>Token (Bearer, opcional)<input type="password" name="token" autoComplete="off" /></label>
            <label>Bot<SelectorBot /></label>
            <div><button className="btn">Agregar conector</button></div>
          </Formulario>
        </div>
      </details>
      <details className="bloque">
        <summary>Webhooks de eventos (Zapier, Make, n8n, tu CRM)</summary>
        <div className="cuerpo">
          {hooks.map((h) => (
            <div key={h.id} className="fila entre">
              <div>
                <b>{h.url}</b><br />
                <small>Eventos: {(h.eventos ?? []).join(", ")} · firma HMAC-SHA256 en X-Faro-Firma con el secreto <code>{h.secreto}</code></small>
              </div>
              <Formulario accion={acc.borrar.bind(null, eid, "webhooks_salientes", h.id)} confirmar="¿Borrar webhook?" silencioso><button className="btn chico peligro">Borrar</button></Formulario>
            </div>
          ))}
          <Formulario accion={acc.guardarWebhook.bind(null, eid)} className="pila" limpiar>
            <label>URL<input type="url" name="url" required /></label>
            <div className="fila">{EVENTOS_WEBHOOK.map(([v, t]) => <label key={v} className="check"><input type="checkbox" name={`ev_${v}`} defaultChecked /> {t}</label>)}</div>
            <div><button className="btn">Agregar webhook</button></div>
          </Formulario>
        </div>
      </details>
      <details className="bloque">
        <summary>Mercado Pago (señas y pagos de pedidos)</summary>
        <Formulario accion={acc.guardarServicio.bind(null, eid, "mercadopago")} className="cuerpo" limpiar>
          {servicio("mercadopago") && <div className="alerta ok" style={{ margin: 0 }}>Conectado ✓</div>}
          <p className="ayuda" style={{ margin: 0 }}>En mercadopago.com.ar/developers → Tus integraciones → Credenciales de producción, copiá el Access Token.</p>
          <label>Access Token<input type="password" name="token" autoComplete="off" required /></label>
          <div><button className="btn">Guardar</button></div>
          <small>Webhook (se configura solo): <code>{url}/api/webhook/mp/{eid}</code></small>
        </Formulario>
      </details>
      <details className="bloque">
        <summary>Tienda online (Tiendanube, Shopify, WooCommerce)</summary>
        <Formulario accion={acc.guardarServicio.bind(null, eid, "tienda")} className="cuerpo" limpiar>
          {tienda && <div className="alerta ok" style={{ margin: 0 }}>Conectada: {tienda.tipo} ✓</div>}
          <div className="columnas">
            <label>Plataforma<select name="plataforma"><option value="tiendanube">Tiendanube</option><option value="shopify">Shopify</option><option value="woocommerce">WooCommerce</option></select></label>
            <label>ID de tienda / dominio / URL <span className="ayuda">Tiendanube: ID · Shopify: mitienda.myshopify.com · WooCommerce: https://mitienda.com</span><input name="direccion" required /></label>
            <label>Token de acceso <span className="ayuda">WooCommerce: clave:secreto</span><input type="password" name="token" autoComplete="off" required /></label>
          </div>
          <div><button className="btn">Conectar</button></div>
        </Formulario>
      </details>
      <details className="bloque">
        <summary>Google Sheets</summary>
        <Formulario accion={acc.guardarServicio.bind(null, eid, "sheets")} className="cuerpo">
          {servicio("sheets") && <div className="alerta ok" style={{ margin: 0 }}>Conectado: <small>{servicio("sheets").config?.url}</small></div>}
          <p className="ayuda" style={{ margin: 0 }}>1) Abrí tu planilla → Extensiones → Apps Script. 2) Pegá este código. 3) Implementar → Aplicación web, acceso “Cualquier persona”. 4) Pegá acá la URL.</p>
          <pre style={{ background: "var(--superficie-fuerte)", padding: 12, borderRadius: 14, overflow: "auto", fontSize: 12.5, margin: 0 }}>{APPS_SCRIPT}</pre>
          <label>URL de la aplicación web<input type="url" name="url" required placeholder="https://script.google.com/macros/s/.../exec" /></label>
          <div><button className="btn">Guardar</button></div>
        </Formulario>
      </details>
    </>
  );
}
