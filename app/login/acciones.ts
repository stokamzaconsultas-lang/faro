"use server";
import { redirect } from "next/navigation";
import { supabaseServidor } from "@/lib/auth";
import { type Resultado, mal, texto } from "@/lib/acciones";

export async function entrar(_previo: Resultado | null, f: FormData): Promise<Resultado> {
  const sb = await supabaseServidor();
  const { error } = await sb.auth.signInWithPassword({ email: texto(f, "email"), password: texto(f, "clave") });
  if (error) return mal("Email o contraseña incorrectos.");
  const volver = texto(f, "volver");
  redirect(volver.startsWith("/") && !volver.startsWith("//") ? volver : "/");
}

export async function salir(): Promise<void> {
  const sb = await supabaseServidor();
  await sb.auth.signOut();
  redirect("/login");
}
