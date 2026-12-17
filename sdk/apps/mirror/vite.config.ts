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
    // Version the entire module graph together. A lazy chunk can import
    // the entry again, and a different URL would start Mirror twice.
    generateBundle: {
      order: 'post',
      handler(_, bundle) {
        const index = bundle['index.html'];
        if (index?.type !== 'asset' || typeof index.source !== 'string') return;
        const hash = createHash('sha256');
        for (const name of Object.keys(bundle).sort()) {
          const file = bundle[name];
          if (file.type === 'chunk') hash.update(name).update(file.code);
        }
        const version = '?v=' + hash.digest('hex').slice(0, 12);
        for (const file of Object.values(bundle)) {
          if (file.type !== 'chunk') continue;
          for (const dep of [...file.imports, ...file.dynamicImports]) {
            if (!bundle[dep]) continue;
            const url = './' + dep.slice('assets/'.length);
            file.code = file.code.replaceAll(JSON.stringify(url), JSON.stringify(url + version));
          }
        }
        index.source = index.source.replace('assets/mirror.js', 'assets/mirror.js' + version);
        const css = bundle['assets/mirror.css'];
        if (css?.type === 'asset') {
          const key = createHash('sha256').update(css.source).digest('hex').slice(0, 12);
          index.source = index.source.replace('assets/mirror.css', 'assets/mirror.css?v=' + key);
        }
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
