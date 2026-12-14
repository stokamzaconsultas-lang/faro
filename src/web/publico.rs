//! Páginas públicas que exige Meta: privacidad, términos y eliminación de datos.

use axum::Router;
use axum::routing::get;
use maud::{Markup, html};

use super::ui;
use crate::Estado;

pub fn rutas() -> Router<Estado> {
    Router::new()
        .route("/privacidad", get(privacidad))
        .route("/terminos", get(terminos))
        .route("/eliminacion-datos", get(eliminacion))
}

fn legal(titulo: &str, cuerpo: Markup) -> Markup {
    ui::documento(titulo, html! { main class="legal" { h1 { (titulo) } p class="suave" { "Última actualización: diciembre de 2026" } (cuerpo) } })
}

async fn privacidad() -> Markup {
    legal(
        "Política de privacidad de Faro",
        html! {
            p { "Faro es una plataforma operada por Stoka que permite a empresas atender a sus clientes por WhatsApp, Instagram y Messenger con un asistente virtual y su equipo humano." }
            h2 { "Qué datos tratamos" }
            ul {
                li { "Datos de contacto que la plataforma de mensajería comparte: nombre de perfil, número de teléfono o identificador de usuario." }
                li { "El contenido de los mensajes, audios, imágenes y archivos que nos enviás." }
                li { "Datos que nos das durante la conversación (por ejemplo, email o preferencias) para atender tu consulta, reservar turnos o tomar pedidos." }
            }
            h2 { "Para qué los usamos" }
            p { "Únicamente para responder tus consultas en nombre de la empresa con la que te comunicás, gestionar turnos, pedidos y pagos, y mejorar la calidad de la atención. No vendemos tus datos ni los usamos para publicidad de terceros." }
            h2 { "Proveedores" }
            p { "Para operar usamos proveedores que procesan datos en nuestro nombre: Meta (mensajería), Anthropic (generación de respuestas con IA), Groq (transcripción de audios), Supabase (base de datos) y Vercel (alojamiento). Solo reciben lo necesario para prestar el servicio." }
            h2 { "Conservación" }
            p { "Guardamos las conversaciones mientras la empresa lo necesite para atenderte; cada empresa puede configurar un plazo de borrado automático." }
            h2 { "Tus derechos" }
            p { "Podés pedir acceso, corrección o eliminación de tus datos en cualquier momento (ver " a href="/eliminacion-datos" { "eliminación de datos" } "). En Argentina, la Agencia de Acceso a la Información Pública es el órgano de control de la Ley 25.326." }
        },
    )
}

async fn terminos() -> Markup {
    legal(
        "Términos de servicio de Faro",
        html! {
            p { "Al escribir a una empresa que usa Faro, aceptás que tus mensajes sean respondidos por un asistente virtual y por personas del equipo de esa empresa." }
            h2 { "Asistente virtual" }
            p { "Las respuestas automáticas se generan con inteligencia artificial a partir de la información que provee la empresa. Pueden contener errores: ante cualquier duda importante, pedí hablar con una persona." }
            h2 { "Uso aceptable" }
            p { "No uses el canal para enviar contenido ilegal, abusivo o spam. Podemos bloquear contactos que lo hagan." }
            h2 { "Mensajes promocionales" }
            p { "Si recibís promociones, podés darte de baja respondiendo BAJA." }
            h2 { "Responsabilidad" }
            p { "Cada empresa es responsable de la información, precios y servicios que ofrece a través de Faro." }
        },
    )
}

async fn eliminacion() -> Markup {
    legal(
        "Eliminación de datos",
        html! {
            p { "Podés pedir que eliminemos todos los datos asociados a tu número o usuario:" }
            ol {
                li { "Escribí \"BORRAR MIS DATOS\" en el mismo chat de WhatsApp o Instagram de la empresa, o" }
                li { "Mandá un email a la empresa con la que hablaste indicando tu número o usuario." }
            }
            p { "Eliminamos tus conversaciones, ficha de contacto, leads, turnos y pedidos asociados dentro de los 30 días. Algunos datos pueden conservarse si la ley lo exige (por ejemplo, comprobantes de pago)." }
        },
    )
}
