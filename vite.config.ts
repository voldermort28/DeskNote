import { resolve } from 'node:path';
import { defineConfig } from 'vite';

export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
  build: {
    target: 'safari16',
    minify: 'esbuild',
    rollupOptions: {
      input: {
        list: resolve(__dirname, 'list.html'),
        note: resolve(__dirname, 'note.html'),
      },
    },
  },
});
