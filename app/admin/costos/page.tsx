import { CircleDollarSign, Wallet } from "lucide-react";
import Link from "next/link";
import { Cabecera, Kpi } from "@/components/ui";
import { exigirSuperadmin } from "@/lib/auth";
import { db, q } from "@/lib/db";

export const metadata = { title: "Costos" };

export default async function Costos({ searchParams }: { searchParams: Promise<{ dias?: string }> }) {
  await exigirSuperadmin();
  const dias = Math.min(Math.max(Number((await searchParams).dias ?? 30) || 30, 1), 365);
  const desde = new Date(Date.now() - dias * 86_400_000).toISOString();
  const [empresas, usos] = await Promise.all([
    q<{ id: string; nombre: string }[]>(db().from("empresas").select("id,nombre").order("nombre")),
    q<any[]>(db().from("uso").select("empresa_id,proveedor,costo_usd").gte("creado", desde).limit(100000)),
  ]);
  const filas = empresas
    .map((e) => {
      const t = { ia: 0, voz: 0, otros: 0 };
      for (const u of usos.filter((x) => x.empresa_id === e.id)) {
        const c = Number(u.costo_usd);
        if (u.proveedor === "anthropic") t.ia += c;
        else if (u.proveedor === "groq") t.voz += c;
        else t.otros += c;
      }
      return { nombre: e.nombre, ...t, total: t.ia + t.voz + t.otros };
    })
    .sort((a, b) => b.total - a.total);
  const total = filas.reduce((s, f) => s + f.total, 0);
  const usd = (n: number, d = 3) => `US$ ${n.toFixed(d)}`;
  return (
    <>
      <Cabecera icono={CircleDollarSign} titulo="Costos por empresa" sub="Lo que consume cada empresa en IA, transcripción y voz." tono="#b45309">
        <div className="pestanas" style={{ margin: 0 }}>
          {[7, 30, 90].map((d) => <Link key={d} href={`/admin/costos?dias=${d}`} className={d === dias ? "activa" : ""}>{d} días</Link>)}
        </div>
      </Cabecera>
      <div className="kpis"><Kpi icono={Wallet} valor={usd(total, 2)} etiqueta="Total del período" tono="#b45309" /></div>
      <div className="tabla">
        <table>
          <thead><tr><th>Empresa</th><th>Claude</th><th>Transcripción</th><th>Voz y otros</th><th>Total</th></tr></thead>
          <tbody>
            {filas.map((f) => (
              <tr key={f.nombre}><td>{f.nombre}</td><td>{usd(f.ia)}</td><td>{usd(f.voz)}</td><td>{usd(f.otros)}</td><td><b>{usd(f.total, 2)}</b></td></tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="suave" style={{ marginTop: 12 }}>No incluye lo que Meta cobra por plantillas (se ve en el Administrador de WhatsApp) ni Vercel/Supabase.</p>
    </>
  );
}
