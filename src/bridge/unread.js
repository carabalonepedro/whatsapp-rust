// Contador de não lidas: função pura de um Document.
//
// Concatenado antes de whatsapp.js no script do Bridge (ver src/bridge.rs) e
// importado direto pelos testes (unread.test.js, `bun test`).
// Fontes, em ordem de prioridade; o resultado é o maior valor encontrado:
//   A. título nativo "(91) WhatsApp"
//   B. qualquer aria-label que fale de conversas não lidas (PT/EN, sem acento)
//   C. botão do ícone de chats na barra lateral → número dentro dele
//   E. filtro "Não lidas"/"Unread" no topo da lista (só se ainda for 0)
//   F. soma dos badges não lidos visíveis em #pane-side (só se ainda for 0)
// (A antiga fonte D, por posição na tela, foi removida: frágil e coberta por C.)

function normUnreadText(str) {
  return String(str || '')
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase();
}

function readUnreadCount(doc) {
  const norm = normUnreadText;
  const num = (s) => parseInt(s, 10) || 0;
  let best = 0;

  // A. Título nativo (ignora o marcador do Bridge, se houver)
  const tm = (doc.title || '').match(/\((\d+)\)/);
  if (tm) best = Math.max(best, num(tm[1]));

  // B. aria-labels de conversas não lidas
  for (const el of doc.querySelectorAll('[aria-label]')) {
    const lbl = norm(el.getAttribute('aria-label'));
    if (
      (lbl.includes('conversa') || lbl.includes('chat')) &&
      (lbl.includes('nao lida') || lbl.includes('unread'))
    ) {
      const m = lbl.match(/(\d+)/);
      if (m) best = Math.max(best, num(m[1]));
    }
  }

  // C. Ícone de chats na barra lateral → botão → número
  for (const icon of doc.querySelectorAll('[data-icon*="chat" i]')) {
    const btn = icon.closest('button, [role="button"], [role="tab"]');
    if (!btn) continue;
    const lm = norm(btn.getAttribute('aria-label') || '').match(/(\d+)/);
    if (lm) best = Math.max(best, num(lm[1]));
    for (const node of btn.querySelectorAll('span, div')) {
      if (node.children.length === 0) {
        const t = (node.textContent || '').trim();
        if (/^\d{1,4}$/.test(t)) best = Math.max(best, num(t));
      }
    }
  }

  // E. Filtro "Não lidas" / "Unread"
  if (best === 0) {
    const filterBtn =
      doc.getElementById('unread-filter') ||
      Array.from(doc.querySelectorAll('button[role="tab"], button')).find((b) => {
        const t = norm((b.textContent || '').trim());
        return t.startsWith('nao lidas') || t.startsWith('unread');
      });
    if (filterBtn) {
      const fm = (filterBtn.textContent || '').match(/(\d+)/);
      if (fm) best = Math.max(best, num(fm[1]));
    }
  }

  // F. Soma dos badges visíveis na lista de conversas
  if (best === 0) {
    const pane = doc.getElementById('pane-side');
    if (pane) {
      let sum = 0;
      for (const el of pane.querySelectorAll('[aria-label]')) {
        const lbl = norm(el.getAttribute('aria-label'));
        if (lbl.includes('nao lida') || lbl.includes('unread')) {
          const m = lbl.match(/(\d+)/);
          if (m) {
            sum += num(m[1]);
          } else {
            const t = (el.textContent || '').trim();
            sum += /^\d+$/.test(t) ? num(t) : 1;
          }
        }
      }
      best = Math.max(best, sum);
    }
  }

  return best;
}

if (typeof module !== 'undefined' && module.exports) {
  module.exports = { readUnreadCount };
}
