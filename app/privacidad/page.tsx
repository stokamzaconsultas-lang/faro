import { Legal } from "@/components/Legal";

export const metadata = { title: "Política de privacidad" };

export default function Privacidad() {
  return (
    <Legal titulo="Política de privacidad de Faro">
      <p>
        Faro es una plataforma{process.env.OPERADOR_NOMBRE ? ` operada por ${process.env.OPERADOR_NOMBRE}` : ""} que permite a empresas atender a sus clientes por WhatsApp, Instagram y Messenger con
        un asistente virtual y su equipo humano.
        {process.env.OPERADOR_EMAIL && <> Contacto: <a href={`mailto:${process.env.OPERADOR_EMAIL}`}>{process.env.OPERADOR_EMAIL}</a>.</>}
      </p>
      <h2>Qué datos tratamos</h2>
      <ul>
        <li>Datos de contacto que la plataforma de mensajería comparte: nombre de perfil, número de teléfono o identificador de usuario.</li>
        <li>El contenido de los mensajes, audios, imágenes y archivos que nos enviás.</li>
        <li>Datos que nos das durante la conversación (por ejemplo, email o preferencias) para atender tu consulta, reservar turnos o tomar pedidos.</li>
      </ul>
      <h2>Para qué los usamos</h2>
      <p>Únicamente para responder tus consultas en nombre de la empresa con la que te comunicás, gestionar turnos, pedidos y pagos, y mejorar la calidad de la atención. No vendemos tus datos ni los usamos para publicidad de terceros.</p>
      <h2>Proveedores</h2>
      <p>Usamos proveedores que procesan datos en nuestro nombre: Meta (mensajería), Anthropic (respuestas con IA), Groq (transcripción de audios), Supabase (base de datos) y Vercel (alojamiento). Solo reciben lo necesario para prestar el servicio.</p>
      <h2>Conservación</h2>
      <p>Guardamos las conversaciones mientras la empresa lo necesite para atenderte; cada empresa puede configurar un plazo de borrado automático.</p>
      <h2>Tus derechos</h2>
      <p>Podés pedir acceso, corrección o eliminación de tus datos en cualquier momento (ver <a href="/eliminacion-datos">eliminación de datos</a>). En Argentina, la Agencia de Acceso a la Información Pública es el órgano de control de la Ley 25.326.</p>
    </Legal>
  );
}
