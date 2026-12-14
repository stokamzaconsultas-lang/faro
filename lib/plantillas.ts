// Plantillas de bot por rubro.
import "server-only";
import { db, q } from "./db";

export const PLANTILLAS: [string, string][] = [
  ["general", "General"],
  ["gastronomia", "Gastronomía"],
  ["salud", "Salud, estética y turnos"],
  ["inmobiliaria", "Inmobiliaria y servicios profesionales"],
  ["comercio", "Comercio y e-commerce"],
  ["b2b", "B2B / industrial"],
];

export function plantilla(rubro: string, empresa: string): Record<string, any> {
  const herramientas: Record<string, any> = {
    derivar: true,
    leads: { activo: true, campos: ["nombre", "teléfono o email", "qué necesita"] },
    agenda: false,
    pedidos: false,
    catalogo: false,
    ubicacion: false,
    comentarios: { activo: false, responder_publico: false, palabras: ["INFO", "PRECIO"], mensaje_dm: "" },
  };
  const def: Record<string, [string, string[], { cliente: string; bot: string }[], string, Record<string, boolean>]> = {
    gastronomia: [
      "Ayudás con el menú, horarios, reservas de mesa, delivery y pedidos. Si el cliente quiere pedir, mostrale opciones del catálogo y armá el pedido. Para reservas, pedí día, hora, cantidad de personas y nombre.",
      ["reclamos por pedidos", "alergias graves"],
      [{ cliente: "¿Tienen opciones sin TACC?", bot: "¡Sí! Tenemos varias opciones sin TACC 🙌 ¿Querés que te pase cuáles?" }],
      "Dirección:\nHorarios:\nDelivery (zonas y costo):\nMedios de pago:\nMenú destacado:",
      { pedidos: true, catalogo: true, ubicacion: true },
    ],
    salud: [
      "Tu objetivo principal es agendar turnos. Consultá disponibilidad con las herramientas y ofrecé pocas opciones. No des diagnósticos ni indicaciones médicas: ante consultas clínicas, derivá a una persona.",
      ["consultas médicas o diagnósticos", "urgencias", "reclamos"],
      [{ cliente: "Quiero un turno para la semana que viene", bot: "¡Dale! ¿Para qué servicio sería?" }],
      "Servicios:\nProfesionales:\nDirección:\nObras sociales / prepagas:\nPolítica de cancelación:",
      { agenda: true, ubicacion: true },
    ],
    inmobiliaria: [
      "Calificás a los interesados: qué buscan (compra/alquiler), zona, presupuesto, ambientes y cuándo. Guardá el lead y ofrecé coordinar una visita o una llamada con un asesor.",
      ["negociación de precio", "temas legales o contractuales"],
      [{ cliente: "Busco depto para alquilar", bot: "¡Genial! ¿En qué zona estás buscando y para cuándo lo necesitarías?" }],
      "Zonas en las que trabajamos:\nRequisitos para alquilar:\nHonorarios:\nHorario de visitas:",
      { agenda: true },
    ],
    comercio: [
      "Ayudás a encontrar productos, informar precios y stock (siempre consultando el catálogo), y armar pedidos. Informá formas de pago y envío.",
      ["devoluciones y garantías", "reclamos por envíos"],
      [{ cliente: "¿Tienen stock de la remera negra en M?", bot: "¡Dejame fijarme! 👀" }],
      "Envíos (zonas, costos y tiempos):\nMedios de pago:\nCambios y devoluciones:\nDirección / retiro:",
      { pedidos: true, catalogo: true },
    ],
    b2b: [
      "Atendés consultas de empresas. Entendé la necesidad (empresa, rubro, tamaño del proyecto, plazos, ubicación) y calificá el lead. Ofrecé coordinar una reunión con el equipo comercial. No des presupuestos cerrados: eso lo hace el equipo.",
      ["presupuestos y precios finales", "condiciones contractuales"],
      [{ cliente: "Necesito automatizar mi depósito", bot: "¡Buenísimo! Para orientarte mejor: ¿qué tipo de mercadería manejan y de cuántos m² es el depósito aproximadamente?" }],
      "Qué hacemos:\nSoluciones / productos:\nZonas donde trabajamos:\nCasos de éxito:",
      {},
    ],
  };
  const [instrucciones, temas_sensibles, ejemplos, info_negocio, extra] = def[rubro] ?? [
    "Respondé consultas sobre el negocio y ayudá al cliente a resolver lo que necesita.",
    ["reclamos"],
    [],
    "Qué hacemos:\nHorarios:\nDirección:\nMedios de pago:",
    {},
  ];
  return {
    plantilla: rubro,
    mensaje_bienvenida: `¡Hola! 👋 Soy el asistente virtual de ${empresa}. ¿En qué te puedo ayudar?`,
    herramientas: { ...herramientas, ...extra },
    instrucciones,
    temas_sensibles,
    ejemplos,
    info_negocio,
  };
}

export async function crearDesdePlantilla(empresaId: string, empresaNombre: string, rubro: string, nombre?: string): Promise<string> {
  const b = await q<{ id: string }>(
    db()
      .from("bots")
      .insert({ ...plantilla(rubro, empresaNombre), empresa_id: empresaId, nombre: nombre || `Bot de ${empresaNombre}` })
      .select("id")
      .single(),
  );
  return b.id;
}
