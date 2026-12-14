import { Bot, CalendarCheck, MessagesSquare } from "lucide-react";
import type { Metadata } from "next";
import { Formulario } from "@/components/Formulario";
import { Faro } from "@/components/Faro";
import { entrar } from "./acciones";

export const metadata: Metadata = { title: "Ingresar" };

export default async function Login({ searchParams }: { searchParams: Promise<{ volver?: string }> }) {
  const { volver = "/" } = await searchParams;
  return (
    <main className="login">
      <section className="login-lado con-foto" style={{ backgroundImage: "linear-gradient(150deg, rgb(100 102 241 / .55), rgb(67 56 202 / .35)), url(/login.jpg)" }}>
        <div className="pildora-vidrio">
          <span className="marca-ico"><Faro tamano={20} /></span>
          Faro
        </div>
        <div>
          <h2 className="login-titular">Tu negocio responde siempre.</h2>
          <div className="login-lista">
            <div><span><MessagesSquare /></span> WhatsApp, Instagram y Messenger en una bandeja</div>
            <div><span><Bot /></span> Un asistente con la voz de tu marca, 24/7</div>
            <div><span><CalendarCheck /></span> Turnos, pedidos y leads sin perder ninguno</div>
          </div>
        </div>
      </section>
      <section className="login-form">
        <Formulario accion={entrar} className="login-caja">
          <span className="marca-ico" style={{ width: 52, height: 52, borderRadius: 18 }}><Faro tamano={32} /></span>
          <div>
            <h1>Bienvenido</h1>
            <p className="suave" style={{ margin: 0 }}>Ingresá al panel de tu empresa.</p>
          </div>
          <input type="hidden" name="volver" value={volver} />
          <label>
            Email
            <input type="email" name="email" required autoComplete="username" autoFocus placeholder="vos@empresa.com" />
          </label>
          <label>
            Contraseña
            <input type="password" name="clave" required autoComplete="current-password" placeholder="••••••••" />
          </label>
          <button className="btn primario ancho">Ingresar</button>
        </Formulario>
      </section>
    </main>
  );
}
