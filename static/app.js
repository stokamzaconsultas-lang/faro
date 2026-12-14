// Faro — comportamiento del panel (complementa a HTMX).
(function () {
  // Service worker para que el panel se instale como app (PWA).
  if ('serviceWorker' in navigator) {
    navigator.serviceWorker.register('/sw.js').catch(function () {});
  }

  // Cerrar el menú móvil al navegar.
  document.addEventListener('htmx:beforeRequest', function () {
    document.body.classList.remove('menu-abierto');
  });

  // Mantener el chat scrolleado al final cuando llegan mensajes.
  function bajarChat() {
    var m = document.querySelector('.mensajes');
    if (m && m.dataset.pegado !== 'no') m.scrollTop = m.scrollHeight;
  }
  document.addEventListener('scroll', function (e) {
    var m = e.target;
    if (m.classList && m.classList.contains('mensajes')) {
      m.dataset.pegado = (m.scrollHeight - m.scrollTop - m.clientHeight < 80) ? 'si' : 'no';
    }
  }, true);
  document.addEventListener('htmx:afterSettle', bajarChat);
  document.addEventListener('DOMContentLoaded', bajarChat);

  // Enter envía, Shift+Enter hace salto de línea; "/atajo" + espacio inserta una respuesta rápida.
  document.addEventListener('keydown', function (e) {
    var t = e.target;
    if (t.matches && t.matches('textarea[data-enviar]') && e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      if (t.value.trim()) t.form.requestSubmit();
    }
  });
  document.addEventListener('input', function (e) {
    var t = e.target;
    if (!t.matches || !t.matches('textarea[data-atajos]')) return;
    var m = t.value.match(/(^|\s)\/([a-z0-9_-]+) $/);
    if (!m) return;
    try {
      var atajos = JSON.parse(t.dataset.atajos);
      if (atajos[m[2]]) t.value = t.value.slice(0, t.value.length - m[2].length - 2) + atajos[m[2]];
    } catch (_) {}
  });

  // Limpiar el compositor después de enviar.
  document.addEventListener('htmx:afterRequest', function (e) {
    var f = e.detail.elt;
    if (f && f.matches && f.matches('form[data-limpiar]') && e.detail.successful) f.reset();
  });

  // Usar una sugerencia del copiloto.
  window.faroUsar = function (boton) {
    var ta = document.querySelector('.compositor textarea');
    if (ta) { ta.value = boton.dataset.texto; ta.focus(); }
  };

  // Notificación del navegador cuando aumentan los chats esperando a un humano.
  var ultimo = null;
  document.addEventListener('htmx:afterSettle', function () {
    var el = document.querySelector('[data-esperando]');
    if (!el) return;
    var n = parseInt(el.dataset.esperando, 10) || 0;
    if (ultimo !== null && n > ultimo && 'Notification' in window && Notification.permission === 'granted') {
      new Notification('Faro', { body: 'Hay un chat esperando a una persona', icon: '/icono.svg' });
    }
    ultimo = n;
  });
  window.faroPedirPermiso = function () {
    if ('Notification' in window) Notification.requestPermission();
  };
})();
