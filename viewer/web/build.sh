#!/bin/sh
# Bundles the page into ../ui. Run from this directory.
set -e
rm -rf ../ui/themes ../ui/assets ../ui/app.js ../ui/app.css ../ui/editor.worker.js
node themes.mjs
npx esbuild src/app.js --bundle --format=esm --splitting --outdir=../ui --entry-names=[name] \
  --chunk-names=assets/[name]-[hash] --asset-names=assets/[name]-[hash] --minify --target=chrome120 \
  --loader:.json=json --loader:.ttf=file --log-level=warning
npx esbuild node_modules/monaco-editor/esm/vs/editor/editor.worker.js --bundle --format=esm \
  --outfile=../ui/editor.worker.js --minify --target=chrome120 --log-level=warning
