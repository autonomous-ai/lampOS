import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { setting } from './server/setting.ts';

// The page is built into dist/ and served by the backend (server/index.ts).
// `pnpm dev` runs both: the page on 5273 (PAI_SCHOOL_PAGE_PORT) with the backend's addresses passed through to 8810
// (PAI_SCHOOL_PORT).
const backend = `http://127.0.0.1:${setting('PORT') || 8810}`;
const port = Number(setting('PAGE_PORT')) || 5273;
export default defineConfig({
  plugins: [react()],
  build: { outDir: 'dist', sourcemap: false, target: 'es2022', chunkSizeWarningLimit: 1200 },
  server: { host: '127.0.0.1', port, strictPort: true, proxy: { '/api': backend } },
});
