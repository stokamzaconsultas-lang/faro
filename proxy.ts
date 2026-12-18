// Refresca la sesión de Supabase en cada request y protege el panel.
import { createServerClient } from "@supabase/ssr";
import { NextResponse, type NextRequest } from "next/server";

const PUBLICAS = ["/login", "/privacidad", "/terminos", "/eliminacion-datos"];

export async function proxy(req: NextRequest) {
  let res = NextResponse.next({ request: req });
  const sb = createServerClient(process.env.SUPABASE_URL!, process.env.SUPABASE_PUBLISHABLE_KEY!, {
    cookies: {
      getAll: () => req.cookies.getAll(),
      setAll: (lista) => {
        for (const { name, value } of lista) req.cookies.set(name, value);
        res = NextResponse.next({ request: req });
        for (const { name, value, options } of lista) res.cookies.set(name, value, options);
      },
    },
  });
  const {
    data: { user },
  } = await sb.auth.getUser();
  const ruta = req.nextUrl.pathname;
  if (!user && !PUBLICAS.some((p) => ruta.startsWith(p))) {
    const url = req.nextUrl.clone();
    url.pathname = "/login";
    url.search = `?volver=${encodeURIComponent(ruta + req.nextUrl.search)}`;
    return NextResponse.redirect(url);
  }
  return res;
}

export const config = {
  // Webhooks, cron, iCal y archivos estáticos no pasan por la sesión.
  matcher: ["/((?!api/|ical/|_next/|icono\\.svg|manifest\\.webmanifest|sw\\.js|favicon\\.ico|.*\\.(?:png|jpg|jpeg|gif|svg|webp|avif|mp3|wav|ogg|m4a|mp4|pdf)$).*)"],
};
