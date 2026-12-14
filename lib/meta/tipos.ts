// Formas normalizadas de lo que llega por los webhooks de Meta.

export interface Entrante {
  canalTipo: string;
  /** phone_number_id (WA), id de la cuenta de IG o de la página. */
  canalExterno: string;
  contactoExterno: string;
  nombre?: string | null;
  telefono?: string | null;
  metaId: string;
  tipo: string;
  texto?: string | null;
  media?: Record<string, any> | null;
  datos?: Record<string, any> | null;
  /** Mensaje enviado por el negocio desde la app oficial (no por Faro). */
  eco?: boolean;
}

export interface Comentario {
  canalExterno: string;
  comentarioId: string;
  autorId: string;
  autorUsuario: string | null;
  texto: string;
}

export interface EstadoMensaje {
  metaId: string;
  estado: string;
  error: string | null;
}

export interface Parseado {
  entrantes: Entrante[];
  comentarios: Comentario[];
  estados: EstadoMensaje[];
}
