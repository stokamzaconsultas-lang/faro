"use server";
import { supabaseServidor } from "@/lib/auth";
import { type Resultado, intentar, mal, ok, texto } from "@/lib/acciones";

export async function cambiarClave(_p: Resultado | null, f: FormData): Promise<Resultado> {
  return intentar(async () => {
    const clave = texto(f, "clave");
    if (clave.length < 8) return mal("La contraseña tiene que tener al menos 8 caracteres.");
    const sb = await supabaseServidor();
    const { error } = await sb.auth.updateUser({ password: clave });
    if (error) return mal(`No se pudo cambiar: ${error.message}`);
    return ok("Contraseña actualizada.");
  });
}
