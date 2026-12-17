import { defineConfig } from 'vite';

// Mirror is built into dist/, which pai-bridge embeds and serves at http://<lamp>:8765/ (dist/ is committed, so the
// Rust build needs no Node). Everything is bundled and nothing is fetched from a CDN or the internet: a hackathon
// network may block them. The file names carry no hash, so dist/ is the same few files every build: index.html,
// assets/mirror.js, assets/mirror.css and the models and panorama in public/. The 3D lamp is lamp-school's, imported by path
// (../lamp-school/src/lamp/ from this folder); `three` is resolved from this package for those files too.
export default defineConfig({
  base: './',
  resolve: { dedupe: ['three'] },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: false,
    target: 'es2022',
    assetsInlineLimit: 0,
    chunkSizeWarningLimit: 1000,
    rollupOptions: {
      output: { entryFileNames: 'assets/mirror.js', chunkFileNames: 'assets/[name].js', assetFileNames: asset =>
        asset.names[0]?.startsWith('basis_transcoder.') ? 'assets/[name][extname]' : 'assets/mirror[extname]' },
    },
  },
  server: { host: '127.0.0.1', port: 5280, strictPort: true, fs: { allow: ['../..'] } },
});
