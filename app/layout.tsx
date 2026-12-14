import type { Metadata, Viewport } from "next";
import { Outfit } from "next/font/google";
import "./globals.css";

const outfit = Outfit({ subsets: ["latin"], weight: ["300", "400", "500", "600", "700"], variable: "--fuente-outfit" });

export const metadata: Metadata = {
  title: { default: "Faro", template: "%s · Faro" },
  description: "Chats, leads y turnos de tu negocio, atendidos con IA.",
  manifest: "/manifest.webmanifest",
  icons: { icon: "/icono.svg" },
};

export const viewport: Viewport = { themeColor: "#6466f1", width: "device-width", initialScale: 1, viewportFit: "cover" };

export default function Raiz({ children }: { children: React.ReactNode }) {
  return (
    <html lang="es" className={outfit.variable}>
      <body>{children}</body>
    </html>
  );
}
