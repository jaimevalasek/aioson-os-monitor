import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import ConfirmModal from './ConfirmModal.svelte';

function renderModal() {
  const onConfirm = vi.fn();
  const onCancel = vi.fn();
  render(ConfirmModal, {
    props: {
      title: 'Limpar 2 itens (3,0 GB) do C:?',
      consequence: 'Cada item é conferido de novo antes de sair.',
      confirmLabel: 'Limpar 3,0 GB',
      intent: 'Esta é a sua decisão.',
      onConfirm,
      onCancel,
    },
  });
  return { onConfirm, onCancel };
}

describe('ConfirmModal', () => {
  afterEach(() => vi.restoreAllMocks());

  it('AC-56 shows the title with action and object, the consequence line, the verb button and "Cancelar"', () => {
    renderModal();
    const dialog = screen.getByRole('dialog', { name: 'Limpar 2 itens (3,0 GB) do C:?' });
    expect(dialog.getAttribute('aria-modal')).toBe('true');
    expect(dialog.getAttribute('aria-describedby')).toBeTruthy();
    expect(screen.getByText('Cada item é conferido de novo antes de sair.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Limpar 3,0 GB' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeTruthy();
  });

  it('AC-56 focus starts on "Cancelar" and Tab stays inside the modal', async () => {
    renderModal();
    const cancel = screen.getByRole('button', { name: 'Cancelar' });
    const confirm = screen.getByRole('button', { name: 'Limpar 3,0 GB' });
    expect(document.activeElement).toBe(cancel);
    confirm.focus();
    await fireEvent.keyDown(window, { key: 'Tab' });
    expect(document.activeElement).toBe(cancel);
    await fireEvent.keyDown(window, { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(confirm);
  });

  it('AC-56 "Cancelar", Esc and a click outside cancel without confirming', async () => {
    const { onConfirm, onCancel } = renderModal();
    await fireEvent.click(screen.getByRole('button', { name: 'Cancelar' }));
    await fireEvent.keyDown(window, { key: 'Escape' });
    await fireEvent.click(document.querySelector('.scrim') as HTMLElement);
    expect(onCancel).toHaveBeenCalledTimes(3);
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it('AC-24 only the verb button confirms, and never through a native dialog', async () => {
    const nativeConfirm = vi.spyOn(window, 'confirm');
    const nativeAlert = vi.spyOn(window, 'alert');
    const { onConfirm, onCancel } = renderModal();
    await fireEvent.click(screen.getByRole('dialog'));
    expect(onCancel).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole('button', { name: 'Limpar 3,0 GB' }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(nativeConfirm).not.toHaveBeenCalled();
    expect(nativeAlert).not.toHaveBeenCalled();
  });
});
