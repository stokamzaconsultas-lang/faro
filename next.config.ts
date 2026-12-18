import type { NextConfig } from "next";

const config: NextConfig = {
  // Los webhooks de Meta firman el cuerpo crudo: no tocar las rutas /api.
  poweredByHeader: false,
  // Permite compilar en otra carpeta mientras corre el servidor de desarrollo.
  distDir: process.env.NEXT_DIST_DIR ?? ".next",
  // Adjuntos desde la bandeja (Vercel corta los requests de más de 4,5 MB).
  experimental: { serverActions: { bodySizeLimit: "5mb" } },
  images: { remotePatterns: [{ protocol: "https", hostname: "*.supabase.co" }] },
};

export default config;
