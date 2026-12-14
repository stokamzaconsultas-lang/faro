// Fechas en la zona horaria de cada empresa, con Intl (sin dependencias).

export const CLAVES_DIA = ["lun", "mar", "mie", "jue", "vie", "sab", "dom"] as const;
export const DIAS = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"] as const;

export interface Partes {
  anio: number;
  mes: number;
  dia: number;
  hora: number;
  minuto: number;
  /** 0 = lunes … 6 = domingo */
  diaSemana: number;
}

const formateadores = new Map<string, Intl.DateTimeFormat>();

function formateador(tz: string): Intl.DateTimeFormat {
  let f = formateadores.get(tz);
  if (!f) {
    f = new Intl.DateTimeFormat("en-US", {
      timeZone: tz,
      hourCycle: "h23",
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      weekday: "short",
    });
    formateadores.set(tz, f);
  }
  return f;
}

export function partes(fecha: Date, tz: string): Partes {
  const p = Object.fromEntries(formateador(tz).formatToParts(fecha).map((x) => [x.type, x.value]));
  const dias: Record<string, number> = { Mon: 0, Tue: 1, Wed: 2, Thu: 3, Fri: 4, Sat: 5, Sun: 6 };
  return {
    anio: Number(p.year),
    mes: Number(p.month),
    dia: Number(p.day),
    hora: Number(p.hour) % 24,
    minuto: Number(p.minute),
    diaSemana: dias[p.weekday] ?? 0,
  };
}

const dos = (n: number) => String(n).padStart(2, "0");

/** "YYYY-MM-DD" de una fecha en la zona dada. */
export function fechaLocal(fecha: Date, tz: string): string {
  const p = partes(fecha, tz);
  return `${p.anio}-${dos(p.mes)}-${dos(p.dia)}`;
}

/** "YYYY-MM-DD HH:MM" en la zona dada. */
export function fechaHoraLocal(fecha: Date, tz: string): string {
  const p = partes(fecha, tz);
  return `${p.anio}-${dos(p.mes)}-${dos(p.dia)} ${dos(p.hora)}:${dos(p.minuto)}`;
}

export function formato(fecha: Date, tz: string, tipo: "hora" | "dia" | "diaHora" | "completo"): string {
  const p = partes(fecha, tz);
  switch (tipo) {
    case "hora":
      return `${dos(p.hora)}:${dos(p.minuto)}`;
    case "dia":
      return `${dos(p.dia)}/${dos(p.mes)}`;
    case "diaHora":
      return `${dos(p.dia)}/${dos(p.mes)} ${dos(p.hora)}:${dos(p.minuto)}`;
    default:
      return `${dos(p.dia)}/${dos(p.mes)}/${p.anio} ${dos(p.hora)}:${dos(p.minuto)}`;
  }
}

/** Convierte una fecha y hora local de `tz` a un instante UTC. */
export function localAUtc(fecha: string, hora: string, tz: string): Date {
  const [a, m, d] = fecha.split("-").map(Number);
  const [h, mi] = hora.split(":").map(Number);
  const objetivo = Date.UTC(a, m - 1, d, h, mi);
  let t = objetivo;
  // Dos pasadas alcanzan para estabilizar el desfase (incluye cambios de horario).
  for (let i = 0; i < 2; i++) {
    const p = partes(new Date(t), tz);
    const visto = Date.UTC(p.anio, p.mes - 1, p.dia, p.hora, p.minuto);
    t += objetivo - visto;
  }
  return new Date(t);
}

/** Interpreta "YYYY-MM-DD HH:MM" (o con "T") como hora local de la empresa. */
export function parsearLocal(texto: string, tz: string): Date {
  const m = texto.trim().replace("T", " ").match(/^(\d{4}-\d{2}-\d{2})\s+(\d{1,2}:\d{2})/);
  if (!m) throw new Error("formato de fecha inválido, usá AAAA-MM-DD HH:MM");
  return localAUtc(m[1], m[2], tz);
}

export function sumarDias(fecha: string, dias: number): string {
  const [a, m, d] = fecha.split("-").map(Number);
  const t = new Date(Date.UTC(a, m - 1, d + dias));
  return `${t.getUTCFullYear()}-${dos(t.getUTCMonth() + 1)}-${dos(t.getUTCDate())}`;
}

/** Día de la semana (0 = lunes) de una fecha "YYYY-MM-DD". */
export function diaSemana(fecha: string): number {
  const [a, m, d] = fecha.split("-").map(Number);
  return (new Date(Date.UTC(a, m - 1, d)).getUTCDay() + 6) % 7;
}

export function minutos(hhmm: string): number | null {
  const m = hhmm.match(/^(\d{1,2}):(\d{2})$/);
  return m ? Number(m[1]) * 60 + Number(m[2]) : null;
}

export const HORA = 3600_000;
export const DIA = 24 * HORA;

/** "recién", "hace 5 min", "14:30", "ayer 14:30", "12/03 09:15". */
export function hace(iso: string | Date, tz: string): string {
  const t = typeof iso === "string" ? new Date(iso) : iso;
  const d = Date.now() - t.getTime();
  if (d < 60_000) return "recién";
  if (d < HORA) return `hace ${Math.floor(d / 60_000)} min`;
  const hoy = fechaLocal(new Date(), tz);
  const dia = fechaLocal(t, tz);
  if (dia === hoy) return formato(t, tz, "hora");
  if (sumarDias(hoy, -1) === dia) return `ayer ${formato(t, tz, "hora")}`;
  return formato(t, tz, "diaHora");
}
