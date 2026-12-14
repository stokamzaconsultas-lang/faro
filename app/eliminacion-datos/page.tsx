import { Legal } from "@/components/Legal";

export const metadata = { title: "Eliminación de datos" };

export default function Eliminacion() {
  return (
    <Legal titulo="Eliminación de datos">
      <p>Podés pedir que eliminemos todos los datos asociados a tu número o usuario:</p>
      <ol>
        <li>Escribí “BORRAR MIS DATOS” en el mismo chat de WhatsApp o Instagram de la empresa, o</li>
        <li>Mandá un email a la empresa con la que hablaste indicando tu número o usuario.</li>
      </ol>
      <p>El pedido por chat se procesa en el momento: se eliminan tus conversaciones y tu ficha de contacto. Algunos datos pueden conservarse si la ley lo exige (por ejemplo, comprobantes de pago).</p>
    </Legal>
  );
}
