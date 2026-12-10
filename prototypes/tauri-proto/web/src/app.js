import '@vscode/codicons/dist/codicon.css';
import { useIcons, fileIcon, folderIcon, LANGUAGE_BY_EXTENSION } from './icons.js';
import { lanes, rowSvg } from './graph.js';

const $ = (selector) => document.querySelector(selector);
const esc = (text) => text.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const baseName = (path) => path.slice(path.lastIndexOf('/') + 1);
const dirName = (path) => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '');

const THEMES = [{ id: 'monokai', label: 'Monokai One Dark Vivid' }, { id: 'terminal-pro', label: 'Terminal Pro' }];
const STATUS_CLASS = { M: 'modified', A: 'added', D: 'deleted', R: 'renamed', U: 'untracked' };
// Which status a folder shows when its files have different ones. Same order as VS Code's git extension.
const STATUS_WEIGHT = { U: 7, A: 5, R: 5, D: 4, M: 2 };
const DIFF_SUFFIX = { staged: 'Index', changes: 'Working Tree' };

const state = {
  view: 'scm',
  collapsed: new Set(),
  expandedDirs: new Set(),
  selected: null,
  open: null,
  theme: 0,
  inline: false,
  hiddenLines: false,
  follow: false,
};

let repo;
// Monaco is most of the page's code. It loads after the first frame, and each
// editor is created the first time something needs it.
let editors;
let diffEditor;
let codeEditor;

function loadEditors() {
  editors ??= import('./monaco.js').then(async (module) => {
    const monaco = await module.startMonaco(THEMES[state.theme].id);
    return { ...module, monaco };
  });
  return editors;
}

// ---- sidebar rows ----------------------------------------------------------

function row({ key, depth, twistie, icon, name, description, status, dot, leafSpace = false }) {
  const pad = depth * 8;
  const twistieHtml = twistie
    ? `<div class="twistie codicon codicon-chevron-${twistie === 'open' ? 'down' : 'right'}" style="padding-left:${pad}px"></div>`
    : `<div class="twistie" style="width:${pad + (leafSpace ? 22 : 0)}px"></div>`;
  const guides = Array.from({ length: depth - 1 }, (_, i) => `<i class="guide" style="left:${16 + i * 8}px"></i>`).join('');
  const statusClass = status ? ` git-${STATUS_CLASS[status]}` : '';
  return `<div class="row${statusClass}${state.selected === key ? ' selected' : ''}" data-key="${esc(key)}">${guides}${twistieHtml}
    <div class="label">${icon ? `<img class="icon" src="${icon}" alt="">` : ''}<span class="text"><span class="name">${name}</span>${description ? `<span class="description">${esc(description)}</span>` : ''}</span></div>
    ${status && dot ? '<span class="badge-dot codicon codicon-circle-filled"></span>' : ''}${status && !dot ? `<span class="badge-letter">${status}</span>` : ''}</div>`;
}

function paneHeader(id, title) {
  const open = !state.collapsed.has(id);
  return `<div class="pane-header" data-pane="${id}"><div class="codicon codicon-chevron-${open ? 'down' : 'right'}"></div><h3>${esc(title)}</h3></div>`;
}

// ---- Source Control view ---------------------------------------------------

function changeGroup(id, title, list) {
  if (!list.length) return '';
  const open = !state.collapsed.has(id);
  const header = `<div class="row group" data-group="${id}"><div class="twistie codicon codicon-chevron-${open ? 'down' : 'right'}" style="padding-left:8px"></div>
    <div class="label"><span class="text"><span class="name">${title}</span></span></div><span class="count">${list.length}</span></div>`;
  const byPath = [...list].sort((a, b) => (a.path < b.path ? -1 : 1));
  const rows = open ? byPath.map((change) => row({
    key: `${id}:${change.path}`, depth: 2, icon: fileIcon(baseName(change.path)),
    name: esc(baseName(change.path)), description: dirName(change.path), status: change.status,
  })).join('') : '';
  return header + rows;
}

function graphRows() {
  return lanes(repo.commits).map((item, index) => {
    const { commit } = item;
    const head = index === 0;
    const badge = head ? `<div class="ref"><span class="codicon codicon-target"></span><span>${esc(repo.branch)}</span></div>` : '';
    return `<div class="row history${head ? ' current' : ''}${state.selected === `commit:${commit.id}` ? ' selected' : ''}" data-key="commit:${commit.id}">
      ${rowSvg(item, head)}<div class="label"><span class="text"><span class="name">${esc(commit.subject)}</span><span class="description">${esc(commit.author)}</span></span></div>${badge}</div>`;
  }).join('');
}

function scmView() {
  const changesOpen = !state.collapsed.has('pane:changes');
  const graphOpen = !state.collapsed.has('pane:graph');
  return `<div class="pane${changesOpen ? ' open' : ''}">${paneHeader('pane:changes', 'Changes')}
      ${changesOpen ? `<div class="pane-body">${changeGroup('staged', 'Staged Changes', repo.staged)}${changeGroup('changes', 'Changes', repo.changes)}</div>` : ''}</div>
    <div class="pane${graphOpen ? ' open' : ''}">${paneHeader('pane:graph', 'Graph')}
      ${graphOpen ? `<div class="pane-body">${graphRows()}</div>` : ''}</div>`;
}

// ---- Explorer --------------------------------------------------------------

function buildTree() {
  const root = { dirs: new Map(), files: [] };
  for (const path of Object.keys(repo.files)) {
    const parts = path.split('/');
    let node = root;
    for (const part of parts.slice(0, -1)) {
      if (!node.dirs.has(part)) node.dirs.set(part, { dirs: new Map(), files: [] });
      node = node.dirs.get(part);
    }
    node.files.push(parts.at(-1));
  }
  return root;
}

function statusOf(path) {
  return repo.changes.find((c) => c.path === path)?.status ?? repo.staged.find((c) => c.path === path)?.status;
}

function folderStatus(prefix) {
  let best;
  for (const change of [...repo.changes, ...repo.staged]) {
    if (!change.path.startsWith(`${prefix}/`) || !(change.path in repo.files)) continue;
    if (!best || STATUS_WEIGHT[change.status] > STATUS_WEIGHT[best]) best = change.status;
  }
  return best;
}

function explorerRows(node, prefix, depth) {
  let html = '';
  for (const first of [...node.dirs.keys()].sort()) {
    // A folder whose only child is another folder shares one row with it, as in VS Code.
    const names = [first];
    let dir = node.dirs.get(first);
    while (dir.files.length === 0 && dir.dirs.size === 1) {
      const [only] = dir.dirs.keys();
      names.push(only);
      dir = dir.dirs.get(only);
    }
    const path = prefix + names.join('/');
    const open = state.expandedDirs.has(path);
    html += row({
      key: `dir:${path}`, depth, twistie: open ? 'open' : 'closed', icon: folderIcon(names.at(-1), open),
      name: names.map(esc).join('<span class="separator">/</span>'), status: folderStatus(path), dot: true,
    });
    if (open) html += explorerRows(dir, `${path}/`, depth + 1);
  }
  for (const name of node.files.sort()) {
    const path = prefix + name;
    html += row({ key: `file:${path}`, depth, icon: fileIcon(name), name: esc(name), status: statusOf(path), leafSpace: true });
  }
  return html;
}

function explorerView() {
  const open = !state.collapsed.has('pane:files');
  return `<div class="pane${open ? ' open' : ''}">${paneHeader('pane:files', repo.repo)}
    ${open ? `<div class="pane-body">${explorerRows(buildTree(), '', 1)}</div>` : ''}</div>`;
}

// ---- editor area -----------------------------------------------------------

function action(id, icon, title, checked = false) {
  return `<a class="action codicon codicon-${icon}${checked ? ' checked' : ''}" data-action="${id}" title="${title}"></a>`;
}

function renderEditorChrome() {
  const { open } = state;
  $('#editor').classList.toggle('empty', !open);
  if (!open) return;
  const name = baseName(open.path);
  const title = open.kind === 'diff' ? `${name} (${open.status === 'U' ? 'Untracked' : open.status === 'D' ? 'Deleted' : DIFF_SUFFIX[open.group]})` : name;
  const statusClass = open.status ? ` git-${STATUS_CLASS[open.status]}` : '';
  $('#tabs').innerHTML = `<div class="tab${statusClass}"><img class="icon" src="${fileIcon(name)}" alt=""><span class="name">${esc(title)}</span>
    ${open.status ? `<span class="badge-letter">${open.status}</span>` : ''}<a class="action codicon codicon-close" data-action="close" title="Close"></a></div>`;
  $('#actions').innerHTML = (open.kind === 'diff'
    ? action('previous', 'arrow-up', 'Previous Change') + action('next', 'arrow-down', 'Next Change')
      + action('hidden', 'map', 'Collapse Unchanged Regions', state.hiddenLines)
      + action('inline', state.inline ? 'diff-single' : 'diff-multiple', state.inline ? 'Side by Side View' : 'Inline View')
    : '') + action('follow', 'eye', 'Follow Mode', state.follow);
  const parts = open.path.split('/');
  $('#breadcrumbs').innerHTML = parts.map((part, i) => (i === parts.length - 1
    ? `<div class="crumb"><img class="icon" src="${fileIcon(part)}" alt="">${esc(part)}</div>`
    : `<div class="crumb">${esc(part)}<span class="codicon codicon-chevron-right"></span></div>`)).join('');
}

const models = [];

async function openDocument(open) {
  state.open = open;
  renderEditorChrome();
  renderStatusBar();
  const extension = open.path.slice(open.path.lastIndexOf('.') + 1).toLowerCase();
  const language = LANGUAGE_BY_EXTENSION[extension] ?? 'plaintext';
  const { monaco, useLanguage, recolorRemovedLines, EDITOR_OPTIONS, DIFF_OPTIONS } = await loadEditors();
  await useLanguage(language);
  if (state.open !== open) return;
  const stale = models.splice(0);
  const model = (text) => { const m = monaco.editor.createModel(text, language); models.push(m); return m; };
  $('#diff').hidden = open.kind !== 'diff';
  $('#code').hidden = open.kind !== 'file';
  // Each editor lets go of its models before they are disposed below.
  if (open.kind === 'diff') {
    diffEditor ??= monaco.editor.createDiffEditor($('#diff'), { ...DIFF_OPTIONS, renderSideBySide: !state.inline, hideUnchangedRegions: { enabled: state.hiddenLines } });
    const original = model(open.old);
    recolorRemovedLines(original);
    diffEditor.setModel({ original, modified: model(open.new) });
    codeEditor?.setModel(null);
  } else {
    codeEditor ??= monaco.editor.create($('#code'), EDITOR_OPTIONS);
    codeEditor.setModel(model(repo.files[open.path]));
    diffEditor?.setModel(null);
  }
  for (const m of stale) m.dispose();
}

function closeDocument() {
  state.open = null;
  diffEditor?.setModel(null);
  codeEditor?.setModel(null);
  for (const m of models.splice(0)) m.dispose();
  $('#diff').hidden = true;
  $('#code').hidden = true;
}

// ---- chrome ----------------------------------------------------------------

function renderActivityBar() {
  const count = repo.staged.length + repo.changes.length;
  const item = (view, icon, title, badge) => `<li class="${state.view === view ? 'checked' : ''}" data-view="${view}" title="${title}">
    <a class="codicon codicon-${icon}"></a>${badge ? `<span class="badge">${badge}</span>` : ''}</li>`;
  $('#activitybar').innerHTML = `<ul>${item('explorer', 'files', 'Explorer')}${item('scm', 'source-control', 'Source Control', count)}</ul>`;
}

function renderSidebar() {
  $('#sidebar-title').textContent = state.view === 'scm' ? 'Source Control' : 'Explorer';
  $('#sidebar-content').dataset.view = state.view;
  $('#sidebar-content').innerHTML = state.view === 'scm' ? scmView() : explorerView();
}

function renderStatusBar() {
  const dirty = (repo.changes.length ? '*' : '') + (repo.staged.length ? '+' : '');
  const language = state.open ? LANGUAGE_BY_EXTENSION[state.open.path.split('.').pop()] ?? 'Plain Text' : '';
  $('#statusbar').innerHTML = `<div class="items">
      <a class="item"><span class="codicon codicon-remote"></span>WSL: Ubuntu</a>
      <a class="item"><span class="codicon codicon-git-branch"></span>${esc(repo.branch)}${dirty}</a></div>
    <div class="items">${language ? `<a class="item">${language[0].toUpperCase()}${language.slice(1)}</a>` : ''}
      <a class="item" data-action="theme" title="Switch Theme"><span class="codicon codicon-color-mode"></span>${THEMES[state.theme].label}</a></div>`;
}

function applyTheme() {
  document.body.className = `theme-${THEMES[state.theme].id}`;
  editors?.then(({ setTheme }) => setTheme(THEMES[state.theme].id));
}

/** Tells the benchmark script that a moment was reached, once it is painted. */
function mark(name) {
  return new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => {
    window.__TAURI__?.core.invoke('mark', { name });
    done();
  })));
}

// ---- events ----------------------------------------------------------------

function onSidebarClick(event) {
  const pane = event.target.closest('[data-pane]');
  const group = event.target.closest('[data-group]');
  const toggled = pane?.dataset.pane ?? group?.dataset.group;
  if (toggled) {
    state.collapsed.has(toggled) ? state.collapsed.delete(toggled) : state.collapsed.add(toggled);
    return renderSidebar();
  }
  const key = event.target.closest('[data-key]')?.dataset.key;
  if (!key) return;
  state.selected = key;
  const [kind, value] = [key.slice(0, key.indexOf(':')), key.slice(key.indexOf(':') + 1)];
  if (kind === 'dir') state.expandedDirs.has(value) ? state.expandedDirs.delete(value) : state.expandedDirs.add(value);
  renderSidebar();
  if (kind === 'staged' || kind === 'changes') {
    const change = repo[kind].find((c) => c.path === value);
    openDocument({ kind: 'diff', group: kind, ...change });
  } else if (kind === 'file') {
    openDocument({ kind: 'file', path: value, status: statusOf(value) });
  }
}

const ACTIONS = {
  close: closeDocument,
  previous: () => diffEditor.goToDiff('previous'),
  next: () => diffEditor.goToDiff('next'),
  hidden: () => { state.hiddenLines = !state.hiddenLines; diffEditor.updateOptions({ hideUnchangedRegions: { enabled: state.hiddenLines } }); },
  inline: () => { state.inline = !state.inline; diffEditor.updateOptions({ renderSideBySide: !state.inline }); },
  follow: () => { state.follow = !state.follow; },
  theme: () => { state.theme = (state.theme + 1) % THEMES.length; applyTheme(); },
};

function onAction(event) {
  const id = event.target.closest('[data-action]')?.dataset.action;
  if (!id) return;
  ACTIONS[id]();
  renderEditorChrome();
  renderStatusBar();
}

function wireSash() {
  const sash = $('#sash');
  sash.addEventListener('pointerdown', (down) => {
    sash.setPointerCapture(down.pointerId);
    const start = $('#sidebar').offsetWidth - down.clientX;
    const move = (e) => { $('#sidebar').style.width = `${Math.min(Math.max(start + e.clientX, 170), 700)}px`; };
    sash.addEventListener('pointermove', move);
    sash.addEventListener('pointerup', () => sash.removeEventListener('pointermove', move), { once: true });
  });
}

async function main() {
  repo = await (await fetch('fixture.json')).json();
  useIcons(repo.icons);
  for (const path of ['crates', 'crates/agent/src']) state.expandedDirs.add(path);
  document.title = `${repo.repo} — ${repo.branch}`;
  renderActivityBar();
  renderSidebar();
  renderStatusBar();

  $('#activitybar').addEventListener('click', (event) => {
    const view = event.target.closest('[data-view]')?.dataset.view;
    if (!view) return;
    state.view = view;
    renderActivityBar();
    renderSidebar();
  });
  $('#sidebar-content').addEventListener('click', onSidebarClick);
  $('#editor').addEventListener('click', onAction);
  $('#statusbar').addEventListener('click', onAction);
  wireSash();

  const first = repo.changes.find((c) => c.status === 'M') ?? repo.changes[0];
  if (first) state.selected = `changes:${first.path}`;
  renderSidebar();
  await mark('first_frame');
  if (first) await openDocument({ kind: 'diff', group: 'changes', ...first });
  await mark('diff_shown');
}

main();
