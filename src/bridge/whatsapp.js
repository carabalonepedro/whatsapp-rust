// Bridge: injetado no WhatsApp Web (ver src/bridge.rs).
// Depende de readUnreadCount(doc), definido em unread.js e concatenado antes.
(function () {
  if (window.__waNotifBridged) return;
  window.__waNotifBridged = true;

  // Marcador do título escrito pelo Bridge. Contrato com src/bridge.rs (TITLE_MARKER).
  const TITLE_MARKER = '\u2063';

  function tauriInvoke(cmd, args) {
    try {
      const ipc = window.__TAURI_INTERNALS__;
      if (ipc && typeof ipc.invoke === 'function') {
        return ipc.invoke(cmd, args || {}).catch(() => {});
      }
    } catch (_) {}
  }

  // 1. Notification da página → notificação nativa do Windows
  class NativeWhatsAppNotification extends EventTarget {
    constructor(title, options = {}) {
      super();
      this.title = String(title || 'WhatsApp');
      this.body = String(options.body || '');
      this.icon = options.icon || '';
      this.tag = options.tag || '';
      this.data = options.data;
      this.onclick = null;
      this.onclose = null;
      this.onerror = null;
      this.onshow = null;

      tauriInvoke('send_whatsapp_notification', { title: this.title, body: this.body });

      setTimeout(() => {
        if (typeof this.onshow === 'function') this.onshow(new Event('show'));
      }, 0);
    }

    close() {
      if (typeof this.onclose === 'function') this.onclose(new Event('close'));
    }

    static get permission() {
      return 'granted';
    }

    static requestPermission(cb) {
      if (typeof cb === 'function') cb('granted');
      return Promise.resolve('granted');
    }
  }

  try {
    Object.defineProperty(window, 'Notification', {
      value: NativeWhatsAppNotification,
      writable: true,
      configurable: true
    });
  } catch (_) {
    window.Notification = NativeWhatsAppNotification;
  }

  // 2. Contador de não lidas → Rust, por dois canais (o Rust descarta repetições):
  //    a) IPC set_whatsapp_badge
  //    b) título com TITLE_MARKER, lido por on_document_title_changed (imune à CSP)
  let lastCount = -1;

  function bridgeTitle(count) {
    const base =
      (document.title || 'WhatsApp')
        .split(TITLE_MARKER).join('')
        .replace(/^\(\d+\)\s*/, '') || 'WhatsApp';
    return (count > 0 ? `(${count}) ${base}` : base) + TITLE_MARKER;
  }

  function syncUnreadBadge(force) {
    const count = readUnreadCount(document);
    if (force || count !== lastCount) {
      lastCount = count;
      tauriInvoke('set_whatsapp_badge', { count });
    }
    // Sempre reescreve: se o WhatsApp trocou o título pelo nativo, o Bridge retoma.
    const target = bridgeTitle(count);
    if (document.title !== target) document.title = target;
  }

  window.__waForceSyncBadge = () => syncUnreadBadge(true);

  function startUnreadObservers() {
    syncUnreadBadge(true);
    const titleEl = document.querySelector('title');
    if (titleEl) {
      new MutationObserver(() => syncUnreadBadge(false)).observe(titleEl, {
        subtree: true,
        characterData: true,
        childList: true
      });
    }
    // O WhatsApp Web demora a hidratar a lista de conversas
    setTimeout(() => syncUnreadBadge(true), 2500);
    setTimeout(() => syncUnreadBadge(true), 6000);
    setTimeout(() => syncUnreadBadge(true), 12000);
    setInterval(() => syncUnreadBadge(false), 1500);
  }

  window.addEventListener('focus', () => syncUnreadBadge(true));
  document.addEventListener('visibilitychange', () => syncUnreadBadge(true));

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', startUnreadObservers, { once: true });
  } else {
    startUnreadObservers();
  }
})();
