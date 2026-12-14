import { Legal } from "@/components/Legal";

export const metadata = { title: "Términos de servicio" };

export default function Terminos() {
  return (
    <Legal titulo="Términos de servicio de Faro">
      <p>Al escribir a una empresa que usa Faro, aceptás que tus mensajes sean respondidos por un asistente virtual y por personas del equipo de esa empresa.</p>
      <h2>Asistente virtual</h2>
      <p>Las respuestas automáticas se generan con inteligencia artificial a partir de la información que provee la empresa. Pueden contener errores: ante cualquier duda importante, pedí hablar con una persona.</p>
      <h2>Uso aceptable</h2>
      <p>No uses el canal para enviar contenido ilegal, abusivo o spam. Podemos bloquear contactos que lo hagan.</p>
      <h2>Mensajes promocionales</h2>
      <p>Si recibís promociones, podés darte de baja respondiendo BAJA.</p>
      <h2>Responsabilidad</h2>
      <p>Cada empresa es responsable de la información, precios y servicios que ofrece a través de Faro.</p>
    </Legal>
  );
}
