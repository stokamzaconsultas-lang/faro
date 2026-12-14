// Rutas de las ilustraciones generadas (public/img).

export const VACIO = {
  bandeja: "/img/vacios/bandeja.jpg",
  leads: "/img/vacios/leads.jpg",
  agenda: "/img/vacios/agenda.jpg",
  pedidos: "/img/vacios/pedidos.jpg",
  catalogo: "/img/vacios/catalogo.jpg",
  campanas: "/img/vacios/campanas.jpg",
  canales: "/img/vacios/canales.jpg",
  aprendizaje: "/img/vacios/aprendizaje.jpg",
  avisos: "/img/vacios/avisos.jpg",
  bots: "/img/vacios/bots.jpg",
} as const;

export const portadaPlantilla = (rubro: string) =>
  `/img/plantillas/${["gastronomia", "salud", "inmobiliaria", "comercio", "b2b"].includes(rubro) ? rubro : "general"}.jpg`;

/** Avatar estable para un bot (según su id). */
export function avatarBot(id: string): string {
  let h = 0;
  for (const c of id) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return `/img/avatares/${(h % 4) + 1}.jpg`;
}
