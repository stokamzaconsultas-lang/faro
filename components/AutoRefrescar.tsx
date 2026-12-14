"use client";
// Vuelve a pedir los datos del servidor cada `ms` milisegundos (bandeja en vivo).
import { useRouter } from "next/navigation";
import { useEffect } from "react";

export function AutoRefrescar({ ms }: { ms: number }) {
  const router = useRouter();
  useEffect(() => {
    const id = setInterval(() => {
      if (document.visibilityState === "visible") router.refresh();
    }, ms);
    return () => clearInterval(id);
  }, [ms, router]);
  return null;
}
