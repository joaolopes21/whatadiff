// Shows whether a grammar gives the same colors on the browser's regex engine
// as on Oniguruma, the engine VS Code uses. A grammar that differs on any
// line belongs in NEEDS_ONIGURUMA in src/monaco.js.
// usage: node check-engines.mjs <language> <file>...
import fs from 'node:fs';
import { createHighlighterCore } from 'shiki/core';
import { createOnigurumaEngine } from 'shiki/engine/oniguruma';
import { createJavaScriptRegexEngine } from 'shiki/engine/javascript';

const [lang, ...files] = process.argv.slice(2);
const ui = new URL('../ui/', import.meta.url);
const themes = [JSON.parse(fs.readFileSync(new URL('themes/monokai.json', ui), 'utf8')), JSON.parse(fs.readFileSync(new URL('./src/terminal-pro.json', import.meta.url), 'utf8'))];
const langs = [(await import(`@shikijs/langs/${lang}`)).default];
const [oniguruma, javascript] = await Promise.all([createOnigurumaEngine(import('shiki/wasm')), createJavaScriptRegexEngine()]
  .map((engine) => createHighlighterCore({ themes, langs, engine })));

// Past this length a line can hit the tokenizer's time limit, which cuts it
// at a different place on every run, on either engine.
const LONGEST_LINE = 2000;
let lines = 0;
let differ = 0;
for (const file of files) {
  const code = fs.readFileSync(file, 'utf8').split('\n').filter((line) => line.length <= LONGEST_LINE).join('\n');
  for (const theme of themes) {
    const expected = oniguruma.codeToTokensBase(code, { lang, theme: theme.name });
    const actual = javascript.codeToTokensBase(code, { lang, theme: theme.name });
    expected.forEach((line, i) => {
      lines++;
      if (JSON.stringify(line) === JSON.stringify(actual[i])) return;
      if (differ++ < 3) console.log(`  ${file}:${i + 1} ${line.map((token) => token.content).join('').slice(0, 100)}`);
    });
  }
}
console.log(`${lang}: ${lines} lines compared, ${differ} differ`);
process.exitCode = differ ? 1 : 0;
