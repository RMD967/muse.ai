import { defineConfig } from 'vite';

// Configuración estándar de Tauri v2: puerto fijo para el dev server y
// sin limpiar la pantalla para no esconder errores de Rust.
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  build: {
    target: 'es2022',
    minify: false,
    sourcemap: true,
  },
});
