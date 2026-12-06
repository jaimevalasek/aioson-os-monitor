import { defineConfig } from '@playwright/test';

// Smoke de runtime: dirige o binário de release (src-tauri/target/release/aioson-os-monitor.exe)
// pelo CDP do WebView2. Rode `npm run tauri build` antes.
export default defineConfig({
  testDir: 'tests/e2e',
  timeout: 90_000,
  workers: 1,
  fullyParallel: false,
  reporter: 'list',
});
