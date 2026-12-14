// Logo de Faro: un faro estilizado con el degradado de marca.
export function Faro({ tamano = 24 }: { tamano?: number }) {
  return (
    <svg width={tamano} height={tamano} viewBox="0 0 32 32" aria-hidden="true">
      <defs>
        <linearGradient id="faro-g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#8b8cf6" />
          <stop offset=".55" stopColor="#6466f1" />
          <stop offset="1" stopColor="#4f46e5" />
        </linearGradient>
      </defs>
      <path d="M16 3.5 19 8h-6z" fill="url(#faro-g)" />
      <path d="M5 9.5 12.5 12v-2.2zM27 9.5 19.5 12v-2.2z" fill="url(#faro-g)" opacity=".45" />
      <path d="M12.8 9.5h6.4l2.6 17H10.2z" fill="url(#faro-g)" />
      <path d="M12 16h8M11.4 21h9.2" stroke="#fff" strokeWidth="1.8" strokeLinecap="round" />
      <rect x="8" y="26" width="16" height="2.6" rx="1.3" fill="url(#faro-g)" />
    </svg>
  );
}
