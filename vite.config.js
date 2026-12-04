/// <reference types="vitest/config" />
import { defineConfig } from "vite";
import { sveltekit } from "@sveltejs/kit/vite";
import { svelteTesting } from "@testing-library/svelte/vite";
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(() => ({
  // svelteTesting só age no Vitest: resolve o Svelte de navegador e limpa os componentes entre testes.
  plugins: [sveltekit(), svelteTesting()],

  // Opções do Vite para o Tauri (valem só em `tauri dev` e `tauri build`):
  // 1. não esconder erros do Rust
  clearScreen: false,
  // 2. o Tauri espera uma porta fixa
  server: {
    port: 1420,
    strictPort: true,
    host: host || "127.0.0.1",
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. não observar `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },

  test: {
    include: ["src/**/*.test.ts"],
    environment: "jsdom",
  },
}));
