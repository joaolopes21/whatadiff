// The Search view (Ctrl+Shift+F): text search over the repo's files.

import { ask } from './agent.js';
import { fileIcon } from './icons.js';
import { state, row, esc, baseName, dirName } from './store.js';

const TYPING_PAUSE = 250;
/** VS Code shows at most this much of a line before the match. */
const BEFORE_MATCH = 26;
const TOGGLES = [['case', 'case-sensitive', 'Match Case'], ['word', 'whole-word', 'Match Whole Word'], ['regex', 'regex', 'Use Regular Expression']];

const search = { query: '', case: false, word: false, regex: false, files: [], message: '', collapsed: new Set(), sequence: 0 };
let open = () => {};
let timer;

export function initSearch(openDocument) {
  open = openDocument;
}

/** The query as the browser's regex engine reads it, to find every match in a line. */
function matcher() {
  const source = search.regex ? search.query : search.query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  try {
    return new RegExp(search.word ? `\\b(?:${source})\\b` : source, search.case ? 'g' : 'gi');
  } catch {
    return undefined;
  }
}

/** git reports one match per line. VS Code shows one row per match, so the rest are found here. */
function rowsOf(found, regex) {
  const spans = [];
  if (regex) {
    regex.lastIndex = found.at;
    for (let hit; (hit = regex.exec(found.text)) && spans.length < 50;) {
      if (hit[0].length === 0) regex.lastIndex++;
      else spans.push([hit.index, hit[0].length]);
    }
  }
  // When the two engines disagree, git's place for the first match is the one shown.
  if (spans[0]?.[0] !== found.at) spans.splice(0, spans.length, [found.at, search.regex ? 1 : search.query.length]);
  return spans.map(([index, length]) => ({ line: found.line, column: found.column + index - found.at, length, text: found.text, index }));
}

// VS Code's `lcut`: keeps the end of the text, cut at a word boundary.
function cutLeft(text) {
  const trimmed = text.trimStart();
  if (trimmed.length < BEFORE_MATCH) return trimmed;
  const boundary = /\b/g;
  let start = 0;
  while (boundary.test(trimmed)) {
    if (trimmed.length - boundary.lastIndex < BEFORE_MATCH) break;
    start = boundary.lastIndex;
    boundary.lastIndex += 1;
  }
  return start === 0 ? trimmed : `…${trimmed.slice(start).trimStart()}`;
}

function resultRows() {
  return search.files.map((file, f) => {
    const isOpen = !search.collapsed.has(file.path);
    const header = row({
      key: `sfile:${f}`, depth: 1, twistie: isOpen ? 'open' : 'closed', icon: fileIcon(baseName(file.path)),
      name: esc(baseName(file.path)), description: dirName(file.path), badge: `<span class="count">${file.rows.length}</span>`,
    });
    if (!isOpen) return header;
    return header + file.rows.map((found, m) => {
      const key = `match:${f}:${m}`;
      const end = found.index + found.length;
      return `<div class="row match${state.selected === key ? ' selected' : ''}" data-key="${key}"><span class="preview">${esc(cutLeft(found.text.slice(0, found.index)))}<span class="found">${esc(found.text.slice(found.index, end))}</span>${esc(found.text.slice(end))}</span></div>`;
    }).join('');
  }).join('');
}

function renderResults(root) {
  root.querySelector('.message').textContent = search.message;
  const results = root.querySelector('.results');
  const scroll = results.scrollTop;
  results.innerHTML = resultRows();
  results.scrollTop = scroll;
  for (const [id] of TOGGLES) root.querySelector(`[data-toggle="${id}"]`).classList.toggle('checked', search[id]);
}

async function run(root) {
  const sequence = ++search.sequence;
  search.collapsed.clear();
  if (!search.query) {
    Object.assign(search, { files: [], message: '' });
    return renderResults(root);
  }
  try {
    const found = await ask('search', { query: search.query, case: search.case, word: search.word, regex: search.regex });
    if (sequence !== search.sequence || found.cancelled) return;
    const regex = matcher();
    search.files = found.files.map((file) => ({ path: file.path, rows: file.matches.flatMap((m) => rowsOf(m, regex)) }));
    const count = search.files.reduce((sum, file) => sum + file.rows.length, 0);
    const plural = (n, word) => `${n} ${word}${n === 1 ? '' : 's'}`;
    search.message = count === 0 ? 'No results found.'
      : `${plural(count, 'result')} in ${plural(search.files.length, 'file')}`
        + (found.truncated ? '. The result set only contains a subset of all matches. Be more specific in your search to narrow down the results.' : '');
  } catch (error) {
    if (sequence !== search.sequence) return;
    Object.assign(search, { files: [], message: error.message });
  }
  renderResults(root);
}

function mount(container) {
  container.innerHTML = `<div class="search-view"><div class="search-widget"><div class="inputbox">
      <input type="text" spellcheck="false" autocomplete="off" placeholder="Search" title="Search">
      <div class="controls">${TOGGLES.map(([id, icon, title]) => `<div class="toggle codicon codicon-${icon}" data-toggle="${id}" title="${title}"></div>`).join('')}</div>
    </div></div><div class="message"></div><div class="results"></div></div>`;
  const root = container.firstElementChild;
  const input = root.querySelector('input');
  input.value = search.query;
  input.addEventListener('input', () => {
    search.query = input.value;
    clearTimeout(timer);
    timer = setTimeout(() => run(root), TYPING_PAUSE);
  });
  input.addEventListener('keydown', (event) => {
    if (event.key !== 'Enter') return;
    clearTimeout(timer);
    run(root);
  });
  root.addEventListener('click', (event) => {
    const toggle = event.target.closest('[data-toggle]')?.dataset.toggle;
    if (toggle) {
      search[toggle] = !search[toggle];
      input.focus();
      return run(root);
    }
    const key = event.target.closest('[data-key]')?.dataset.key;
    if (!key) return;
    const [kind, f, m] = key.split(':');
    const file = search.files[f];
    if (kind === 'sfile') {
      search.collapsed.has(file.path) ? search.collapsed.delete(file.path) : search.collapsed.add(file.path);
    } else {
      state.selected = key;
      const { line, column, length } = file.rows[m];
      open(file.path, { line, column, length });
    }
    renderResults(root);
  });
  return root;
}

/** Draws the view into the sidebar. The input is kept between draws so it keeps its focus. */
export function renderSearch(container) {
  renderResults(container.querySelector('.search-view') ?? mount(container));
}

/** Puts the cursor in the search input, and searches for `seed` when there is one. */
export function focusSearch(container, seed) {
  const root = container.querySelector('.search-view');
  const input = root.querySelector('input');
  if (seed) {
    input.value = search.query = seed;
    run(root);
  }
  input.focus();
  input.select();
}
