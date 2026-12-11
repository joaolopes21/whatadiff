import '@vscode/codicons/dist/codicon.css';
import { connect, ask, askAgain } from './agent.js';
import { openDocument, closeDocument, refreshOpen, initEditor, onEditorClick, applyEditorTheme, findInDocument, selectedText, asImage, warmLanguages } from './editor.js';
import { explorerView, filesChanged, statusChanged, statusOf, lazyFolder } from './explorer.js';
import { loadIcons } from './icons.js';
import { languageOf, LANGUAGE_LABEL } from './languages.js';
import { quickOpen, pickTheme } from './quickopen.js';
import { scmView, timeSince } from './scm.js';
import { renderSearch, focusSearch, initSearch } from './search.js';
import { $, esc, baseName, repo, state, THEMES } from './store.js';

const { invoke } = window.__TAURI__.core;

const VIEWS = { explorer: ['files', 'Explorer'], search: ['search-large', 'Search'], scm: ['source-control', 'Source Control'] };
const LOG_PAGE = 200;
const OTHER_GROUP = { staged: 'changes', changes: 'staged' };
const byPath = (list) => [...list].sort((a, b) => (a.path < b.path ? -1 : 1));

let session;
/** Where each pane was scrolled to, kept while the sidebar is drawn again. */
const scroll = {};

// ---- chrome ----------------------------------------------------------------

function renderActivityBar() {
  const count = repo.staged.length + repo.changes.length + repo.merge.length;
  $('#activitybar').innerHTML = `<ul>${Object.entries(VIEWS).map(([view, [icon, title]]) => `<li class="${state.view === view ? 'checked' : ''}" data-view="${view}" title="${title}">
    <a class="codicon codicon-${icon}"></a>${view === 'scm' && count ? `<span class="badge">${count}</span>` : ''}</li>`).join('')}</ul>`;
}

function renderSidebar() {
  const content = $('#sidebar-content');
  for (const body of content.querySelectorAll('[data-scroll]')) scroll[body.dataset.scroll] = body.scrollTop;
  $('#sidebar-title').textContent = VIEWS[state.view][1];
  if (state.view === 'search') {
    if (content.dataset.view !== 'search') content.innerHTML = '';
    content.dataset.view = 'search';
    return renderSearch(content);
  }
  content.dataset.view = state.view;
  content.innerHTML = state.view === 'scm' ? scmView() : explorerView();
  for (const body of content.querySelectorAll('[data-scroll]')) body.scrollTop = scroll[body.dataset.scroll] ?? 0;
}

function renderStatusBar() {
  const dirty = (repo.changes.length ? '*' : '') + (repo.staged.length ? '+' : '');
  const language = state.open && !asImage(state.open) && languageOf(baseName(state.open.path));
  const label = language && (LANGUAGE_LABEL[language] ?? language[0].toUpperCase() + language.slice(1));
  const link = repo.connected
    ? `<a class="item" title="${esc(session.repo)}"><span class="codicon codicon-remote"></span>WSL: ${esc(session.distro)}</a>`
    : '<a class="item warning" data-action="reconnect" title="Connect to the Agent again"><span class="codicon codicon-debug-disconnect"></span>Disconnected</a>';
  $('#statusbar').innerHTML = `<div class="items">${link}
      <a class="item"><span class="codicon codicon-git-branch"></span>${esc(repo.branch)}${dirty}</a></div>
    <div class="items">${label ? `<a class="item">${label}</a>` : ''}
      <a class="item" data-action="theme" title="Select Color Theme"><span class="codicon codicon-color-mode"></span>${THEMES[state.theme].label}</a></div>`;
}

function showView(view) {
  state.view = view;
  renderActivityBar();
  renderSidebar();
}

/** Tells the benchmark script that a moment was reached, once it is painted. */
function mark(name) {
  return new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => {
    invoke('mark', { name });
    done();
  })));
}

// ---- what the user opens ---------------------------------------------------

const openChange = (group, change) => openDocument({ kind: 'diff', group, ...change });

function openFile(path, place) {
  return openDocument({ kind: 'file', path, status: statusOf(path), place });
}

async function toggleFolder(path) {
  if (state.expandedDirs.delete(path)) return;
  state.expandedDirs.add(path);
  if (!lazyFolder(path)) return;
  repo.lazy.set(path, await ask('list', { path }));
  filesChanged();
}

async function toggleCommit(id) {
  if (state.expandedCommits.delete(id)) return;
  state.expandedCommits.add(id);
  if (repo.commitChanges.has(id)) return;
  renderSidebar();
  const commit = repo.commits.find((c) => c.id === id);
  repo.commitChanges.set(id, await ask('commit', { commit: id, parent: commit.parents[0] }));
}

/** What a click on each kind of sidebar row does. The kind is the row key up to its first colon. */
const ROW_CLICK = {
  dir: toggleFolder,
  file: (path) => { openFile(path); },
  staged: (path) => { openChange('staged', repo.staged.find((c) => c.path === path)); },
  changes: (path) => { openChange('changes', repo.changes.find((c) => c.path === path)); },
  // A file in conflict is shown as it is in the working tree, with its markers.
  merge: (path) => { openDocument({ kind: 'file', path, status: '!' }); },
  changedir: (value) => { state.closedChangeDirs.delete(value) || state.closedChangeDirs.add(value); },
  commit: toggleCommit,
  commitfile: (value) => {
    const id = value.slice(0, value.indexOf(':'));
    const change = repo.commitChanges.get(id).find((c) => c.path === value.slice(id.length + 1));
    const parent = repo.commits.find((c) => c.id === id).parents[0];
    openDocument({ kind: 'diff', group: 'commit', commit: id, parent, ...change });
  },
};

async function onSidebarClick(event) {
  if (state.view === 'search') return;
  if (event.target.closest('[data-sidebar-action="changes-view"]')) {
    state.changesTree = !state.changesTree;
    localStorage.setItem('changes', state.changesTree ? 'tree' : 'list');
    return renderSidebar();
  }
  const toggled = event.target.closest('[data-pane]')?.dataset.pane ?? event.target.closest('[data-group]')?.dataset.group;
  if (toggled) {
    state.collapsed.has(toggled) ? state.collapsed.delete(toggled) : state.collapsed.add(toggled);
    return renderSidebar();
  }
  const key = event.target.closest('[data-key]')?.dataset.key;
  if (!key) return;
  state.selected = key;
  // Choosing by hand ends Follow mode.
  state.follow = false;
  const kind = key.slice(0, key.indexOf(':'));
  const done = ROW_CLICK[kind](key.slice(kind.length + 1));
  renderSidebar();
  await done;
  renderSidebar();
}

async function loadMoreCommits(event) {
  const body = event.target;
  if (body.dataset?.scroll !== 'pane:graph' || !repo.moreCommits) return;
  if (body.scrollTop + body.clientHeight < body.scrollHeight - 200) return;
  repo.moreCommits = false;
  const more = await ask('log', { skip: repo.commits.length, count: LOG_PAGE });
  repo.commits = [...repo.commits, ...more];
  repo.moreCommits = more.length === LOG_PAGE;
  renderSidebar();
}

// ---- Live ------------------------------------------------------------------

let refreshing = false;
let pending;
let warmed = false;

const MOST_COMMON_LANGUAGES = 3;
const FILES_PER_LANGUAGE = 3;

/**
 * A few files of each language the user is likely to open first: the
 * languages of the Changes, then the most common in the repo. A grammar is
 * ready only for the constructs it has met, so one file is not enough.
 */
function likelyFiles() {
  const byLanguage = new Map();
  const add = (path, list) => {
    const language = languageOf(baseName(path));
    if (language === 'plaintext') return;
    if (!list.has(language)) list.set(language, []);
    if (list.get(language).length < FILES_PER_LANGUAGE && !list.get(language).includes(path)) list.get(language).push(path);
  };
  const changed = new Map();
  for (const change of [...repo.staged, ...repo.changes]) if (change.status !== 'D') add(change.path, changed);
  const count = new Map();
  for (const path of repo.files) {
    if (path.endsWith('/')) continue;
    const language = languageOf(baseName(path));
    count.set(language, (count.get(language) ?? 0) + 1);
    add(path, byLanguage);
  }
  const common = [...count].filter(([language]) => language !== 'plaintext').sort((a, b) => b[1] - a[1]).slice(0, MOST_COMMON_LANGUAGES);
  const languages = new Set([...changed.keys(), ...common.map(([language]) => language)]);
  return [...languages].flatMap((language) => [...new Set([...(changed.get(language) ?? []), ...(byLanguage.get(language) ?? [])])].slice(0, FILES_PER_LANGUAGE));
}

/** After the Changes changed, keeps the open Diff on its Change or moves it to the next one. */
function settleOpen(indexBefore, changedPaths) {
  const { open } = state;
  // Follow mode opens the Change that was modified last. The Agent lists the paths oldest first.
  const followed = state.follow && changedPaths.findLast((path) => repo.changes.some((c) => c.path === path) || repo.staged.some((c) => c.path === path));
  if (followed && followed !== open?.path) {
    const group = repo.changes.some((c) => c.path === followed) ? 'changes' : 'staged';
    state.selected = `${group}:${followed}`;
    return openChange(group, repo[group].find((c) => c.path === followed));
  }
  if (!open) return undefined;
  if (open.kind !== 'diff' || open.group === 'commit') return refreshOpen();
  let { group } = open;
  let change = repo[group].find((c) => c.path === open.path);
  if (!change) {
    // Staging or unstaging moved it to the other group. Otherwise it is gone,
    // and the Change that took its place in the list is next.
    group = OTHER_GROUP[group];
    change = repo[group].find((c) => c.path === open.path);
    if (!change) {
      group = repo[open.group].length ? open.group : group;
      const list = byPath(repo[group]);
      change = list[Math.min(indexBefore, list.length - 1)];
    }
  }
  if (!change) return closeDocument();
  if (group === open.group && change.path === open.path && change.status === open.status && change.from === open.from) return refreshOpen();
  state.selected = `${group}:${change.path}`;
  return openChange(group, change);
}

/** Asks the Agent for the repo again and draws what changed. */
async function refresh(changedPaths = []) {
  if (refreshing) {
    pending = [...(pending ?? []), ...changedPaths];
    return;
  }
  refreshing = true;
  try {
    const count = Math.max(LOG_PAGE, repo.commits.length);
    const before = { status: repo.status, listing: repo.listing, log: repo.log };
    const [status, listing, log] = await Promise.all([
      askAgain('status', 'status', {}), askAgain('files', 'files', {}), askAgain('log', 'log', { skip: 0, count }),
    ]);
    const open = state.open;
    const indexBefore = open?.kind === 'diff' && repo[open.group] ? byPath(repo[open.group]).findIndex((c) => c.path === open.path) : 0;
    if (status !== before.status) {
      Object.assign(repo, status, { status });
      statusChanged();
    }
    if (listing !== before.listing) {
      Object.assign(repo, listing, { listing });
      filesChanged();
    }
    if (log !== before.log) Object.assign(repo, { commits: log, log, moreCommits: log.length === count });
    if (status !== before.status || listing !== before.listing || log !== before.log) {
      renderActivityBar();
      renderSidebar();
      renderStatusBar();
    }
    const selected = state.selected;
    await settleOpen(indexBefore, changedPaths);
    if (state.selected !== selected) renderSidebar();
    if (!warmed) {
      warmed = true;
      warmLanguages(likelyFiles());
    }
  } finally {
    refreshing = false;
    if (pending) {
      const paths = pending;
      pending = undefined;
      refresh(paths);
    }
  }
}

function onAgentEvent(message) {
  if (message.event === 'hello') {
    repo.connected = true;
    repo.name = message.name;
    if (message.version !== session.version) {
      $('#banner').hidden = false;
      $('#banner').textContent = `The Agent is version ${message.version} and the Viewer is ${session.version}. Run install.sh again.`;
    }
    refresh().then(firstLoad);
  } else if (message.event === 'changed') {
    refresh(message.paths);
  } else if (message.event === 'closed' || message.event === 'fatal') {
    repo.connected = false;
    $('#banner').hidden = false;
    $('#banner').textContent = message.message || 'The Agent stopped. Click "Disconnected" in the Status bar to start it again.';
    renderStatusBar();
  }
}

let loaded = false;

async function firstLoad() {
  renderStatusBar();
  if (loaded) return;
  loaded = true;
  const first = repo.changes.find((c) => c.status === 'M') ?? repo.changes[0] ?? repo.staged[0];
  if (first) {
    const group = repo.changes.includes(first) ? 'changes' : 'staged';
    state.selected = `${group}:${first.path}`;
    renderSidebar();
    await openChange(group, first);
  }
  await mark('diff_shown');
}

// ---- keyboard --------------------------------------------------------------

/** VS Code's shortcuts. The key is Ctrl, then Shift when it is held, then the letter. */
const SHORTCUTS = {
  'ctrl+p': () => quickOpen(openFile),
  'ctrl+shift+f': () => {
    const seed = selectedText();
    showView('search');
    focusSearch($('#sidebar-content'), seed);
  },
  'ctrl+f': findInDocument,
  'ctrl+shift+e': () => showView('explorer'),
  'ctrl+shift+g': () => showView('scm'),
};

function onKeyDown(event) {
  if (!event.ctrlKey || event.altKey || event.metaKey) return;
  const shortcut = SHORTCUTS[`ctrl+${event.shiftKey ? 'shift+' : ''}${event.key.toLowerCase()}`];
  if (!shortcut) return;
  // Inside an editor, Monaco opens its own find box.
  if (shortcut === findInDocument && event.target.closest?.('.monaco-editor')) return;
  event.preventDefault();
  shortcut();
}

// ---- start -----------------------------------------------------------------

function showTheme(index) {
  // Monaco keeps classes of its own on the body, so only the Theme's is changed.
  for (const name of [...document.body.classList]) if (name.startsWith('theme-')) document.body.classList.remove(name);
  document.body.classList.add(`theme-${THEMES[index].id}`);
  state.theme = index;
  applyEditorTheme();
  renderStatusBar();
}

const STATUS_ACTIONS = {
  theme: () => pickTheme(state.theme, showTheme, (index) => {
    showTheme(index);
    localStorage.setItem('theme', THEMES[index].id);
  }),
  reconnect: () => {
    $('#banner').hidden = true;
    connect(onAgentEvent);
  },
};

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

/** Without a repo, the window lists the Recent repos. */
function showRecent(recent) {
  document.body.classList.add('no-repo');
  $('#welcome').hidden = false;
  $('#welcome').innerHTML = `<h1>whatadiff</h1><p>Type <code>whatadiff</code> inside a git repo in WSL to open it here.</p>
    ${recent.length ? '<h2>Recent</h2>' : ''}<ul>${recent.map((item, index) => `<li><a data-recent="${index}">${esc(baseName(item.repo))}</a><span class="description">${esc(item.repo)} · ${esc(item.distro)}</span></li>`).join('')}</ul>`;
  $('#welcome').addEventListener('click', (event) => {
    const index = event.target.closest('[data-recent]')?.dataset.recent;
    if (index !== undefined) invoke('open_recent', { index: Number(index) });
  });
}

async function main() {
  document.body.classList.replace('theme-terminal-pro', `theme-${THEMES[state.theme].id}`);
  session = await invoke('session');
  if (!session.repo) return showRecent(session.recent);
  repo.name = baseName(session.repo);
  initEditor(renderStatusBar);
  initSearch(openFile);
  renderActivityBar();
  renderSidebar();
  renderStatusBar();

  $('#activitybar').addEventListener('click', (event) => {
    const view = event.target.closest('[data-view]')?.dataset.view;
    if (view) showView(view);
  });
  $('#sidebar-content').addEventListener('click', onSidebarClick);
  $('#sidebar-content').addEventListener('scroll', loadMoreCommits, true);
  $('#editor').addEventListener('click', onEditorClick);
  $('#statusbar').addEventListener('click', (event) => STATUS_ACTIONS[event.target.closest('[data-action]')?.dataset.action]?.());
  window.addEventListener('keydown', onKeyDown, true);
  wireSash();

  await Promise.all([loadIcons(), mark('first_frame')]);
  connect(onAgentEvent);
  // The age of each commit in the Graph grows while the window stays open.
  setInterval(() => {
    for (const when of document.querySelectorAll('.when')) when.textContent = timeSince(Number(when.dataset.time));
  }, 60_000);
}

main();
