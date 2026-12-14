// Configuración leída de variables de entorno (en local, de .env vía Next).

function opcional(nombre: string): string | undefined {
  const v = process.env[nombre]?.trim();
  return v ? v : undefined;
}

function requerida(nombre: string): string {
  const v = opcional(nombre);
  if (!v) throw new Error(`falta la variable de entorno ${nombre}`);
  return v;
}

export const config = {
  get supabaseUrl() {
    return requerida("SUPABASE_URL").replace(/\/$/, "");
  },
  get supabasePublishableKey() {
    return requerida("SUPABASE_PUBLISHABLE_KEY");
  },
  get supabaseSecretKey() {
    return requerida("SUPABASE_SECRET_KEY");
  },
  anthropicApiKey: opcional("ANTHROPIC_API_KEY"),
  groqApiKey: opcional("GROQ_API_KEY"),
  elevenlabsApiKey: opcional("ELEVENLABS_API_KEY"),
  resendApiKey: opcional("RESEND_API_KEY"),
  emailRemitente: opcional("EMAIL_REMITENTE") ?? "Faro <onboarding@resend.dev>",
  metaAppSecret: opcional("META_APP_SECRET"),
  instagramAppSecret: opcional("INSTAGRAM_APP_SECRET"),
  metaVerifyToken: opcional("META_VERIFY_TOKEN"),
  graphVersion: opcional("META_GRAPH_VERSION") ?? "v23.0",
  whatsappToken: opcional("WHATSAPP_TOKEN"),
  /** URL pública del deploy (links en avisos y webhooks de pago). */
  urlPublica:
    opcional("URL_PUBLICA") ??
    (opcional("VERCEL_PROJECT_PRODUCTION_URL") ? `https://${opcional("VERCEL_PROJECT_PRODUCTION_URL")}` : undefined),
};
