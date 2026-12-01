import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// The page is built into dist/ and served by the backend (server/index.ts).
// `pnpm dev` runs both: the page on 5273 (LAMP_SCHOOL_PAGE_PORT) with the backend's addresses passed through to 8810
// (LAMP_SCHOOL_PORT).
const backend = `http://127.0.0.1:${process.env.LAMP_SCHOOL_PORT || 8810}`;
const port = Number(process.env.LAMP_SCHOOL_PAGE_PORT) || 5273;
export default defineConfig({
  plugins: [react()],
  build: { outDir: 'dist', sourcemap: false, target: 'es2022', chunkSizeWarningLimit: 1200 },
  server: { host: '127.0.0.1', port, strictPort: true, proxy: { '/api': backend } },
});
