// Tabla de horario semanal (dos franjas por día) para formularios. Campos "{prefijo}{dia}_a1" etc.
const DIAS: [string, string][] = [
  ["lun", "Lunes"],
  ["mar", "Martes"],
  ["mie", "Miércoles"],
  ["jue", "Jueves"],
  ["vie", "Viernes"],
  ["sab", "Sábado"],
  ["dom", "Domingo"],
];

export function Horario({ horario, prefijo = "" }: { horario: Record<string, [string, string][]> | null; prefijo?: string }) {
  return (
    <div className="tabla" style={{ boxShadow: "none" }}>
      <table>
        <thead>
          <tr><th>Día</th><th>Turno 1</th><th>Turno 2 (opcional)</th></tr>
        </thead>
        <tbody>
          {DIAS.map(([k, nombre]) => (
            <tr key={k}>
              <td style={{ verticalAlign: "middle" }}>{nombre}</td>
              {[0, 1].map((i) => (
                <td key={i}>
                  <div className="fila" style={{ flexWrap: "nowrap", gap: 6 }}>
                    <input type="time" name={`${prefijo}${k}_a${i + 1}`} defaultValue={horario?.[k]?.[i]?.[0] ?? ""} style={{ width: 120 }} />
                    <input type="time" name={`${prefijo}${k}_c${i + 1}`} defaultValue={horario?.[k]?.[i]?.[1] ?? ""} style={{ width: 120 }} />
                  </div>
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** Arma el JSON de horario desde los campos del formulario. */
export function horarioDesdeForm(f: FormData, prefijo = ""): Record<string, [string, string][]> {
  const h: Record<string, [string, string][]> = {};
  for (const [k] of DIAS) {
    h[k] = [];
    for (const i of [1, 2]) {
      const a = String(f.get(`${prefijo}${k}_a${i}`) ?? "");
      const c = String(f.get(`${prefijo}${k}_c${i}`) ?? "");
      if (a && c && a < c) h[k].push([a, c]);
    }
  }
  return h;
}
