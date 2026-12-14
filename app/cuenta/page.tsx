import { UserRound } from "lucide-react";
import { Formulario } from "@/components/Formulario";
import { Cabecera } from "@/components/ui";
import { exigirSesion } from "@/lib/auth";
import { cambiarClave } from "./acciones";

export const metadata = { title: "Mi cuenta" };

export default async function Cuenta() {
  const s = await exigirSesion();
  return (
    <>
      <Cabecera icono={UserRound} titulo="Mi cuenta" sub={`Ingresaste como ${s.email}.`} />
      <div className="tarjeta angosta">
        <h2>Cambiar contraseña</h2>
        <Formulario accion={cambiarClave} className="pila" limpiar>
          <label>Nueva contraseña<input type="password" name="clave" minLength={8} required autoComplete="new-password" /></label>
          <div><button className="btn primario">Cambiar contraseña</button></div>
        </Formulario>
      </div>
    </>
  );
}
