import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';
import path from 'path';

// The Tauri CLI sets TAURI_ENV_PLATFORM while it runs `vite` / `vite build` for the Rust edition.
// There the page's Electron CSP <meta> is removed, because Tauri injects its own policy
// (src-tauri/tauri.conf.json → app.security.csp, which also allows the IPC and `reclone-stream` schemes).
// The Electron build is unchanged.
const isTauriBuild = !!process.env.TAURI_ENV_PLATFORM;
const dropElectronCsp = (): Plugin => ({
  name: 'reclone-drop-electron-csp',
  transformIndexHtml: (html) => html.replace(/\s*<!--[^>]*Content Security Policy[^>]*-->\s*<meta http-equiv="Content-Security-Policy"[^>]*>/, ''),
});

// https://vitejs.dev/config/
export default defineConfig({
  plugins: isTauriBuild ? [react(), dropElectronCsp()] : [react()],
  clearScreen: !isTauriBuild,
  base: './',
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
  server: {
    port: 5173,
    strictPort: true,
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    rollupOptions: {
      output: {
        manualChunks: undefined,
      },
    },
  },
});
