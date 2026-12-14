// Tipos de las tablas principales.

export type Json = any;

export interface Empresa {
  id: string;
  nombre: string;
  slug: string;
  pais: string;
  moneda: string;
  zona_horaria: string;
  activa: boolean;
  rubro: string;
  horario: Record<string, [string, string][]>;
  feriados: string[];
  retencion_meses: number | null;
  notificar_whatsapp: string | null;
  notificar_email: string | null;
  limite_mensajes_min: number;
}

export interface Bot {
  id: string;
  empresa_id: string;
  nombre: string;
  activo: boolean;
  plantilla: string;
  nombre_asistente: string;
  presentacion: string;
  revela_ia: boolean;
  estilo: { formalidad?: number; trato?: string; emojis?: string; largo?: string; venta?: number };
  idioma: string;
  info_negocio: string;
  instrucciones: string;
  reglas: string[];
  temas_sensibles: string[];
  ejemplos: { cliente: string; bot: string }[];
  mensaje_bienvenida: string;
  herramientas: Json;
  naturalidad: { agrupar_seg?: number; leido?: boolean; escribiendo?: boolean; partir?: boolean };
  derivacion: Json;
  audio: { responder_con_audio?: boolean; voz_id?: string | null };
  seguimiento: { activo?: boolean; horas?: number[]; mensaje?: string };
  encuesta: { activo?: boolean; link_resena?: string };
  modelo: string;
  esfuerzo: "low" | "medium" | "high";
  tope_mensual_usd: number | null;
  accion_tope: "modelo_barato" | "derivar";
  version: number;
  creado?: string;
}

export interface Canal {
  id: string;
  empresa_id: string;
  bot_id: string | null;
  tipo: "whatsapp" | "instagram" | "messenger" | string;
  nombre: string;
  id_externo: string;
  datos: Json;
  token_id: string | null;
  activo: boolean;
}

export interface Contacto {
  id: string;
  empresa_id: string;
  canal_tipo: string;
  id_externo: string;
  nombre: string | null;
  telefono: string | null;
  email: string | null;
  ficha: Record<string, string>;
  resumen: string;
  etiquetas: string[];
  bloqueado: boolean;
  baja_marketing: boolean;
  ultimo_mensaje: string | null;
}

export interface Conversacion {
  id: string;
  empresa_id: string;
  bot_id: string | null;
  canal_id: string | null;
  contacto_id: string;
  estado: "bot" | "humano" | "cerrada";
  asignado_a: string | null;
  motivo_derivacion: string | null;
  derivada_en: string | null;
  ultimo_humano: string | null;
  ultimo_cliente: string | null;
  ultimo_mensaje: string;
  resumen: string | null;
  sugerencia: string | null;
  tema: string | null;
  etiquetas: string[];
  no_leidos: number;
  es_prueba: boolean;
  creada: string;
}

export interface Mensaje {
  id: number;
  conversacion_id: string;
  empresa_id: string;
  direccion: "entrante" | "saliente";
  autor: "cliente" | "bot" | "humano" | "sistema";
  autor_id: string | null;
  tipo: string;
  texto: string | null;
  media: Json | null;
  datos: Json | null;
  meta_id: string | null;
  estado: string;
  error: string | null;
  calificacion: number | null;
  creado: string;
}

export function nombreVisible(c: Pick<Contacto, "nombre" | "telefono" | "id_externo">): string {
  return c.nombre || c.telefono || c.id_externo;
}

export function herramientaActiva(bot: Bot, nombre: string): boolean {
  const v = bot.herramientas?.[nombre];
  if (typeof v === "boolean") return v;
  if (v && typeof v === "object") return v.activo ?? true;
  return false;
}

export function derivaPor(bot: Bot, motivo: string): boolean {
  return Boolean(bot.derivacion?.[motivo]);
}

export function lista(v: unknown): string[] {
  return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string" && x.trim() !== "") : [];
}
