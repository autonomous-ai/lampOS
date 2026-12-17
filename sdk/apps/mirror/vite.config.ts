import { createHash } from 'node:crypto';
import { defineConfig } from 'vite';

// Mirror is built into dist/, which pai-bridge embeds and serves at http://<lamp>:8765/ (dist/ is committed, so the
// Rust build needs no Node). Everything is bundled and nothing is fetched from a CDN or the internet: a hackathon
// network may block them. The file names carry no hash, so dist/ is the same few files every build: index.html,
// assets/mirror.js, assets/mirror.css and the models and panorama in public/. The 3D lamp is lamp-school's, imported by path
// (../lamp-school/src/lamp/ from this folder); `three` is resolved from this package for those files too.
export default defineConfig({
  base: './',
  // The bridge embeds fixed filenames. A content key also invalidates older
  // simulator caches without interrupting a running program.
  plugins: [{
    name: 'mirror-asset-version',
    transformIndexHtml: {
      order: 'post',
      handler(html, { bundle }) {
        if (!bundle) return html;
        return html.replace(/assets\/mirror\.(?:css|js)\b/g, path => {
          const file = bundle[path];
          if (!file) return path;
          const data = file.type === 'asset' ? file.source : file.code;
          return path + '?v=' + createHash('sha256').update(data).digest('hex').slice(0, 12);
        });
      },
    },
  }],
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
