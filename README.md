# Faro

Plataforma de chatbots de IA multiempresa para WhatsApp, Instagram y Messenger.
Rust (axum) en Vercel + Supabase + Claude.

- Especificación: [ESPECIFICACION.md](ESPECIFICACION.md)
- Trámites de Meta: [TRAMITES_META.md](TRAMITES_META.md)

## Arquitectura

```
Meta ──webhook──▶ /api/webhook/meta ──▶ guarda el mensaje, responde 200
                                    └─▶ wait_until: agrupa, Claude + herramientas, envía
Supabase pg_cron ─cada minuto─▶ /api/cron (recordatorios, señas, encuestas, seguimientos, campañas, temas)
Panel (HTML + HTMX) ─▶ mismas funciones, login con Supabase Auth
```

- `api/index.rs`: única función de Vercel; `vercel.json` reescribe todas las rutas hacia ella.
- `src/motor.rs`: ciclo de cada mensaje (recepción, agrupado, modo humano, envío).
- `src/ia/`: prompt por capas, cliente de Claude, herramientas, MCP, voz.
- `src/meta/`: WhatsApp Cloud API, Instagram y Messenger.
- `src/web/`: panel.
- `supabase/migrations/`: esquema (se aplica con `node scripts/migrar.mjs`).

## Variables de entorno (Vercel → Settings → Environment Variables)

| Variable | Para qué |
|---|---|
| `SUPABASE_URL`, `SUPABASE_PUBLISHABLE_KEY`, `SUPABASE_SECRET_KEY` | Base de datos y login |
| `ANTHROPIC_API_KEY` | Respuestas del bot |
| `META_APP_SECRET` | Validar la firma de los webhooks de Meta |
| `INSTAGRAM_APP_SECRET` | Firma de los webhooks de Instagram (API con login de Instagram) |
| `META_VERIFY_TOKEN` | Texto que inventás y cargás igual en Meta al configurar el webhook |
| `GROQ_API_KEY` | Transcribir audios |
| `ELEVENLABS_API_KEY` | (Opcional) responder con audio |
| `RESEND_API_KEY`, `EMAIL_REMITENTE` | (Opcional) avisos por email |
| `WHATSAPP_TOKEN` | (Opcional) token temporal del número de prueba |
| `URL_PUBLICA` | (Opcional) dominio propio; si no, se usa el de Vercel |

## Desarrollo local

```
cp .env.example .env      # completar
node scripts/migrar.mjs   # aplica migraciones pendientes (usa SUPABASE_ACCESS_TOKEN)
cargo run --bin dev       # http://localhost:3000
```

Para recibir webhooks de Meta en local: `cloudflared tunnel --url http://localhost:3000`.
