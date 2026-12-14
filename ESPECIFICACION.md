# Faro — Especificación v1

> Plataforma de chatbots de IA multiempresa para WhatsApp e Instagram.

> Estado: borrador para revisión · Fecha: 2026-12-14 · Piloto: **Stoka**

## 1. Visión

Plataforma propia para crear y operar chatbots de IA en **WhatsApp e Instagram** (más adelante web, Messenger, Telegram y email) para muchas empresas a la vez. Cada empresa tiene uno o más bots **totalmente configurables** (tono, reglas, conocimiento, herramientas), un equipo que atiende cuando el bot deriva, y módulos de negocio: leads, turnos, pedidos, campañas y métricas.

Principios:
- **Todo configurable desde el panel, nada programado a medida.** Stoka es un cliente más, con un bot igual a los demás.
- **El bot solo habla del negocio y no inventa.** Si no sabe, deriva o toma el dato.
- **Costo cero de infraestructura mientras se desarrolla.** Solo se paga la IA por uso.

## 2. Stack

| Pieza | Tecnología | Rol |
|---|---|---|
| Lógica (backend + panel) | **TypeScript + Next.js 16** (SDK oficial de Anthropic, supabase-js) | Funciones serverless en Vercel |
| Hosting | **Vercel** (Hobby → Pro al cobrar a clientes) | Webhooks, procesamiento, panel |
| Base de datos | **Supabase Postgres** | Todos los datos |
| Login | **Supabase Auth** | Usuarios del panel |
| Archivos | **Supabase Storage** | Audios, imágenes, PDFs, catálogo |
| Secretos | **Supabase Vault** | Tokens de Meta, API keys de integraciones |
| Procesamiento en segundo plano | **`after()` de Next.js** | El webhook responde 200 y la respuesta del bot sigue en segundo plano |
| Tareas programadas | **Supabase pg_cron + pg_net** | Llaman a /api/cron cada minuto (el cron de Vercel Hobby es solo diario) |
| Tiempo real en el panel | **Supabase Realtime** | Bandeja en vivo |
| Panel UI | **Server Components + Server Actions**, estética Kinora, responsive y **PWA** | Celular y compu por igual |
| IA | **Claude** (Haiku por defecto, Sonnet u Opus por bot) | Respuestas, herramientas, visión, resúmenes |
| Voz a texto | **Groq** (Whisper) | Transcribir audios |
| Texto a voz | **ElevenLabs** | Responder con audio |
| Pagos (señas) | **Mercado Pago** | Links de pago + webhook de confirmación |
| Dominio | Subdominio de Vercel (`*.vercel.app`) | Panel, webhooks y política de privacidad |

## 3. Flujo de un mensaje

```
Meta (WA / IG) ──webhook──▶ [Vercel] /api/webhook
                              · valida la firma X-Hub-Signature-256
                              · descarta duplicados (meta_msg_id)
                              · resuelve canal → empresa → bot
                              · guarda el mensaje y responde 200 de inmediato
                                      │ after() (sigue después de responder)
                                      ▼
                            [Vercel] misma función
                              · marca leído + "escribiendo..."
                              · AGRUPADO: espera N s; si llegó otro mensaje del mismo contacto, sale (lo procesa el último)
                              · ¿conversación en modo humano? → solo genera la sugerencia del copiloto y sale
                              · audio → transcribe · imagen/PDF → va a Claude como visión/documento
                              · arma el prompt: capas de configuración + ficha del contacto + historial
                              · Claude ⇄ herramientas (bucle de tool use)
                              · parte la respuesta en burbujas y envía (texto / botones / archivo / audio)
                              · actualiza la ficha del contacto, métricas y costo
```

Tareas programadas (pg_cron cada minuto → endpoints de Vercel): recordatorios de turnos, seguimiento de leads, encuestas post-servicio, envíos de campañas, retorno al bot tras X horas de inactividad humana, limpieza por retención de datos.

## 4. Usuarios y roles

| Rol | Alcance |
|---|---|
| **Superadmin** (vos) | Todo: empresas, bots, canales, costos, métricas globales |
| **Admin de empresa** | Su empresa: usuarios, horarios, catálogo, agenda, ver métricas (no toca la configuración del bot, salvo permiso) |
| **Agente** | Bandeja, leads, turnos y pedidos de su empresa |
| **Solo lectura** | Ver sin modificar |

Permisos por sección. Registro de auditoría de todo cambio y de cada acceso o respuesta en un chat.

## 5. Módulos

### 5.1 Configuración del bot (por capas)
1. **Plantilla por rubro**: Gastronomía, Salud/estética/turnos, Inmobiliaria/servicios profesionales, Comercio/e-commerce, B2B / industrial. Precarga instrucciones, herramientas y preguntas típicas.
2. **Identidad**: nombre, persona, presentación. Por defecto se presenta como asistente virtual y **nunca niega ser IA** (configurable).
3. **Controles de estilo**: formalidad, trato (vos/tú/usted), emojis, largo, nivel de venta.
4. **Idioma**: automático (responde en el idioma del cliente) o fijo.
5. **Información del negocio**: texto libre (va en el prompt con caching).
6. **Instrucciones libres + reglas**: "siempre…", "nunca…", temas prohibidos, temas sensibles que siempre deriva.
7. **Ejemplos de conversación** (pocos ejemplos guiados), alimentados también por las respuestas calificadas como buenas.
8. **Herramientas habilitadas** y sus parámetros.
9. **Naturalidad**: agrupar mensajes (segundos de espera), leído + escribiendo, partir respuestas, cada una prendible.
10. **Modelo de Claude** y **tope de gasto mensual** (aviso al 80%, acción al 100%: derivar o pasar a un modelo más barato).

Cada guardado crea una **versión**, con vuelta atrás en un clic.

### 5.2 Conversación
- Bot 24/7. Los humanos tienen **horario y feriados por empresa**. Si deriva fuera de horario, avisa cuándo lo atienden.
- **Ficha del contacto**: nombre, datos, preferencias, notas y resumen histórico. El bot la lee y la actualiza; se puede editar en el panel.
- **Mensajes interactivos**: la IA decide cuándo usar botones o listas (sí/no, horarios, sucursales).
- Fuera de tema: vuelve al negocio. Sin información: no inventa.

### 5.3 Derivación a humano
- **Disparadores** (configurables): pedido explícito o el bot no sabe · enojo o reclamo · temas sensibles · lead caliente.
- **Avisos**: push (PWA), WhatsApp al encargado (plantilla), email y dentro del panel.
- **Modo humano**: la IA queda pausada y funciona como **copiloto** (sugiere respuestas). Vuelve al bot al liberarla o tras X horas sin actividad.

### 5.4 Bandeja
Chats en vivo de WA e IG, **resumen IA** al tomar un chat, asignación a agentes, filtro "míos", etiquetas, notas internas, respuestas rápidas (`/atajo`), calificar respuestas del bot (👍/👎).

### 5.5 Leads
Campos a capturar configurables por bot, puntuación (caliente / tibio / frío), listado en el panel y salida por integraciones. **Seguimiento automático** si el lead deja de responder (a las 24 h o a los 3 días, configurable).

### 5.6 Agenda y turnos
- Agenda propia: **servicios** (duración, precio, seña), **profesionales**, **sucursales**, horarios y bloqueos. Sincronización opcional con Google Calendar por profesional.
- El bot consulta la disponibilidad, reserva, **cancela y reprograma** por chat.
- **Seña configurable por servicio** (no requiere / opcional / obligatoria, con monto o %). Link de pago; el turno se confirma al recibir el pago.
- **Recordatorio** 24 h antes con botones Confirmar / Cancelar.
- **Lista de espera**: avisa cuando se libera un lugar.

### 5.7 Catálogo y pedidos
- Catálogo en el panel (foto, precio, categoría, disponibilidad). El bot envía fotos y precios exactos.
- **Pedidos por chat**: carrito, retiro o envío, dirección, confirmación. Estados en el panel: nuevo → preparando → enviado → entregado.
- **Tiendas online**: Shopify, Tiendanube, WooCommerce (catálogo, stock y estado de pedidos).

### 5.8 Integraciones
- **Herramientas personalizadas**: definidas en el panel (nombre, cuándo usarla, parámetros, URL, método, autenticación). El bot las llama solo.
- **Conectores MCP**: conectar servidores MCP y exponer sus herramientas al bot.
- **Webhook de eventos** salientes: lead nuevo, turno, pedido, derivación (para Zapier, Make o n8n).
- **Google Sheets**: agrega filas de leads, turnos y pedidos.

### 5.9 Multimedia
Entender audios (transcripción), imágenes y PDFs (comprobantes, planos, órdenes). Enviar archivos, imágenes y ubicación. **Responder con audio** (opcional por bot, con voz de ElevenLabs).

### 5.10 Instagram (además de los DMs)
Respuestas a historias y menciones · respuesta pública a comentarios · **comentario con palabra clave → DM automático** (respuesta privada).

### 5.11 Mensajes salientes
Seguimiento de leads · **campañas masivas** por segmento (etiquetas, última compra) con plantillas aprobadas y **baja voluntaria obligatoria** · encuesta post-servicio (5 → link de reseña en Google; bajo → aviso al encargado).

### 5.12 Mejora continua
**Bandeja de aprendizaje** (preguntas sin respuesta → se responden una vez y se agregan a la info del bot) · **probador** de chat · **escenarios de prueba** que se corren después de cada cambio · versiones · calificaciones que se convierten en ejemplos.

### 5.13 Métricas
- **Por empresa**: conversaciones, % resuelto por el bot, tiempo de respuesta humano, leads, turnos, pedidos, monto vendido, temas frecuentes.
- **Solo superadmin**: costo de IA, Meta y transcripción por empresa, y margen por cliente.

### 5.14 Seguridad y privacidad
Anti-abuso (límite de mensajes, bloqueo de contactos, defensa contra intentos de manipular el prompt) · **retención configurable** por empresa (borrar o anonimizar después de X meses) · auditoría · roles · tokens en Vault · validación de la firma de Meta · Row Level Security en Supabase por empresa.

### 5.15 Canales futuros (la arquitectura queda preparada)
Chat web (widget), Messenger, Telegram, email. Cada canal es un **adaptador** con la misma interfaz: `recibir → mensaje normalizado → enviar`.

## 6. Modelo de datos (resumen)

```
empresas, usuarios, membresias(rol), horarios, feriados, auditoria
bots, bot_versiones, plantillas_rubro, ejemplos, reglas
canales (whatsapp|instagram|web|...), plantillas_meta
contactos (ficha jsonb), conversaciones (estado: bot|humano|cerrada, asignado_a), mensajes, etiquetas, notas, respuestas_rapidas
leads, seguimientos
servicios, profesionales, sucursales, disponibilidad, bloqueos, turnos, lista_espera, pagos
productos, categorias, pedidos, pedido_items, tiendas_conectadas
herramientas (custom API), conectores_mcp, webhooks_salientes, sheets_conectadas
campanas, campana_envios, bajas, encuestas
aprendizaje (preguntas sin respuesta), escenarios_prueba, calificaciones
uso_costos (por empresa / día / proveedor)
```

## 7. Meta: requisitos y políticas

- Portfolio comercial **de Stoka** + app de tipo Business + **verificación del negocio con los datos de Stoka**. La política de privacidad y los términos se publican en el dominio de Vercel de la plataforma.
- Permisos (App Review con video): `whatsapp_business_messaging`, `whatsapp_business_management`, `instagram_business_manage_messages`, `instagram_business_manage_comments`.
- Cada cliente comparte su cuenta de WhatsApp Business con tu portfolio y se usa un usuario del sistema con token permanente. *Embedded Signup* y la **coexistencia** (el cliente sigue usando su app de WhatsApp Business en el mismo número) quedan para después, porque requieren ser Tech Provider.
- **Política de IA de WhatsApp**: Meta prohíbe los asistentes de IA de uso general. Nuestros bots cumplen porque se limitan al negocio.
- Fuera de la ventana de 24 h solo se pueden mandar **plantillas aprobadas**, que son pagas: recordatorios, seguimientos, campañas, avisos al encargado.

## 8. Orden de construcción (todo es v1, pero se construye en este orden)

| # | Etapa | Resultado |
|---|---|---|
| 1 | Base: proyecto Next.js en Vercel, Supabase (esquema, Auth, RLS), layout del panel y PWA | Login y ABM de empresas, usuarios y roles |
| 2 | Configuración del bot por capas + plantillas + versiones + **probador** | Se crea un bot y se chatea con él en el panel |
| 3 | WhatsApp: webhook, envío, agrupado, leído/escribiendo, burbujas, botones | **Stoka responde por WhatsApp** (número de prueba) |
| 4 | Ficha del contacto + derivación + bandeja + copiloto + avisos | Atención humana completa |
| 5 | Leads + herramientas personalizadas + MCP + webhooks + Sheets | **Piloto Stoka completo** |
| 6 | Multimedia: audios, imágenes, PDFs, envío de archivos, respuesta en audio | |
| 7 | Instagram: DMs, historias, menciones, comentarios, comentario → DM | |
| 8 | Agenda y turnos con seña, recordatorios y lista de espera | |
| 9 | Catálogo, pedidos y tiendas online | |
| 10 | Salientes: seguimientos, campañas, encuestas | |
| 11 | Métricas, temas frecuentes, costos, bandeja de aprendizaje, escenarios | |
| 12 | Seguridad final (retención, anti-abuso, auditoría completa), App Review y producción | Lanzamiento |

En paralelo desde el día 1: trámites de Meta (sección 7).

## 9. Costos esperados

- **Desarrollo**: Vercel Hobby y Supabase Free, con costo 0.
- **Uso**: Claude por tokens (centavos por conversación, menos con caching y Haiku), transcripción (centavos por minuto), ElevenLabs (según plan), plantillas de Meta (por mensaje, según el país).
- **Al cobrar a clientes**: Vercel Pro (20 USD/mes). Supabase Pro (25 USD/mes) cuando haga falta más espacio o backups.

## 10. Pendientes de definir

Nombre: **Faro** (pendiente chequear marca en INPI / INAPI).

Países: **Argentina** primero y **Chile** después. Multimoneda (ARS / CLP) y zona horaria por empresa desde el inicio; Mercado Pago opera en ambos.

Resuelto: voz a texto con Groq · señas con Mercado Pago · el bot de Stoka es uno más, sin 3D · dominio de Vercel · Meta con el portfolio de Stoka.
