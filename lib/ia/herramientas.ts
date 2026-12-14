// Herramientas que el bot puede usar: definiciones (JSON Schema) y ejecución.
import "server-only";
import type Anthropic from "@anthropic-ai/sdk";
import * as agenda from "../agenda";
import { db, leerSecreto, q } from "../db";
import { evento, equipo } from "../notificar";
import { herramientaActiva, lista, nombreVisible } from "../tipos";
import { fechaLocal, fechaHoraLocal, formato, parsearLocal } from "../tiempo";
import { dinero } from "../formato";
import * as mcp from "./mcp";
import { horarioHumano } from "./prompt";
import type { Contexto } from "./turno";

/** Herramienta externa: API HTTP definida en el panel o herramienta de un conector MCP. */
export type Externa =
  | { tipo: "api"; nombre: string; descripcion: string; esquema: any; metodo: string; url: string; headers: Record<string, string>; secretoId: string | null }
  | { tipo: "mcp"; nombre: string; descripcion: string; esquema: any; url: string; secretoId: string | null; herramienta: string };

const h = (name: string, description: string, properties: Record<string, any>, required: string[] = []): Anthropic.Tool => ({
  name,
  description,
  input_schema: { type: "object", properties, required },
});

/** Herramientas API y MCP de la empresa que aplican a este bot. */
export async function cargarExternas(ctx: Contexto): Promise<Externa[]> {
  const filtroBot = `bot_id.is.null,bot_id.eq.${ctx.bot.id}`;
  const [apis, mcps] = await Promise.all([
    q<any[]>(db().from("herramientas").select("*").eq("empresa_id", ctx.empresa.id).eq("activa", true).or(filtroBot)),
    q<any[]>(db().from("conectores_mcp").select("*").eq("empresa_id", ctx.empresa.id).eq("activo", true).or(filtroBot)),
  ]);
  const out: Externa[] = [];
  for (const a of apis) {
    const properties: Record<string, any> = {};
    const required: string[] = [];
    for (const p of a.parametros ?? []) {
      if (!p.nombre) continue;
      const tipo = ["number", "numero"].includes(p.tipo) ? "number" : ["boolean", "si_no"].includes(p.tipo) ? "boolean" : "string";
      properties[p.nombre] = { type: tipo, description: p.descripcion ?? "" };
      if (p.requerido) required.push(p.nombre);
    }
    out.push({ tipo: "api", nombre: a.nombre, descripcion: a.descripcion, esquema: { type: "object", properties, required }, metodo: a.metodo, url: a.url, headers: a.headers ?? {}, secretoId: a.secreto_id });
  }
  for (const c of mcps) {
    const permitidas: string[] | null = c.permitidas;
    for (const t of c.herramientas_cache ?? []) {
      if (!t.name || (permitidas && !permitidas.includes(t.name))) continue;
      out.push({
        tipo: "mcp",
        nombre: `${c.nombre}__${t.name}`.replace(/[^a-zA-Z0-9_-]/g, "").slice(0, 64),
        descripcion: String(t.description ?? "").slice(0, 1000),
        esquema: t.inputSchema ?? { type: "object", properties: {} },
        url: c.url,
        secretoId: c.secreto_id,
        herramienta: t.name,
      });
    }
  }
  return out;
}

/** Definiciones para la API según lo habilitado en el bot. */
export async function definiciones(ctx: Contexto): Promise<Anthropic.Tool[]> {
  const b = ctx.bot;
  const t: Anthropic.Tool[] = [
    h(
      "actualizar_ficha",
      "Guarda datos que el cliente contó sobre sí mismo, para recordarlos en futuras conversaciones. Usalo apenas te diga algo útil (nombre, email, preferencias, situación).",
      {
        nombre: { type: "string", description: "Nombre del cliente" },
        email: { type: "string" },
        telefono: { type: "string" },
        datos: { type: "object", description: 'Otros datos como pares clave/valor de texto, p. ej. {"barrio":"Palermo"}', additionalProperties: { type: "string" } },
      },
    ),
    h("registrar_pregunta_sin_respuesta", "Registra una pregunta del cliente que no pudiste responder con tu información, para que el equipo la complete.", {
      pregunta: { type: "string", description: "La pregunta, redactada de forma general" },
    }, ["pregunta"]),
    h(
      "enviar_opciones",
      "Envía un mensaje con opciones para tocar (botones o lista). Usalo cuando el cliente tenga que elegir entre alternativas concretas (horarios, sucursales, sí/no). El texto del mensaje va acá: no lo repitas en tu respuesta.",
      {
        texto: { type: "string", description: "Mensaje que acompaña las opciones" },
        opciones: { type: "array", items: { type: "string", maxLength: 24 }, minItems: 1, maxItems: 10, description: "Opciones cortas (máx. 24 caracteres)" },
      },
      ["texto", "opciones"],
    ),
  ];
  if (herramientaActiva(b, "derivar")) {
    t.push(
      h("derivar_a_humano", "Pasa la conversación a una persona del equipo. La IA deja de responder en este chat hasta que el equipo lo devuelva.", {
        motivo: { type: "string", enum: ["pedido_cliente", "no_sabe", "enojo_reclamo", "tema_sensible", "lead_caliente", "otro"] },
        resumen: { type: "string", description: "En 1-2 líneas: qué quiere el cliente y qué falta resolver" },
      }, ["motivo", "resumen"]),
    );
  }
  if (herramientaActiva(b, "leads")) {
    const campos = lista(b.herramientas?.leads?.campos);
    t.push(
      h(
        "guardar_lead",
        `Guarda o actualiza un lead (posible cliente) cuando muestre interés concreto. Datos a intentar obtener de forma natural (sin interrogar): ${(campos.length ? campos : ["nombre", "teléfono o email", "interés"]).join(", ")}. Puntaje: caliente = quiere comprar/contratar pronto; tibio = interesado; frío = solo consulta.`,
        {
          datos: { type: "object", additionalProperties: { type: "string" }, description: "Datos obtenidos (clave: valor)" },
          puntaje: { type: "string", enum: ["caliente", "tibio", "frio"] },
          resumen: { type: "string", description: "Qué busca el lead" },
        },
        ["datos", "puntaje", "resumen"],
      ),
    );
  }
  if (herramientaActiva(b, "ubicacion")) {
    t.push(h("enviar_ubicacion", "Envía la ubicación de una sucursal como pin de mapa.", { sucursal: { type: "string", description: "Nombre de la sucursal (vacío = la principal)" } }));
  }
  if (herramientaActiva(b, "catalogo") || herramientaActiva(b, "pedidos")) {
    t.push(h("buscar_productos", "Busca productos del catálogo con precio y disponibilidad actualizados. Usalo siempre antes de informar precios.", { consulta: { type: "string", description: "Texto a buscar; vacío lista los primeros" } }));
    t.push(h("enviar_foto_producto", "Envía la foto de un producto con su nombre y precio.", { producto_id: { type: "string" } }, ["producto_id"]));
  }
  if (herramientaActiva(b, "pedidos")) {
    t.push(
      h(
        "crear_pedido",
        "Registra un pedido confirmado por el cliente. Antes de llamarlo, repasá con el cliente los productos, cantidades, total y forma de entrega, y esperá su confirmación.",
        {
          items: { type: "array", items: { type: "object", properties: { producto_id: { type: "string" }, cantidad: { type: "integer", minimum: 1 } }, required: ["producto_id", "cantidad"] } },
          entrega: { type: "string", enum: ["retiro", "envio"] },
          direccion: { type: "string" },
          notas: { type: "string" },
          pagar_online: { type: "boolean", description: "true si el cliente quiere pagar ahora con link de pago" },
        },
        ["items", "entrega"],
      ),
    );
    t.push(h("mis_pedidos", "Consulta los pedidos recientes de este cliente y su estado.", {}));
    const tienda = await q<any[]>(db().from("integraciones").select("id").eq("empresa_id", ctx.empresa.id).in("tipo", ["tiendanube", "shopify", "woocommerce"]).eq("activa", true).limit(1));
    if (tienda.length) t.push(h("consultar_pedido_tienda", "Consulta el estado de un pedido hecho en la tienda online, por número de pedido.", { numero: { type: "string" } }, ["numero"]));
  }
  if (herramientaActiva(b, "agenda")) {
    t.push(h("listar_servicios", "Lista los servicios con duración, precio y si piden seña.", {}));
    t.push(
      h("ver_disponibilidad", "Devuelve horarios libres para un servicio. Ofrecé al cliente pocas opciones (3-5) con enviar_opciones.", {
        servicio_id: { type: "string" },
        fecha_desde: { type: "string", description: "AAAA-MM-DD (por defecto hoy)" },
        profesional_id: { type: "string", description: "Opcional: un profesional específico" },
      }, ["servicio_id"]),
    );
    t.push(
      h("reservar_turno", "Reserva un turno en un horario devuelto por ver_disponibilidad, después de que el cliente lo confirme.", {
        servicio_id: { type: "string" },
        profesional_id: { type: "string" },
        inicio: { type: "string", description: "AAAA-MM-DD HH:MM, hora local" },
        nombre: { type: "string", description: "Nombre del cliente para el turno" },
        notas: { type: "string" },
      }, ["servicio_id", "profesional_id", "inicio", "nombre"]),
    );
    t.push(h("mis_turnos", "Lista los próximos turnos de este cliente.", {}));
    t.push(h("cancelar_turno", "Cancela un turno del cliente (confirmá antes con él).", { turno_id: { type: "string" } }, ["turno_id"]));
    t.push(
      h("reprogramar_turno", "Mueve un turno del cliente a otro horario libre (primero consultá disponibilidad).", {
        turno_id: { type: "string" },
        nuevo_inicio: { type: "string", description: "AAAA-MM-DD HH:MM" },
        profesional_id: { type: "string" },
      }, ["turno_id", "nuevo_inicio"]),
    );
    t.push(
      h("anotar_lista_espera", "Anota al cliente en lista de espera si no hay horarios que le sirvan; se le avisa si se libera uno.", {
        servicio_id: { type: "string" },
        desde: { type: "string", description: "AAAA-MM-DD" },
        hasta: { type: "string", description: "AAAA-MM-DD" },
      }, ["servicio_id", "desde", "hasta"]),
    );
  }
  for (const e of ctx.externas) t.push({ name: e.nombre, description: e.descripcion, input_schema: e.esquema });
  return t;
}

const s = (v: any, k: string): string => (typeof v?.[k] === "string" ? v[k] : "");

/** Ejecuta una herramienta y devuelve el texto para el tool_result. */
export async function ejecutar(ctx: Contexto, nombre: string, input: any): Promise<string> {
  const emp = ctx.empresa.id;
  const tz = ctx.empresa.zona_horaria;
  switch (nombre) {
    case "actualizar_ficha": {
      const ficha = { ...(ctx.contacto.ficha ?? {}), ...(input.datos ?? {}) };
      const cambios: Record<string, any> = { ficha };
      for (const campo of ["nombre", "email", "telefono"]) if (s(input, campo).trim()) cambios[campo] = s(input, campo).trim();
      await q(db().from("contactos").update(cambios).eq("id", ctx.contacto.id));
      ctx.contacto = { ...ctx.contacto, ...cambios };
      return "Guardado.";
    }
    case "registrar_pregunta_sin_respuesta":
      await q(db().from("aprendizaje").insert({ empresa_id: emp, bot_id: ctx.bot.id, conversacion_id: ctx.conv.id, pregunta: s(input, "pregunta") }));
      return "Registrada. El equipo la va a completar.";
    case "enviar_opciones": {
      const opciones = (input.opciones ?? []).filter((o: any) => typeof o === "string").map((o: string) => o.slice(0, 24)).slice(0, 10);
      ctx.salidas.push({ tipo: "opciones", texto: s(input, "texto"), opciones });
      return "Enviado al cliente. No repitas el texto; esperá su elección.";
    }
    case "derivar_a_humano": {
      ctx.derivado = { motivo: s(input, "motivo"), resumen: s(input, "resumen") };
      const [disponible, vuelve] = horarioHumano(ctx.empresa);
      return disponible
        ? "Derivado. Avisale al cliente que una persona del equipo sigue la conversación en breve."
        : `Derivado. El equipo no está disponible ahora: avisale que le responden ${vuelve}.`;
    }
    case "guardar_lead": {
      const existente = await q<any>(db().from("leads").select("id,datos").eq("conversacion_id", ctx.conv.id).maybeSingle());
      const datos = { ...(existente?.datos ?? {}), ...(input.datos ?? {}), resumen: s(input, "resumen") };
      const puntaje = ["caliente", "tibio", "frio"].includes(input.puntaje) ? input.puntaje : "tibio";
      if (existente) {
        await q(db().from("leads").update({ datos, puntaje }).eq("id", existente.id));
      } else {
        const seg = ctx.bot.seguimiento;
        const proximo = seg?.activo ? new Date(Date.now() + (seg.horas?.[0] ?? 24) * 3600_000).toISOString() : null;
        const lead = await q<any>(
          db().from("leads").insert({ empresa_id: emp, contacto_id: ctx.contacto.id, conversacion_id: ctx.conv.id, bot_id: ctx.bot.id, datos, puntaje, proximo_seguimiento: proximo }).select().single(),
        );
        await evento(emp, "lead.creado", { lead, contacto: nombreVisible(ctx.contacto) });
        if (puntaje === "caliente") await equipo(ctx.empresa, "Lead caliente", `${nombreVisible(ctx.contacto)}: ${s(input, "resumen")}`, `/e/${emp}/bandeja?c=${ctx.conv.id}`);
      }
      return "Lead guardado.";
    }
    case "enviar_ubicacion": {
      const sucursales = await q<any[]>(db().from("sucursales").select("*").eq("empresa_id", emp).eq("activa", true));
      const buscada = s(input, "sucursal").toLowerCase();
      const suc = (buscada && sucursales.find((x) => String(x.nombre).toLowerCase().includes(buscada))) || sucursales[0];
      if (!suc) throw new Error("no hay sucursales cargadas");
      if (suc.lat == null || suc.lng == null) return `La sucursal no tiene coordenadas. Dirección: ${suc.direccion ?? ""}`;
      ctx.salidas.push({ tipo: "ubicacion", nombre: suc.nombre, direccion: suc.direccion ?? "", lat: suc.lat, lng: suc.lng });
      return "Ubicación enviada.";
    }
    case "buscar_productos": {
      let consulta = db().from("productos").select("id,nombre,descripcion,precio,disponible,stock,categorias(nombre)").eq("empresa_id", emp);
      const texto = s(input, "consulta").replace(/[,()*]/g, " ").trim();
      if (texto) consulta = consulta.or(`nombre.ilike.*${texto}*,descripcion.ilike.*${texto}*`);
      const prods = await q<any[]>(consulta.order("orden").limit(15));
      if (!prods.length) return "No se encontraron productos para esa búsqueda.";
      return JSON.stringify(
        prods.map((p) => ({
          id: p.id,
          nombre: p.nombre,
          descripcion: p.descripcion,
          precio: p.precio,
          moneda: ctx.empresa.moneda,
          disponible: p.disponible && (p.stock == null || p.stock > 0),
          categoria: p.categorias?.nombre,
        })),
      );
    }
    case "enviar_foto_producto": {
      const p = await q<any>(db().from("productos").select("*").eq("id", s(input, "producto_id")).eq("empresa_id", emp).maybeSingle());
      if (!p) throw new Error("producto inexistente");
      if (!p.imagen_url) return "Ese producto no tiene foto cargada.";
      ctx.salidas.push({ tipo: "imagen", url: p.imagen_url, texto: `*${p.nombre}* ${p.precio != null ? dinero(p.precio, ctx.empresa.moneda) : ""}`.trim() });
      return "Foto enviada.";
    }
    case "crear_pedido":
      return crearPedido(ctx, input);
    case "mis_pedidos": {
      const ps = await q<any[]>(
        db().from("pedidos").select("numero,estado,entrega,total,creado,pedido_items(nombre,cantidad)").eq("contacto_id", ctx.contacto.id).order("creado", { ascending: false }).limit(5),
      );
      return ps.length ? JSON.stringify(ps) : "El cliente no tiene pedidos.";
    }
    case "consultar_pedido_tienda": {
      const { estadoPedido } = await import("../externos/tiendas");
      return estadoPedido(emp, s(input, "numero"));
    }
    case "listar_servicios": {
      const sv = await agenda.servicios(emp);
      if (!sv.length) return "No hay servicios cargados.";
      return JSON.stringify(
        sv.map((x) => ({ id: x.id, nombre: x.nombre, descripcion: x.descripcion, duracion_min: x.duracion_min, precio: x.precio, sena: x.sena_modo === "no" ? null : { modo: x.sena_modo, monto: agenda.montoSena(x) } })),
      );
    }
    case "ver_disponibilidad": {
      const sv = await agenda.servicio(emp, s(input, "servicio_id"));
      const hoy = fechaLocal(new Date(), tz);
      const pedida = s(input, "fecha_desde");
      const desde = /^\d{4}-\d{2}-\d{2}$/.test(pedida) && pedida >= hoy ? pedida : hoy;
      const huecos = await agenda.disponibilidad(ctx.empresa, sv, s(input, "profesional_id") || null, desde, 7);
      if (!huecos.length) return "No hay horarios libres en los próximos 7 días. Ofrecé anotarlo en lista de espera o probar otra semana.";
      const porDia: { dia: string; horarios: any[] }[] = [];
      for (const hu of huecos) {
        const dia = fechaLocal(hu.inicio, tz);
        let grupo = porDia.at(-1);
        if (!grupo || grupo.dia !== dia) {
          if (porDia.length === 4) break;
          grupo = { dia, horarios: [] };
          porDia.push(grupo);
        }
        if (grupo.horarios.length < 6) grupo.horarios.push({ inicio: fechaHoraLocal(hu.inicio, tz), profesional_id: hu.profesionalId, profesional: hu.profesional });
      }
      return JSON.stringify(porDia);
    }
    case "reservar_turno": {
      const sv = await agenda.servicio(emp, s(input, "servicio_id"));
      const inicio = parsearLocal(s(input, "inicio"), tz);
      if (!ctx.contacto.nombre && s(input, "nombre")) {
        await q(db().from("contactos").update({ nombre: s(input, "nombre") }).eq("id", ctx.contacto.id));
        ctx.contacto.nombre = s(input, "nombre");
      }
      const r = await agenda.reservar(ctx.empresa, sv, s(input, "profesional_id"), inicio, ctx.contacto.id, ctx.conv.id, s(input, "notas") || null);
      return r.linkPago && r.sena
        ? `Turno reservado (id ${r.turnoId}) PENDIENTE DE PAGO. Para confirmarlo, el cliente tiene que pagar la seña de ${dinero(r.sena, ctx.empresa.moneda)} en este link (vence en 2 horas): ${r.linkPago}`
        : `Turno confirmado (id ${r.turnoId}). Confirmale al cliente día, hora y servicio.`;
    }
    case "mis_turnos": {
      const ts = await q<any[]>(
        db()
          .from("turnos")
          .select("id,inicio,estado,servicios(nombre),profesionales(nombre),pagos(link,estado)")
          .eq("contacto_id", ctx.contacto.id)
          .in("estado", ["pendiente_pago", "confirmado"])
          .gte("inicio", new Date().toISOString())
          .order("inicio"),
      );
      if (!ts.length) return "El cliente no tiene turnos próximos.";
      return JSON.stringify(
        ts.map((t) => ({ turno_id: t.id, inicio: fechaHoraLocal(new Date(t.inicio), tz), estado: t.estado, servicio: t.servicios?.nombre, profesional: t.profesionales?.nombre, link_pago: t.pagos?.link })),
      );
    }
    case "cancelar_turno":
      await turnoDelContacto(ctx, s(input, "turno_id"));
      await agenda.cancelar(ctx.empresa, s(input, "turno_id"));
      return "Turno cancelado.";
    case "reprogramar_turno": {
      const t = await turnoDelContacto(ctx, s(input, "turno_id"));
      const sv = await agenda.servicio(emp, t.servicio_id);
      const inicio = parsearLocal(s(input, "nuevo_inicio"), tz);
      const pro = s(input, "profesional_id") || t.profesional_id;
      // Se libera el turno actual y se reserva el nuevo; si falla, se restaura.
      await q(db().from("turnos").update({ estado: "cancelado" }).eq("id", t.id));
      try {
        const r = await agenda.reservar(ctx.empresa, sv, pro, inicio, ctx.contacto.id, ctx.conv.id, "Reprogramado");
        // La seña ya pagada se respeta: el turno nuevo queda confirmado y hereda el pago.
        if (t.pago_id) await q(db().from("turnos").update({ estado: "confirmado", pago_id: t.pago_id }).eq("id", r.turnoId));
        return `Turno reprogramado a ${formato(inicio, tz, "diaHora")}.`;
      } catch (e) {
        await q(db().from("turnos").update({ estado: t.estado }).eq("id", t.id));
        throw e;
      }
    }
    case "anotar_lista_espera":
      await agenda.servicio(emp, s(input, "servicio_id"));
      await q(db().from("lista_espera").insert({ empresa_id: emp, servicio_id: s(input, "servicio_id"), contacto_id: ctx.contacto.id, desde: s(input, "desde"), hasta: s(input, "hasta") }));
      return "Anotado en lista de espera.";
    default: {
      const ext = ctx.externas.find((e) => e.nombre === nombre);
      if (!ext) throw new Error(`herramienta desconocida: ${nombre}`);
      return ejecutarExterna(ctx, ext, input);
    }
  }
}

async function turnoDelContacto(ctx: Contexto, id: string): Promise<any> {
  const t = await q<any>(db().from("turnos").select("*").eq("id", id).eq("contacto_id", ctx.contacto.id).in("estado", ["pendiente_pago", "confirmado"]).maybeSingle());
  if (!t) throw new Error("ese turno no existe o no es de este cliente; usá mis_turnos");
  return t;
}

async function crearPedido(ctx: Contexto, input: any): Promise<string> {
  const emp = ctx.empresa.id;
  const items: { id: string; nombre: string; cantidad: number; precio: number; stock: number | null }[] = [];
  let total = 0;
  for (const it of input.items ?? []) {
    const cantidad = Math.max(1, Number(it.cantidad) || 1);
    const p = await q<any>(db().from("productos").select("*").eq("id", it.producto_id).eq("empresa_id", emp).maybeSingle());
    if (!p) throw new Error(`producto ${it.producto_id} inexistente`);
    if (!p.disponible || (p.stock != null && p.stock < cantidad)) throw new Error(`${p.nombre} no está disponible en esa cantidad`);
    if (p.precio == null) throw new Error(`${p.nombre} no tiene precio`);
    total += Number(p.precio) * cantidad;
    items.push({ id: p.id, nombre: p.nombre, cantidad, precio: Number(p.precio), stock: p.stock });
  }
  if (!items.length) throw new Error("el pedido no tiene productos");
  const pedido = await q<any>(
    db()
      .from("pedidos")
      .insert({
        empresa_id: emp,
        contacto_id: ctx.contacto.id,
        conversacion_id: ctx.conv.id,
        entrega: input.entrega === "envio" ? "envio" : "retiro",
        direccion: input.direccion ?? null,
        notas: input.notas ?? null,
        total,
        moneda: ctx.empresa.moneda,
      })
      .select()
      .single(),
  );
  await q(db().from("pedido_items").insert(items.map((i) => ({ pedido_id: pedido.id, producto_id: i.id, nombre: i.nombre, cantidad: i.cantidad, precio_unitario: i.precio }))));
  for (const i of items) if (i.stock != null) await q(db().from("productos").update({ stock: i.stock - i.cantidad }).eq("id", i.id));
  await evento(emp, "pedido.creado", { pedido, items: items.map((i) => ({ nombre: i.nombre, cantidad: i.cantidad })) });
  await equipo(ctx.empresa, "Pedido nuevo", `#${pedido.numero} de ${nombreVisible(ctx.contacto)} — ${dinero(total, ctx.empresa.moneda)}`, `/e/${emp}/pedidos`);
  let r = `Pedido #${pedido.numero} registrado. Total: ${dinero(total, ctx.empresa.moneda)}.`;
  if (input.pagar_online) {
    const { crearCobro } = await import("../externos/mercadopago");
    const link = await crearCobro(ctx.empresa, ctx.contacto.id, `Pedido #${pedido.numero} — ${ctx.empresa.nombre}`, total, "pedido", pedido.id);
    r += link ? ` Link de pago para pasarle al cliente: ${link}` : " (El pago online no está configurado: el pago se coordina al entregar.)";
  }
  return r;
}

async function ejecutarExterna(ctx: Contexto, ext: Externa, input: any): Promise<string> {
  const token = ext.secretoId ? await leerSecreto(ext.secretoId) : null;
  if (ext.tipo === "mcp") return mcp.llamar(ext.url, token, ext.herramienta, input ?? {});
  const headers: Record<string, string> = { ...ext.headers };
  if (token) headers.authorization = `Bearer ${token}`;
  let url = ext.url;
  let body: string | undefined;
  if (ext.metodo === "GET") {
    const u = new URL(ext.url);
    for (const [k, v] of Object.entries(input ?? {})) u.searchParams.set(k, typeof v === "string" ? v : JSON.stringify(v));
    url = u.toString();
  } else {
    headers["content-type"] = "application/json";
    body = JSON.stringify(
      ext.metodo === "POST"
        ? { parametros: input, contacto: { id: ctx.contacto.id, nombre: ctx.contacto.nombre, telefono: ctx.contacto.telefono, canal: ctx.contacto.canal_tipo } }
        : input,
    );
  }
  const r = await fetch(url, { method: ext.metodo, headers, body, signal: AbortSignal.timeout(20_000) });
  const texto = (await r.text()).slice(0, 6000);
  if (!r.ok) throw new Error(`la API respondió ${r.status}: ${texto}`);
  return texto;
}
