// Testes do Contador de não lidas (`bun test`).
// Fixtures sintéticas mínimas: só os atributos que cada fonte lê, sem dados pessoais.
import { describe, expect, test } from 'bun:test';
import { Window } from 'happy-dom';
import { readUnreadCount } from './unread.js';

function page({ title = 'WhatsApp', body = '' } = {}) {
  const window = new Window();
  window.document.title = title;
  window.document.body.innerHTML = body;
  return window.document;
}

describe('readUnreadCount', () => {
  test('página sem sinais → 0', () => {
    expect(readUnreadCount(page())).toBe(0);
  });

  test('A: título nativo "(N) WhatsApp"', () => {
    expect(readUnreadCount(page({ title: '(7) WhatsApp' }))).toBe(7);
  });

  test('A: título do Bridge com marcador também é lido', () => {
    expect(readUnreadCount(page({ title: '(4) WhatsApp\u2063' }))).toBe(4);
  });

  test('B: aria-label em português com acento', () => {
    const body = '<div aria-label="12 conversas não lidas"></div>';
    expect(readUnreadCount(page({ body }))).toBe(12);
  });

  test('B: aria-label em inglês', () => {
    const body = '<div aria-label="3 unread chats"></div>';
    expect(readUnreadCount(page({ body }))).toBe(3);
  });

  test('B: aria-label não lida sem "conversa/chat" é ignorado', () => {
    const body = '<div aria-label="5 mensagens não lidas"></div>';
    expect(readUnreadCount(page({ body }))).toBe(0);
  });

  test('C: número dentro do botão do ícone de chats', () => {
    const body = `
      <div role="button" aria-label="Conversas">
        <span data-icon="chats-filled"></span>
        <span><span>9</span></span>
      </div>`;
    expect(readUnreadCount(page({ body }))).toBe(9);
  });

  test('o maior valor entre as fontes vence', () => {
    const body = '<div aria-label="20 conversas não lidas"></div>';
    expect(readUnreadCount(page({ title: '(3) WhatsApp', body }))).toBe(20);
  });

  test('E: filtro "Não lidas" quando as fontes anteriores dão 0', () => {
    const body = '<button role="tab">Não lidas 6</button>';
    expect(readUnreadCount(page({ body }))).toBe(6);
  });

  test('E: #unread-filter tem prioridade sobre a busca por texto', () => {
    const body = '<button id="unread-filter">8</button><button>Unread 2</button>';
    expect(readUnreadCount(page({ body }))).toBe(8);
  });

  test('F: soma badges da lista; badge sem número conta 1', () => {
    const body = `
      <div id="pane-side">
        <span aria-label="2 mensagens não lidas"></span>
        <span aria-label="unread message">5</span>
        <span aria-label="Não lida"></span>
      </div>`;
    expect(readUnreadCount(page({ body }))).toBe(8);
  });

  test('E e F não rodam quando A já achou algo', () => {
    const body = '<button role="tab">Não lidas 99</button>';
    expect(readUnreadCount(page({ title: '(1) WhatsApp', body }))).toBe(1);
  });
});
