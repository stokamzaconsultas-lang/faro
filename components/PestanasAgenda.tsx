import Link from "next/link";

export function PestanasAgenda({ eid, activa }: { eid: string; activa: string }) {
  return (
    <div className="pestanas">
      <Link href={`/e/${eid}/agenda`} className={activa === "turnos" ? "activa" : ""}>Turnos</Link>
      <Link href={`/e/${eid}/agenda/config`} className={activa === "config" ? "activa" : ""}>Servicios y profesionales</Link>
    </div>
  );
}
