import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import path from 'node:path';

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
  server: {
    port: 5173,
    host: '127.0.0.1',
    strictPort: false,
    // Native file events are unreliable here: editing tools that truncate +
    // rewrite (or atomically rename) a source file could be missed, leaving
    // Vite's transform cache serving the old module — or a 0-byte module read
    // mid-write. The browser then fails to boot ("does not provide an export
    // named ProviderCard") and keeps requesting the same cached ?t= URL. Poll
    // instead of relying on fs events so every settled write invalidates its
    // module; the src tree is small and node_modules/.git stay ignored.
    watch: {
      usePolling: true,
      interval: 300,
    },
    proxy: {
      '/api': {
        target: 'http://127.0.0.1:8787',
        changeOrigin: true,
      },
    },
  },
  build: {
    outDir: 'dist-ui',
    sourcemap: true,
  },
});