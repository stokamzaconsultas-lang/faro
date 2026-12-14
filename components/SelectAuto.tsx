"use client";
// Select que envía su formulario al cambiar.
export function SelectAuto({ name, defaultValue, opciones, style }: { name: string; defaultValue?: string; opciones: [string, string][]; style?: React.CSSProperties }) {
  return (
    <select name={name} defaultValue={defaultValue} style={{ width: "auto", ...style }} onChange={(e) => e.currentTarget.form?.requestSubmit()}>
      {opciones.map(([v, t]) => (
        <option key={v} value={v}>{t}</option>
      ))}
    </select>
  );
}
