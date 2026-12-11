// Monaco, the editor inside VS Code, with only the features a read-only
// viewer needs, colored by TextMate grammars through Shiki so the tokens match
// what VS Code shows for the same theme file.
//
// Shiki works out the color and the style of every token. Monaco wants a scope
// name for each token and looks its color up in the theme, so the name given
// here is just that color and style, and the theme has one rule for each.
// Shiki's own package for Monaco looks for a theme rule with the same color
// and style instead. A token that takes its color from one rule and its italic
// from another has no such rule, and was drawn black.

import * as monaco from 'monaco-editor/editor/editor.api.js';
import 'monaco-editor/editor/browser/widget/codeEditor/codeEditorWidget.js';
import 'monaco-editor/editor/browser/widget/diffEditor/diffEditor.contribution.js';
import 'monaco-editor/editor/contrib/clipboard/browser/clipboard.js';
import 'monaco-editor/editor/contrib/bracketMatching/browser/bracketMatching.js';
import 'monaco-editor/editor/contrib/folding/browser/folding.js';
import 'monaco-editor/editor/contrib/stickyScroll/browser/stickyScrollContribution.js';
import 'monaco-editor/editor/contrib/wordHighlighter/browser/wordHighlighter.js';
import 'monaco-editor/features/find/register.js';
import { createHighlighterCore } from 'shiki/core';
import { createOnigurumaEngine } from 'shiki/engine/oniguruma';
import { createJavaScriptRegexEngine } from 'shiki/engine/javascript';
import { EncodedTokenMetadata, INITIAL } from '@shikijs/vscode-textmate';

// The worker computes the diff. Its file sits beside index.html, not beside
// this module, which the bundler places in assets/.
self.MonacoEnvironment = {
  getWorker: () => new Worker(new URL('editor.worker.js', document.baseURI), { type: 'module' }),
};

const GRAMMARS = {
  rust: () => import('@shikijs/langs/rust'),
  markdown: () => import('@shikijs/langs/markdown'),
  toml: () => import('@shikijs/langs/toml'),
  json: () => import('@shikijs/langs/json'),
  jsonc: () => import('@shikijs/langs/jsonc'),
  javascript: () => import('@shikijs/langs/javascript'),
  typescript: () => import('@shikijs/langs/typescript'),
  tsx: () => import('@shikijs/langs/tsx'),
  jsx: () => import('@shikijs/langs/jsx'),
  css: () => import('@shikijs/langs/css'),
  scss: () => import('@shikijs/langs/scss'),
  less: () => import('@shikijs/langs/less'),
  html: () => import('@shikijs/langs/html'),
  vue: () => import('@shikijs/langs/vue'),
  svelte: () => import('@shikijs/langs/svelte'),
  yaml: () => import('@shikijs/langs/yaml'),
  shellscript: () => import('@shikijs/langs/shellscript'),
  python: () => import('@shikijs/langs/python'),
  go: () => import('@shikijs/langs/go'),
  java: () => import('@shikijs/langs/java'),
  kotlin: () => import('@shikijs/langs/kotlin'),
  c: () => import('@shikijs/langs/c'),
  cpp: () => import('@shikijs/langs/cpp'),
  csharp: () => import('@shikijs/langs/csharp'),
  php: () => import('@shikijs/langs/php'),
  ruby: () => import('@shikijs/langs/ruby'),
  swift: () => import('@shikijs/langs/swift'),
  lua: () => import('@shikijs/langs/lua'),
  sql: () => import('@shikijs/langs/sql'),
  xml: () => import('@shikijs/langs/xml'),
  powershell: () => import('@shikijs/langs/powershell'),
  bat: () => import('@shikijs/langs/bat'),
  ini: () => import('@shikijs/langs/ini'),
  diff: () => import('@shikijs/langs/diff'),
  graphql: () => import('@shikijs/langs/graphql'),
  bicep: () => import('@shikijs/langs/bicep'),
  terraform: () => import('@shikijs/langs/terraform'),
  proto: () => import('@shikijs/langs/proto'),
  docker: () => import('@shikijs/langs/docker'),
  make: () => import('@shikijs/langs/make'),
};

// VS Code runs grammars on the Oniguruma regex engine, a WASM module that
// costs about 7 MB once started. Shiki can also run them on the browser's own
// regex engine. A grammar uses that one only after check-engines.mjs showed
// the same colors from both on tens of thousands of lines. Markdown and
// shellscript were checked and differ. The rest were not checked yet.
const SAME_ON_BROWSER_ENGINE = new Set(['rust', 'toml', 'json', 'javascript', 'typescript', 'tsx', 'jsx', 'css', 'html', 'yaml', 'python']);

/** The id of the Theme in use. */
let theme;
const themeFiles = {};
/** One highlighter per regex engine, each with the colors of the Theme in use. */
const highlighters = {};

/** A Theme as VS Code stores it. themes.mjs and collect.mjs write these files. */
function themeFile(id) {
  themeFiles[id] ??= fetch(`themes/${id}.json`).then((response) => response.json());
  return themeFiles[id];
}

/** `#abc`, `#AABBCC` and `#aabbccdd` as Monaco's rules take them. Nothing for any other way to write a color. */
function hex(color) {
  let digits = String(color ?? '').replace(/^#/, '').toLowerCase();
  if (digits.length === 3 || digits.length === 4) digits = digits.replace(/./g, '$&$&');
  return /^([0-9a-f]{6}|[0-9a-f]{8})$/.test(digits) ? digits : undefined;
}

/** Points a highlighter at the Theme in use. */
async function tune(entry) {
  const id = theme;
  if (!entry.shiki.getLoadedThemes().includes(id)) await entry.shiki.loadTheme(await themeFile(id));
  entry.colors = entry.shiki.setTheme(id).colorMap.map(hex);
}

function engineOf(language) {
  return SAME_ON_BROWSER_ENGINE.has(language) || language === 'plaintext' ? 'javascript' : 'oniguruma';
}

function highlighterFor(language) {
  const engine = engineOf(language);
  highlighters[engine] ??= themeFile(theme).then(async (file) => {
    const shiki = await createHighlighterCore({
      themes: [file],
      langs: [],
      engine: engine === 'oniguruma' ? createOnigurumaEngine(import('shiki/wasm')) : createJavaScriptRegexEngine(),
    });
    const entry = { shiki, colors: [], ready: new Map() };
    await tune(entry);
    return entry;
  });
  return highlighters[engine];
}

// The styles of a token are four bits. This is each combination as Monaco names it.
const STYLES = Array.from({ length: 16 }, (_, bits) => ['italic', 'bold', 'underline', 'strikethrough'].filter((_style, bit) => bits & (1 << bit)).join(' '));

/** Gives Monaco the Theme in use: its editor colors, and one rule for each color and style a token can have. */
async function applyTheme() {
  const id = theme;
  const file = await themeFile(id);
  const entries = await Promise.all(Object.values(highlighters));
  await Promise.all(entries.map(tune));
  if (theme !== id) return;
  const colors = {};
  for (const [name, value] of Object.entries(file.colors ?? {})) if (hex(value)) colors[name] = `#${hex(value)}`;
  const rules = [{ token: '', foreground: hex(file.colors?.['editor.foreground']) ?? 'cccccc' }];
  for (const color of new Set(entries.flatMap((entry) => entry.colors))) {
    if (color) STYLES.forEach((fontStyle, bits) => rules.push({ token: `${color}.${bits}`, foreground: color, fontStyle }));
  }
  monaco.editor.defineTheme(id, { base: file.type === 'light' ? 'vs' : 'vs-dark', inherit: false, colors, rules });
  monaco.editor.setTheme(id);
}

/** Where a line's tokenization stopped, as Monaco keeps it between lines. */
class LineState {
  constructor(stack) {
    this.stack = stack;
  }

  clone() {
    return new LineState(this.stack);
  }

  equals(other) {
    return other instanceof LineState && this.stack.equals(other.stack);
  }
}

const LONGEST_LINE = 20000;
const LINE_TIME_LIMIT_MS = 500;

/** Colors a language's lines with the grammar its highlighter holds. */
function provideTokens(entry, language) {
  monaco.languages.setTokensProvider(language, {
    getInitialState: () => new LineState(INITIAL),
    tokenize(line, state) {
      if (line.length >= LONGEST_LINE) return { endState: state, tokens: [{ startIndex: 0, scopes: '' }] };
      const result = entry.shiki.getLanguage(language).tokenizeLine2(line, state.stack, LINE_TIME_LIMIT_MS);
      const tokens = [];
      for (let i = 0; i < result.tokens.length; i += 2) {
        const metadata = result.tokens[i + 1];
        const color = entry.colors[EncodedTokenMetadata.getForeground(metadata)] ?? '';
        tokens.push({ startIndex: result.tokens[i], scopes: `${color}.${Math.max(0, EncodedTokenMetadata.getFontStyle(metadata))}` });
      }
      return { endState: new LineState(result.ruleStack), tokens };
    },
  });
}

export async function startMonaco(themeId) {
  theme = themeId;
  for (const id of Object.keys(GRAMMARS)) monaco.languages.register({ id });
  await highlighterFor('plaintext');
  await applyTheme();
  return monaco;
}

export function setTheme(themeId) {
  theme = themeId;
  return applyTheme();
}

/** Loads the grammar of a language the first time a file needs it. */
export async function useLanguage(id) {
  if (!GRAMMARS[id]) return;
  const entry = await highlighterFor(id);
  // Two callers may ask for a language at once, and both wait for the one load.
  if (!entry.ready.has(id)) {
    entry.ready.set(id, (async () => {
      // A grammar that another one embeds, as HTML embeds CSS, is already loaded.
      if (!entry.shiki.getLoadedLanguages().includes(id)) await entry.shiki.loadLanguage(GRAMMARS[id]());
      provideTokens(entry, id);
    })());
  }
  await entry.ready.get(id);
}

const WARM_LINES = 300;

/**
 * Runs a language's grammar over some text of that language ahead of the
 * first click. Both regex engines prepare a pattern the first time it is
 * tried, so the first file of a language costs many times the next one:
 * 190 ms against 14 for 60 lines of JavaScript. This pays that while the
 * page is idle, a line at a time, so what the user does waits for one line
 * at most.
 */
export async function warmLanguage(id, text) {
  if (!GRAMMARS[id]) return;
  await useLanguage(id);
  const grammar = (await highlighterFor(id)).shiki.getLanguage(id);
  const lines = text.split('\n', WARM_LINES).filter((line) => line.length < LONGEST_LINE);
  let stack = INITIAL;
  let next = 0;
  await new Promise((resolve) => {
    const work = (idle) => {
      while (next < lines.length) {
        stack = grammar.tokenizeLine2(lines[next++], stack, LINE_TIME_LIMIT_MS).ruleStack;
        if (idle.timeRemaining() < 1) break;
      }
      if (next < lines.length) requestIdleCallback(work);
      else resolve();
    };
    requestIdleCallback(work);
  });
}

const TOKENIZATION_COMPLETE = 2;

/**
 * Works around a race in Monaco 0.58. The Inline layout draws removed lines
 * from the tokens the original model has at that moment, and draws them again
 * when tokens change and tokenization is complete. But Monaco marks it
 * complete only after the last change, so lines drawn before that stay
 * without colors. This announces one more change once it is complete.
 */
export function recolorRemovedLines(original) {
  const part = original.tokenization;
  let announced = false;
  original.onDidChangeTokens(() => setTimeout(() => {
    if (original.isDisposed()) return;
    const complete = part.backgroundTokenizationState === TOKENIZATION_COMPLETE;
    if (complete && !announced) part._emitModelTokensChangedEvent({ semanticTokensApplied: false, ranges: [] });
    announced = complete;
  }));
}

export const EDITOR_OPTIONS = {
  readOnly: true,
  domReadOnly: true,
  automaticLayout: true,
  fontFamily: '"JetBrains Mono", Consolas, "Courier New", monospace',
  fontSize: 14,
  lineHeight: 19,
  fontLigatures: false,
  renderLineHighlight: 'line',
  scrollbar: { verticalScrollbarSize: 14, horizontalScrollbarSize: 12 },
  contextmenu: false,
};

export const DIFF_OPTIONS = {
  ...EDITOR_OPTIONS,
  originalEditable: false,
  renderSideBySide: true,
  useInlineViewWhenSpaceIsLimited: true,
  renderMarginRevertIcon: false,
  renderGutterMenu: false,
  renderOverviewRuler: true,
  hideUnchangedRegions: { enabled: false },
  glyphMargin: false,
  lineDecorationsWidth: 18,
};
