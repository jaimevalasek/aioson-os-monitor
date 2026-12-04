// Avisos curtos no canto da janela, com "Desfazer" opcional (AC-22).
import { writable } from 'svelte/store';

export interface ToastItem {
  id: number;
  message: string;
  tone: 'info' | 'alert';
  undo?: () => void;
}

/** Tempo que o aviso fica na tela, como no protótipo. */
export const TOAST_MS = 5200;

export const toasts = writable<ToastItem[]>([]);
let nextId = 1;

export function dismissToast(id: number): void {
  toasts.update((items) => items.filter((item) => item.id !== id));
}

export function showToast(message: string, options: { tone?: 'info' | 'alert'; undo?: () => void } = {}): number {
  const id = nextId++;
  toasts.update((items) => [...items, { id, message, tone: options.tone ?? 'info', undo: options.undo }]);
  setTimeout(() => dismissToast(id), TOAST_MS);
  return id;
}
