# Trámites de Meta — Faro

Checklist en orden. Marcá cada paso con `[x]` a medida que lo hagas.

> **Nunca pegues tokens ni contraseñas en el chat.** Los cargamos en un archivo `.env` local.
> Lo que sí me podés pasar: IDs (App ID, WABA ID, Phone number ID, ID de la cuenta de Instagram).

---

## Fase A — Hoy (lo que más tarda)

### [ ] A1. Preparar tu cuenta de Facebook
- Usá tu cuenta personal de Facebook (Meta exige una persona real como administradora).
- Activá la **autenticación en dos pasos**: Configuración → Centro de cuentas → Contraseña y seguridad. Sin esto, Meta bloquea varias acciones del portfolio.

### [ ] A2. Crear el portfolio comercial de la empresa que opera Faro
1. Entrá a **business.facebook.com** → *Crear portfolio comercial*.
2. Nombre: el de tu empresa, **igual que figura en ARCA** (razón social).
3. Usá un email de la empresa (idealmente con el dominio propio, ayuda en la verificación).

### [ ] A3. Completar los datos del negocio
En **Configuración del negocio → Información del negocio**:
- Razón social exacta, dirección legal, teléfono, **sitio web de la empresa**, CUIT.
- Todo tiene que coincidir con los documentos que vas a subir.

### [ ] A4. Iniciar la verificación del negocio
1. **Configuración → Centro de seguridad → Iniciar verificación**.
2. Documentos que suelen aceptar en Argentina (con razón social y domicilio visibles):
   - Constancia de inscripción de **ARCA** (ex AFIP).
   - Estatuto o contrato social.
   - Una factura de servicio (luz, internet o teléfono) a nombre de la empresa.
3. Método de confirmación: elegí **email con el dominio de la empresa** si lo tenés (es el más rápido), o teléfono.
4. Tarda entre unos días y ~2 semanas. Seguimos con lo demás mientras tanto.

---

## Fase B — App de desarrollador (se puede hacer sin esperar la verificación)

### [ ] B1. Registrarte como desarrollador
- **developers.facebook.com** → *Comenzar*, con la misma cuenta de Facebook.

### [ ] B2. Crear la app "Faro"
1. *Mis apps → Crear app*.
2. Caso de uso: **Otro** → tipo de app: **Negocio** (Business).
3. Nombre: **Faro**. Email de contacto. **Portfolio comercial: el que creaste en A2**.

### [ ] B3. Agregar WhatsApp y conseguir el número de prueba
1. En el panel de la app: *Agregar producto → WhatsApp → Configurar*.
2. Ir a **WhatsApp → Configuración de la API**. Ahí vas a ver:
   - Un **número de prueba** gratuito.
   - **Phone number ID** y **WhatsApp Business Account ID** → **pasámelos**.
   - Un **token temporal** (dura 24 h) → **no me lo pases**; sirve para probar.
3. En *Para*, agregá **tu celular** como destinatario (podés agregar hasta 5) y confirmá el código que te llega.
4. Tocá *Enviar mensaje*: te tiene que llegar el "Hello World" de Meta a tu WhatsApp. ✅

### [ ] B4. Preparar una cuenta de Instagram para probar
1. En la app de Instagram: *Configuración → Tipo de cuenta y herramientas → Cambiar a cuenta profesional → **Empresa***.
2. *Configuración → Mensajes y respuestas a historias → Controles de mensajes → Herramientas conectadas*: activá **Permitir acceso a los mensajes**.

### [ ] B5. Agregar Instagram a la app
1. En la app Faro: *Agregar producto → Instagram → **Configuración de la API con inicio de sesión de Instagram***.
2. *Roles de la app → Roles → Agregar personas → Tester de Instagram*: agregá la cuenta de prueba.
3. Desde Instagram (web): *Configuración → Apps y sitios web → Invitaciones de tester* → **Aceptar**.
4. Volvé a la app → *Generar token* para esa cuenta. Pasame el **ID de la cuenta de Instagram** (no el token).

---

## Fase C — Cuando el código esté listo (te aviso yo)

- **C1. Webhooks**: te paso la URL (`https://faro-….vercel.app/api/webhook`) y el *verify token*; los cargás en WhatsApp → Configuración e Instagram → Webhooks, y te suscribís a `messages` (y en IG también `comments`, `mentions`).
- **C2. Usuario del sistema (token permanente)**: *Configuración del negocio → Usuarios del sistema → Agregar (admin)* → asignarle la app Faro y la cuenta de WhatsApp → *Generar token* con `whatsapp_business_messaging` y `whatsapp_business_management`.
- **C3. Número real de cada empresa cliente**: tiene que ser un número que **no esté activo en la app de WhatsApp** (o hay que darlo de baja de la app primero). Conviene una línea nueva para el bot.
- **C4. Política de privacidad y términos**: los publicamos en el dominio de Faro en Vercel y los cargás en *Configuración de la app → Básica*.
- **C5. App Review**: pedir `whatsapp_business_messaging`, `whatsapp_business_management`, `instagram_business_basic`, `instagram_business_manage_messages`, `instagram_business_manage_comments`, con un video mostrando Faro funcionando. Te ayudo a grabarlo y escribir las justificaciones.
- **C6. Publicar la app** (modo *Live*) cuando aprueben.

---

## Lo que tenés que pasarme (sin secretos)

| Dato | Dónde está | Valor |
|---|---|---|
| App ID | Configuración de la app → Básica | |
| WhatsApp Business Account ID | WhatsApp → Configuración de la API | |
| Phone number ID (prueba) | WhatsApp → Configuración de la API | |
| ID de cuenta de Instagram | Instagram → Configuración de la API | |
