import { render, screen } from '@testing-library/svelte';
import { afterEach, expect, it, vi } from 'vitest';
import { getVersion } from '@tauri-apps/api/app';
import { isTauri } from '@tauri-apps/api/core';
import AppNav from './AppNav.svelte';

vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/') } }));
vi.mock('@tauri-apps/api/app', () => ({ getVersion: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ isTauri: vi.fn() }));

afterEach(() => vi.resetAllMocks());

it('displays the version returned by the desktop app', async () => {
  vi.mocked(isTauri).mockReturnValue(true);
  vi.mocked(getVersion).mockResolvedValue('3.4.5');

  render(AppNav, { intervalSecs: 60 });

  expect(await screen.findByText('v3.4.5')).toBeTruthy();
});

it('skips the version lookup in the browser preview', () => {
  vi.mocked(isTauri).mockReturnValue(false);

  render(AppNav, { intervalSecs: 60 });

  expect(getVersion).not.toHaveBeenCalled();
  expect(screen.queryByText(/^v\d/)).toBeNull();
});
