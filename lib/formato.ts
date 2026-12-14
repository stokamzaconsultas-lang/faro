// Formatos compartidos entre servidor y cliente.

export function dinero(monto: number | string, moneda: string): string {
  const n = Math.round(Number(monto) || 0);
  const s = Math.abs(n).toLocaleString("es-AR");
  return `${n < 0 ? "-" : ""}${moneda === "USD" ? "US$" : "$"} ${s}`;
}

export function slug(nombre: string): string {
  return nombre
    .toLowerCase()
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
}

export function lineas(t: string | null | undefined): string[] {
  return (t ?? "")
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
}
