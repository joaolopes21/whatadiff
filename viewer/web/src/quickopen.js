// The box over the window that picks one thing from a list by typing: Quick
// Open (Ctrl+P), which finds a file by name, and the Theme picker.

import { fileIcon } from './icons.js';
import { fuzzy, rankFiles } from './fuzzy.js';
import { repo, state, esc, baseName, dirName } from './store.js';
import { THEMES } from './themes.js';

const MAX_ROWS = 200;

let widget;
let rows = [];
let focused = 0;
/** What the open box lists and what it does with a choice. */
let use;

/** Wraps the letters at `positions` so they show as found. */
function highlight(text, positions) {
  if (!positions.length) return esc(text);
  const marked = new Set(positions);
  let html = '';
  for (let i = 0; i < text.length;) {
    let end = i;
    while (end < text.length && marked.has(end) === marked.has(i)) end++;
    const part = esc(text.slice(i, end));
    html += marked.has(i) ? `<span class="highlight">${part}</span>` : part;
    i = end;
  }
  return html;
}

/** Reads `name`, `name:12` and `name:12:5`. */
function parse(value) {
  const [, query, line, column] = /^(.*?)(?::(\d+))?(?::(\d+))?:?$/.exec(value.trim());
  return { query, line: line && Number(line), column: column ? Number(column) : 1 };
}

const FILES = {
  files: true,
  placeholder: 'Search files by name (append : to go to line)',
  rows(value) {
    const { query } = parse(value);
    if (!query) return state.recent.map((path) => ({ path, name: [], dir: [], group: 'recently opened' }));
    const files = repo.files.filter((path) => !path.endsWith('/'));
    return rankFiles(query, files, MAX_ROWS).map((found) => ({ ...found, group: 'file results' }));
  },
  row(item) {
    const name = baseName(item.path);
    return `<img class="icon" src="${fileIcon(name)}" alt=""><span class="text"><span class="name">${highlight(name, item.name)}</span><span class="description">${highlight(dirName(item.path), item.dir)}</span></span>`;
  },
};

const THEME_ROWS = {
  placeholder: 'Select Color Theme (Up/Down Keys to Preview)',
  rows(value) {
    const all = THEMES.map((theme, index) => ({ index, label: theme.label, found: value ? fuzzy(value, theme.label) : { score: 0, positions: [] } }));
    return all.filter((item) => item.found).sort((a, b) => b.found.score - a.found.score);
  },
  row: (item) => `<span class="text"><span class="name">${highlight(item.label, item.found.positions)}</span></span>`,
};

function render() {
  const list = widget.querySelector('.quick-open-list');
  list.innerHTML = rows.map((item, index) => {
    const separator = item.group && item.group !== rows[index - 1]?.group ? `<div class="quick-separator">${item.group}</div>` : '';
    return `<div class="quick-row${index === focused ? ' focused' : ''}" data-index="${index}">${use.row(item)}${separator}</div>`;
  }).join('');
  list.hidden = rows.length === 0;
  list.querySelector('.focused')?.scrollIntoView({ block: 'nearest' });
}

/** Lists what matches the input again. `first` picks the row that starts focused. */
function update(first = () => false) {
  rows = use.rows(widget.querySelector('input').value);
  focused = Math.max(0, rows.findIndex(first));
  render();
}

/** Takes the box away. `item` is the choice, or nothing when the user gave up. */
function close(item) {
  if (!widget) return;
  // Removing the box takes the focus from its input, which calls this again.
  const closing = widget;
  const value = closing.querySelector('input').value;
  widget = undefined;
  closing.remove();
  if (item) use.pick(item, value);
  else use.cancel?.();
}

const KEYS = {
  ArrowDown: () => { focused = (focused + 1) % rows.length; },
  ArrowUp: () => { focused = (focused - 1 + rows.length) % rows.length; },
  PageDown: () => { focused = Math.min(focused + 10, rows.length - 1); },
  PageUp: () => { focused = Math.max(focused - 10, 0); },
};

function open(what) {
  close();
  use = what;
  widget = document.createElement('div');
  widget.className = 'quick-open';
  widget.innerHTML = `<div class="quick-open-header"><div class="inputbox"><input type="text" spellcheck="false" autocomplete="off"
    placeholder="${use.placeholder}"></div></div><div class="quick-open-list" hidden></div>`;
  document.body.append(widget);
  const input = widget.querySelector('input');
  input.addEventListener('input', () => { update(); use.focus?.(rows[focused]); });
  input.addEventListener('blur', () => close());
  input.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') return close();
    if (event.key === 'Enter') return close(rows[focused]);
    if (!KEYS[event.key] || !rows.length) return;
    event.preventDefault();
    KEYS[event.key]();
    render();
    use.focus?.(rows[focused]);
  });
  // A press on a row must not take the focus from the input, which would close the box.
  widget.addEventListener('mousedown', (event) => event.preventDefault());
  widget.addEventListener('click', (event) => {
    const index = event.target.closest('[data-index]')?.dataset.index;
    if (index !== undefined) close(rows[Number(index)]);
  });
  input.focus();
}

/** Opens Quick Open. `onPick` receives the chosen path and, when one was typed, the place in it. */
export function quickOpen(onPick) {
  if (widget && use.files) return widget.querySelector('input').select();
  open({
    ...FILES,
    pick(item, value) {
      const { line, column } = parse(value);
      onPick(item.path, line && { line, column, length: 0 });
    },
  });
  update();
}

/**
 * Opens the Theme picker on the Theme in use, as VS Code's "Select Color
 * Theme". `show` receives the index of a Theme to preview as the user moves
 * through the list, and of the one to go back to when the user gives up.
 * `onPick` receives the chosen one.
 */
export function pickTheme(current, show, onPick) {
  open({ ...THEME_ROWS, focus: (item) => item && show(item.index), pick: (item) => onPick(item.index), cancel: () => show(current) });
  update((item) => item.index === current);
}
