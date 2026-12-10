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
import { shikiToMonaco } from '@shikijs/monaco';
import terminalPro from './terminal-pro.json';

self.MonacoEnvironment = {
  getWorker: () => new Worker(new URL('./editor.worker.js', import.meta.url), { type: 'module' }),
};

const GRAMMARS = {
  rust: () => import('@shikijs/langs/rust'),
  markdown: () => import('@shikijs/langs/markdown'),
  toml: () => import('@shikijs/langs/toml'),
  json: () => import('@shikijs/langs/json'),
  javascript: () => import('@shikijs/langs/javascript'),
  typescript: () => import('@shikijs/langs/typescript'),
  tsx: () => import('@shikijs/langs/tsx'),
  jsx: () => import('@shikijs/langs/jsx'),
  css: () => import('@shikijs/langs/css'),
  html: () => import('@shikijs/langs/html'),
  yaml: () => import('@shikijs/langs/yaml'),
  shellscript: () => import('@shikijs/langs/shellscript'),
  python: () => import('@shikijs/langs/python'),
};

let highlighter;

export async function startMonaco() {
  const monokai = await (await fetch('themes/monokai.json')).json();
  highlighter = await createHighlighterCore({
    themes: [monokai, terminalPro],
    langs: [],
    engine: createOnigurumaEngine(import('shiki/wasm')),
  });
  for (const id of Object.keys(GRAMMARS)) monaco.languages.register({ id });
  shikiToMonaco(highlighter, monaco);
  return monaco;
}

/** Loads the grammar of a language the first time a file needs it. */
export async function useLanguage(id) {
  if (!GRAMMARS[id] || highlighter.getLoadedLanguages().includes(id)) return;
  await highlighter.loadLanguage(GRAMMARS[id]());
  shikiToMonaco(highlighter, monaco);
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
