// Sesiones del panel con Supabase Auth (cookies) y permisos por empresa.
import "server-only";
import { createServerClient } from "@supabase/ssr";
import { cookies } from "next/headers";
import { redirect } from "next/navigation";
import { cache } from "react";
import { config } from "./config";
import { db, q } from "./db";

export async function supabaseServidor() {
  const almacen = await cookies();
  return createServerClient(config.supabaseUrl, config.supabasePublishableKey, {
    cookies: {
      getAll: () => almacen.getAll(),
      setAll: (lista) => {
        try {
          for (const { name, value, options } of lista) almacen.set(name, value, options);
        } catch {
          // En Server Components no se pueden escribir cookies; el proxy las refresca.
        }
      },
    },
  });
}

export interface Membresia {
  empresa: { id: string; nombre: string };
  rol: "admin" | "agente" | "lectura";
}

export interface Sesion {
  usuarioId: string;
  email: string;
  nombre: string;
  esSuperadmin: boolean;
  membresias: Membresia[];
}

/** Sesión actual (una vez por request). `null` si no hay usuario. */
export const sesionActual = cache(async (): Promise<Sesion | null> => {
  const sb = await supabaseServidor();
  const {
    data: { user },
  } = await sb.auth.getUser();
  if (!user) return null;
  const perfil = await q<any>(db().from("perfiles").select("id,email,nombre,es_superadmin").eq("id", user.id).maybeSingle());
  if (!perfil) return null;
  let membresias: Membresia[];
  if (perfil.es_superadmin) {
    const empresas = await q<{ id: string; nombre: string }[]>(db().from("empresas").select("id,nombre").order("nombre"));
    membresias = empresas.map((empresa) => ({ empresa, rol: "admin" }));
  } else {
    const filas = await q<any[]>(db().from("membresias").select("rol,empresas(id,nombre,activa)").eq("usuario_id", user.id));
    membresias = filas.filter((f) => f.empresas?.activa).map((f) => ({ empresa: { id: f.empresas.id, nombre: f.empresas.nombre }, rol: f.rol }));
  }
  return { usuarioId: user.id, email: perfil.email ?? user.email ?? "", nombre: perfil.nombre ?? "", esSuperadmin: perfil.es_superadmin, membresias };
});

export async function exigirSesion(): Promise<Sesion> {
  const s = await sesionActual();
  if (!s) redirect("/login");
  return s;
}

export function rolEn(s: Sesion, empresa: string): Membresia["rol"] | null {
  if (s.esSuperadmin) return "admin";
  return s.membresias.find((m) => m.empresa.id === empresa)?.rol ?? null;
}

export const puedeVer = (s: Sesion, e: string) => rolEn(s, e) !== null;
/** Admin o agente: atender chats, leads, turnos y pedidos. */
export const puedeOperar = (s: Sesion, e: string) => ["admin", "agente"].includes(rolEn(s, e) ?? "");
export const puedeAdministrar = (s: Sesion, e: string) => rolEn(s, e) === "admin";

export class Prohibido extends Error {
  constructor() {
    super("No tenés permiso para esto.");
  }
}

type Nivel = "ver" | "operar" | "admin";

/** Exige sesión y permiso sobre la empresa. Para páginas y acciones. */
export async function exigir(empresa: string, nivel: Nivel): Promise<Sesion> {
  const s = await exigirSesion();
  const ok = nivel === "ver" ? puedeVer(s, empresa) : nivel === "operar" ? puedeOperar(s, empresa) : puedeAdministrar(s, empresa);
  if (!ok) throw new Prohibido();
  return s;
}

export async function exigirSuperadmin(): Promise<Sesion> {
  const s = await exigirSesion();
  if (!s.esSuperadmin) throw new Prohibido();
  return s;
}

/** Registra una acción en la auditoría (sin frenar la operación si falla). */
export async function auditar(s: Sesion, empresa: string | null, accion: string, entidad: string, entidadId: string, datos: object = {}): Promise<void> {
  const { error } = await db().from("auditoria").insert({ empresa_id: empresa, usuario_id: s.usuarioId, accion, entidad, entidad_id: entidadId, datos });
  if (error) console.error("[auditoría]", error.message);
}

// ---------- Administración de usuarios (secret key) ----------

export async function crearUsuario(email: string, clave: string, nombre: string): Promise<string> {
  const { data, error } = await db().auth.admin.createUser({ email, password: clave, email_confirm: true, user_metadata: { nombre } });
  if (error || !data.user) throw new Error(`no se pudo crear el usuario: ${error?.message}`);
  return data.user.id;
}

export async function resetearClave(usuarioId: string, clave: string): Promise<void> {
  const { error } = await db().auth.admin.updateUserById(usuarioId, { password: clave });
  if (error) throw new Error(`no se pudo resetear: ${error.message}`);
}

export function claveAleatoria(): string {
  const c = "abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
  const bytes = crypto.getRandomValues(new Uint8Array(12));
  return Array.from(bytes, (b) => c[b % c.length]).join("");
}
