// Monaco, the editor inside VS Code, with only the features a read-only
// viewer needs, colored by TextMate grammars through Shiki so the tokens match
// what VS Code shows for the same theme file.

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
import { shikiToMonaco } from '@shikijs/monaco';
import terminalPro from './terminal-pro.json';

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

let themes;
let theme;
const highlighters = {};

function highlighterFor(id) {
  const engine = SAME_ON_BROWSER_ENGINE.has(id) || id === 'plaintext' ? 'javascript' : 'oniguruma';
  highlighters[engine] ??= createHighlighterCore({
    themes,
    langs: [],
    engine: engine === 'oniguruma' ? createOnigurumaEngine(import('shiki/wasm')) : createJavaScriptRegexEngine(),
  });
  return highlighters[engine];
}

/** Hands the highlighter's themes and loaded grammars to Monaco. */
function connect(highlighter) {
  shikiToMonaco(highlighter, monaco);
  // shikiToMonaco selects the first theme every time it runs.
  monaco.editor.setTheme(theme);
}

export async function startMonaco(themeId) {
  themes = [await (await fetch('themes/monokai.json')).json(), terminalPro];
  theme = themeId;
  for (const id of Object.keys(GRAMMARS)) monaco.languages.register({ id });
  connect(await highlighterFor('plaintext'));
  return monaco;
}

export function setTheme(themeId) {
  theme = themeId;
  monaco.editor.setTheme(theme);
}

/** Loads the grammar of a language the first time a file needs it. */
export async function useLanguage(id) {
  if (!GRAMMARS[id]) return;
  const highlighter = await highlighterFor(id);
  if (highlighter.getLoadedLanguages().includes(id)) return;
  await highlighter.loadLanguage(GRAMMARS[id]());
  connect(highlighter);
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
