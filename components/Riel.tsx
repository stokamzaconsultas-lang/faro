"use client";
// Riel lateral de vidrio (estética Kinora): navegación por empresa, con un tono por sección.
import {
  BarChart3,
  Bot,
  Building2,
  CalendarDays,
  CircleDollarSign,
  GraduationCap,
  Inbox,
  LayoutGrid,
  LogOut,
  Megaphone,
  Menu,
  Package,
  Plug,
  RadioTower,
  Settings,
  ShoppingBag,
  Star,
} from "lucide-react";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useEffect } from "react";
import { salir } from "@/app/login/acciones";
import { Faro } from "./Faro";

const MENU = [
  { grupo: "Atención", items: [
    { ruta: "", texto: "Inicio", icono: LayoutGrid, tono: "#6466f1" },
    { ruta: "/bandeja", texto: "Bandeja", icono: Inbox, tono: "#0ea5e9" },
    { ruta: "/leads", texto: "Leads", icono: Star, tono: "#f59e0b" },
    { ruta: "/agenda", texto: "Agenda", icono: CalendarDays, tono: "#10b981" },
    { ruta: "/pedidos", texto: "Pedidos", icono: ShoppingBag, tono: "#ec4899" },
  ] },
  { grupo: "Configuración", admin: true, items: [
    { ruta: "/bots", texto: "Bots", icono: Bot, tono: "#8b5cf6" },
    { ruta: "/aprendizaje", texto: "Aprendizaje", icono: GraduationCap, tono: "#14b8a6" },
    { ruta: "/catalogo", texto: "Catálogo", icono: Package, tono: "#f97316" },
    { ruta: "/campanas", texto: "Campañas", icono: Megaphone, tono: "#e11d48" },
    { ruta: "/canales", texto: "Canales", icono: RadioTower, tono: "#22c55e" },
    { ruta: "/integraciones", texto: "Integraciones", icono: Plug, tono: "#6366f1" },
    { ruta: "/ajustes", texto: "Empresa y equipo", icono: Settings, tono: "#64748b" },
  ] },
];

export function Riel({
  empresa,
  empresas,
  esAdmin,
  esSuperadmin,
  usuario,
  esperando = 0,
}: {
  empresa: string | null;
  empresas: { id: string; nombre: string }[];
  esAdmin: boolean;
  esSuperadmin: boolean;
  usuario: { nombre: string; email: string };
  esperando?: number;
}) {
  const ruta = usePathname();
  const router = useRouter();
  useEffect(() => document.body.classList.remove("menu-abierto"), [ruta]);
  const base = empresa ? `/e/${empresa}` : "";
  const activo = (r: string) => (r === "" ? ruta === base : ruta.startsWith(base + r));

  return (
    <>
      <aside className="riel">
        <Link href="/" className="marca">
          <span className="marca-ico"><Faro tamano={24} /></span>
          <span className="marca-texto">
            <b>Faro</b>
            <small>Atención con IA</small>
          </span>
        </Link>
        {empresas.length > 1 && (
          <select className="selector-empresa" aria-label="Empresa" value={empresa ?? ""} onChange={(e) => router.push(`/e/${e.target.value}`)}>
            {!empresa && <option value="">Elegí una empresa</option>}
            {empresas.map((e) => (
              <option key={e.id} value={e.id}>{e.nombre}</option>
            ))}
          </select>
        )}
        {empresa &&
          MENU.filter((g) => !g.admin || esAdmin).map((g) => (
            <nav key={g.grupo}>
              <div className="grupo-titulo">{g.grupo}</div>
              {g.items.map((it) => (
                <Link key={it.ruta} href={base + it.ruta} className={`item${activo(it.ruta) ? " activo" : ""}`} style={{ "--tono": it.tono } as React.CSSProperties}>
                  <it.icono />
                  {it.texto}
                  {it.ruta === "/bandeja" && esperando > 0 && <span className="cuenta">{esperando}</span>}
                </Link>
              ))}
            </nav>
          ))}
        {esSuperadmin && (
          <nav>
            <div className="grupo-titulo">Superadmin</div>
            <Link href="/admin/empresas" className={`item${ruta.startsWith("/admin/empresas") ? " activo" : ""}`} style={{ "--tono": "#0f766e" } as React.CSSProperties}>
              <Building2 /> Empresas
            </Link>
            <Link href="/admin/costos" className={`item${ruta.startsWith("/admin/costos") ? " activo" : ""}`} style={{ "--tono": "#b45309" } as React.CSSProperties}>
              <CircleDollarSign /> Costos
            </Link>
          </nav>
        )}
        <div className="riel-pie">
          <Link href="/cuenta" className="cuenta-fila">
            <span className="avatar">{(usuario.nombre || usuario.email || "?").charAt(0).toUpperCase()}</span>
            <span>
              <b style={{ fontSize: 14 }}>{usuario.nombre || "Mi cuenta"}</b>
              <small>{usuario.email}</small>
            </span>
          </Link>
          <form action={salir}>
            <button className="item">
              <LogOut style={{ color: "var(--tinta-suave)" }} /> Salir
            </button>
          </form>
        </div>
      </aside>
      <div className="velo" onClick={() => document.body.classList.remove("menu-abierto")} />
    </>
  );
}

export function BarraMovil({ titulo }: { titulo: string }) {
  return (
    <div className="barra-movil">
      <button className="btn icono fantasma" aria-label="Menú" onClick={() => document.body.classList.add("menu-abierto")}>
        <Menu />
      </button>
      <span className="marca-ico" style={{ width: 32, height: 32, borderRadius: 11 }}><Faro tamano={20} /></span>
      <b style={{ fontSize: 15, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{titulo}</b>
      <BarChart3 style={{ display: "none" }} />
    </div>
  );
}
