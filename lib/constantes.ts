// Listas compartidas por páginas y acciones.

export const ESTADOS_PEDIDO: [string, string][] = [
  ["nuevo", "Nuevo"],
  ["confirmado", "Confirmado"],
  ["preparando", "Preparando"],
  ["enviado", "En camino"],
  ["entregado", "Entregado"],
  ["cancelado", "Cancelado"],
];

export const USOS_PLANTILLA: [string, string][] = [
  ["", "—"],
  ["recordatorio", "Recordatorio de turno (nombre, servicio, fecha, hora)"],
  ["lista_espera", "Turno liberado (fecha, hora)"],
  ["seguimiento", "Seguimiento de lead (nombre)"],
  ["encuesta", "Encuesta (empresa)"],
  ["pago", "Pago recibido"],
  ["pedido", "Estado del pedido"],
  ["aviso_encargado", "Aviso al encargado (título, detalle)"],
  ["campana", "Campañas"],
];

export const EVENTOS_WEBHOOK: [string, string][] = [
  ["lead.creado", "Lead nuevo"],
  ["turno.creado", "Turno reservado"],
  ["pedido.creado", "Pedido nuevo"],
  ["pago.aprobado", "Pago aprobado"],
  ["conversacion.derivada", "Chat derivado a una persona"],
];
