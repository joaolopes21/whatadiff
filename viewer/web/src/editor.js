// The editor area: the Preview tab with a Diff or a file, read from the Agent.

import { ask, askAgain } from './agent.js';
import { fileIcon } from './icons.js';
import { languageOf } from './languages.js';
import { $, esc, baseName, state, THEMES, STATUS_CLASS } from './store.js';

const DIFF_SUFFIX = { staged: 'Index', changes: 'Working Tree' };
const REV_LABEL = { HEAD: 'HEAD', index: 'Index', worktree: 'Working Tree' };
const MISSING = { missing: true };
/** The files shown as a picture, by extension. */
const IMAGE_TYPE = {
  png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', avif: 'image/avif',
  bmp: 'image/bmp', ico: 'image/x-icon', svg: 'image/svg+xml',
};

// Monaco is most of the page's code. It loads after the first frame, and each
// editor is created the first time something needs it.
let editors;
let diffEditor;
let codeEditor;
const models = [];
/** What the editors show now: the document and the content read for it. */
let shown;
let onChange = () => {};

/** `listener` runs whenever the open document or its options change. */
export function initEditor(listener) {
  onChange = listener;
}

/**
 * Loads Monaco ahead of the first click, which would otherwise wait for it,
 * and gets the grammar of each of these files ready by running it over the file.
 */
export async function warmLanguages(paths) {
  const { warmLanguage } = await loadEditors();
  for (const path of paths) {
    const content = await ask('read', { path, rev: 'worktree' });
    if (content.text) await warmLanguage(languageOf(baseName(path)), content.text);
  }
}

function loadEditors() {
  editors ??= import('./monaco.js').then(async (module) => {
    const monaco = await module.startMonaco(THEMES[state.theme].id);
    return { ...module, monaco };
  });
  return editors;
}

export function applyEditorTheme() {
  editors?.then(({ setTheme }) => setTheme(THEMES[state.theme].id));
}

/** The versions a document compares, old then new. A file has one. */
function sides(open) {
  if (open.kind === 'file') return [{ path: open.path, rev: 'worktree' }];
  const old = open.from ?? open.path;
  if (open.group === 'staged') return [{ path: old, rev: 'HEAD' }, { path: open.path, rev: 'index' }];
  if (open.group === 'changes') return [{ path: old, rev: 'index' }, { path: open.path, rev: 'worktree' }];
  return [open.parent && { path: old, rev: open.parent }, { path: open.path, rev: open.commit }];
}

const imageType = (path) => IMAGE_TYPE[path.slice(path.lastIndexOf('.') + 1).toLowerCase()];
const isSvg = (open) => imageType(open.path) === IMAGE_TYPE.svg;
/** An SVG is also text, and the user may ask for its source. */
export const asImage = (open) => Boolean(imageType(open.path)) && !(isSvg(open) && state.svgSource);

const read = (open) => Promise.all(sides(open).map((side, index) => (side
  ? askAgain(`open:${index}`, 'read', { ...side, force: Boolean(open.force), raw: asImage(open) })
  : MISSING)));

const sameDocument = (a, b) => a && b && a.kind === b.kind && a.path === b.path && a.group === b.group && a.commit === b.commit;

function size(bytes) {
  if (bytes === undefined) return 'none';
  return bytes < 1024 ? `${bytes} B` : bytes < 1 << 20 ? `${(bytes / 1024).toFixed(1)} KB` : `${(bytes / (1 << 20)).toFixed(1)} MB`;
}

/** What to show in place of the text, when the text is not shown. */
function notice(open, contents) {
  if (open.submodule) return { text: 'This Change is a submodule. Its content is not shown.' };
  if (contents.some((c) => c.binary !== undefined)) {
    return { text: `Binary file. ${contents.map((c) => size(c.binary)).join(' → ')}` };
  }
  const large = contents.find((c) => c.large !== undefined);
  return large && { text: `This file is large (${size(large.large)}), so it was not loaded.`, action: 'Load Anyway' };
}

function title(open) {
  const name = baseName(open.path);
  if (open.kind !== 'diff') return name;
  if (open.group === 'commit') return `${name} (${open.commit.slice(0, 7)})`;
  return `${name} (${open.status === 'U' ? 'Untracked' : open.status === 'D' ? 'Deleted' : DIFF_SUFFIX[open.group]})`;
}

function action(id, icon, label, checked = false) {
  return `<a class="action codicon codicon-${icon}${checked ? ' checked' : ''}" data-action="${id}" title="${label}"></a>`;
}

function renderChrome() {
  const { open } = state;
  $('#editor').classList.toggle('empty', !open);
  if (open) {
    const name = baseName(open.path);
    const statusClass = open.status ? ` git-${STATUS_CLASS[open.status]}` : '';
    $('#tabs').innerHTML = `<div class="tab${statusClass}"><img class="icon" src="${fileIcon(name)}" alt=""><span class="name">${esc(title(open))}</span>
      ${open.status ? `<span class="badge-letter">${open.status}</span>` : ''}<a class="action codicon codicon-close" data-action="close" title="Close"></a></div>`;
    $('#actions').innerHTML = (isSvg(open) ? action('source', state.svgSource ? 'open-preview' : 'code', state.svgSource ? 'Show Image' : 'Show Source') : '')
      + (open.kind === 'diff' && !asImage(open)
      ? action('previous', 'arrow-up', 'Previous Change') + action('next', 'arrow-down', 'Next Change')
        + action('hidden', 'map', 'Collapse Unchanged Regions', state.hiddenLines)
        + action('inline', state.inline ? 'diff-single' : 'diff-multiple', state.inline ? 'Side by Side View' : 'Inline View')
      : '') + action('follow', 'eye', 'Follow Mode', state.follow);
    const parts = open.path.split('/');
    $('#breadcrumbs').innerHTML = parts.map((part, i) => (i === parts.length - 1
      ? `<div class="crumb"><img class="icon" src="${fileIcon(part)}" alt="">${esc(part)}</div>`
      : `<div class="crumb">${esc(part)}<span class="codicon codicon-chevron-right"></span></div>`)).join('');
  }
  onChange();
}

function reveal(monaco, place) {
  if (!place || !codeEditor) return;
  const range = new monaco.Range(place.line, place.column, place.line, place.column + place.length);
  codeEditor.setSelection(range);
  codeEditor.revealRangeInCenterIfOutsideViewport(range);
}

function clearEditors() {
  diffEditor?.setModel(null);
  codeEditor?.setModel(null);
  for (const model of models.splice(0)) model.dispose();
  $('#diff').hidden = true;
  $('#code').hidden = true;
  $('#image').hidden = true;
}

/** One version of an image, with what is known of it below. */
function imageSide(side, content) {
  if (!side || content.missing) return '<div class="image-side absent"></div>';
  const rev = REV_LABEL[side.rev] ?? esc(side.rev.slice(0, 7));
  const bytes = content.bytes.length / 4 * 3 - content.bytes.match(/=*$/)[0].length;
  return `<div class="image-side"><div class="image-frame"><img src="data:${imageType(side.path)};base64,${content.bytes}" alt=""></div>
    <div class="image-caption"><span>${rev}</span><span class="dimensions"></span><span>${size(bytes)}</span></div></div>`;
}

function showImages(open, contents) {
  clearEditors();
  const view = $('#image');
  view.hidden = false;
  view.innerHTML = sides(open).map((side, index) => imageSide(side, contents[index])).join('');
  for (const image of view.querySelectorAll('img')) {
    const side = image.closest('.image-side');
    image.addEventListener('load', () => { side.querySelector('.dimensions').textContent = `${image.naturalWidth}x${image.naturalHeight}`; });
    image.addEventListener('error', () => { side.querySelector('.image-frame').innerHTML = '<p>This image could not be shown.</p>'; });
  }
}

// How long coloring may hold a document back, in ms. Past it the rest is left
// to Monaco, so a huge file still opens at once.
const COLOR_BUDGET_MS = 12;
const COLOR_STEP_LINES = 40;

/**
 * Colors a model's lines up to `through` before it is drawn. Monaco draws a
 * new text plain and colors it some frames later, which shows as a flash.
 */
function colorAhead(model, through) {
  const last = Math.min(model.getLineCount(), through);
  const deadline = performance.now() + COLOR_BUDGET_MS;
  for (let line = 0; line < last && performance.now() < deadline;) {
    line = Math.min(last, line + COLOR_STEP_LINES);
    model.tokenization.forceTokenization(line);
  }
}

/** How many lines fit in the editor area, and a few more for the first scroll. */
const screenLines = (lineHeight) => Math.ceil($('.editor-body').clientHeight / lineHeight) + 20;

async function display(open, contents) {
  const blocked = notice(open, contents);
  $('#notice').hidden = !blocked;
  if (blocked) {
    clearEditors();
    $('#notice').innerHTML = `<p>${esc(blocked.text)}</p>${blocked.action ? `<a class="button" data-action="force">${blocked.action}</a>` : ''}`;
    shown = { open, contents };
    return;
  }
  if (asImage(open)) {
    showImages(open, contents);
    shown = { open, contents };
    return;
  }
  const language = languageOf(baseName(open.path));
  const { monaco, useLanguage, recolorRemovedLines, EDITOR_OPTIONS, DIFF_OPTIONS } = await loadEditors();
  await useLanguage(language);
  if (state.open !== open) return;
  const texts = contents.map((content) => content.text ?? '');

  if (sameDocument(shown?.open, open) && shown.text) {
    // The repo changed under an open document. Its text is replaced in
    // place, and the view stays where the user left it.
    const editor = open.kind === 'diff' ? diffEditor : codeEditor;
    const view = editor.saveViewState();
    const bottom = (open.kind === 'diff' ? diffEditor.getModifiedEditor() : codeEditor).getVisibleRanges().at(-1)?.endLineNumber ?? 0;
    models.forEach((model, index) => {
      if (model.getValue() === texts[index]) return;
      model.setValue(texts[index]);
      colorAhead(model, bottom + screenLines(EDITOR_OPTIONS.lineHeight));
    });
    editor.restoreViewState(view);
  } else {
    const stale = models.splice(0);
    const through = (open.place?.line ?? 0) + screenLines(EDITOR_OPTIONS.lineHeight);
    const model = (text) => {
      const created = monaco.editor.createModel(text, language);
      colorAhead(created, through);
      models.push(created);
      return created;
    };
    $('#diff').hidden = open.kind !== 'diff';
    $('#code').hidden = open.kind !== 'file';
    $('#image').hidden = true;
    // Each editor lets go of its models before they are disposed below.
    if (open.kind === 'diff') {
      diffEditor ??= monaco.editor.createDiffEditor($('#diff'), { ...DIFF_OPTIONS, renderSideBySide: !state.inline, hideUnchangedRegions: { enabled: state.hiddenLines } });
      const original = model(texts[0]);
      recolorRemovedLines(original);
      diffEditor.setModel({ original, modified: model(texts[1]) });
      codeEditor?.setModel(null);
    } else {
      codeEditor ??= monaco.editor.create($('#code'), EDITOR_OPTIONS);
      codeEditor.setModel(model(texts[0]));
      diffEditor?.setModel(null);
    }
    for (const m of stale) m.dispose();
  }
  if (open.kind === 'file') reveal(monaco, open.place);
  shown = { open, contents, text: true };
}

function showError(error) {
  clearEditors();
  $('#notice').hidden = false;
  $('#notice').innerHTML = `<p>${esc(error.message)}</p>`;
  shown = undefined;
}

/**
 * Opens a document in the Preview tab:
 *   { kind: 'file', path, status, place }               a file of the working tree
 *   { kind: 'diff', group: 'staged' | 'changes', ...change }
 *   { kind: 'diff', group: 'commit', commit, parent, ...change }
 */
export async function openDocument(open) {
  state.open = open;
  if (open.group !== 'commit' && open.status !== 'D') {
    state.recent = [open.path, ...state.recent.filter((path) => path !== open.path)].slice(0, 20);
  }
  renderChrome();
  try {
    const contents = await read(open);
    if (state.open === open) await display(open, contents);
  } catch (error) {
    if (state.open === open) showError(error);
  }
}

/** Reads the open document again, after the repo changed. */
export async function refreshOpen() {
  const open = state.open;
  if (!open || open.group === 'commit') return;
  try {
    const contents = await read(open);
    if (state.open !== open) return;
    if (open.kind === 'file' && contents[0].missing) return closeDocument();
    // The Agent sends an answer again only when it changed.
    if (shown?.open === open && contents.every((content, index) => content === shown.contents[index])) return;
    await display(open, contents);
  } catch (error) {
    if (state.open === open) showError(error);
  }
}

export function closeDocument() {
  state.open = null;
  shown = undefined;
  clearEditors();
  $('#notice').hidden = true;
  renderChrome();
}

/** The editor that has the cursor, or the main one of the open document. */
function activeEditor() {
  if (!shown?.text) return undefined;
  if (shown.open.kind === 'file') return codeEditor;
  const original = diffEditor.getOriginalEditor();
  return original.hasTextFocus() ? original : diffEditor.getModifiedEditor();
}

/** Opens Monaco's find box on the open document (Ctrl+F). */
export function findInDocument() {
  const editor = activeEditor();
  if (!editor) return;
  editor.focus();
  editor.trigger('keyboard', 'actions.find');
}

/** The text selected in the open document, when it is on one line. */
export function selectedText() {
  const editor = activeEditor();
  const selection = editor?.getSelection();
  if (!selection || selection.isEmpty() || selection.startLineNumber !== selection.endLineNumber) return '';
  return editor.getModel().getValueInRange(selection);
}

const ACTIONS = {
  close: closeDocument,
  previous: () => diffEditor.goToDiff('previous'),
  next: () => diffEditor.goToDiff('next'),
  hidden: () => { state.hiddenLines = !state.hiddenLines; diffEditor.updateOptions({ hideUnchangedRegions: { enabled: state.hiddenLines } }); },
  inline: () => { state.inline = !state.inline; diffEditor.updateOptions({ renderSideBySide: !state.inline }); },
  follow: () => { state.follow = !state.follow; },
  source: () => { state.svgSource = !state.svgSource; openDocument({ ...state.open }); },
  force: () => openDocument({ ...state.open, force: true }),
};

export function onEditorClick(event) {
  const id = event.target.closest('[data-action]')?.dataset.action;
  if (!ACTIONS[id]) return;
  ACTIONS[id]();
  if (!['close', 'force', 'source'].includes(id)) renderChrome();
}
