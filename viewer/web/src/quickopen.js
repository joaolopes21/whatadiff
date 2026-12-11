// Quick Open (Ctrl+P): a box over the window that finds a file by name.

import { fileIcon } from './icons.js';
import { rankFiles } from './fuzzy.js';
import { repo, state, esc, baseName, dirName } from './store.js';

const MAX_ROWS = 200;

let widget;
let rows = [];
let focused = 0;
let pick = () => {};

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

function results(query) {
  if (!query) return state.recent.map((path) => ({ path, name: [], dir: [], group: 'recently opened' }));
  const files = repo.files.filter((path) => !path.endsWith('/'));
  return rankFiles(query, files, MAX_ROWS).map((found) => ({ ...found, group: 'file results' }));
}

function render() {
  const list = widget.querySelector('.quick-open-list');
  list.innerHTML = rows.map((item, index) => {
    const name = baseName(item.path);
    const separator = item.group !== rows[index - 1]?.group ? `<div class="quick-separator">${item.group}</div>` : '';
    return `<div class="quick-row${index === focused ? ' focused' : ''}" data-index="${index}"><img class="icon" src="${fileIcon(name)}" alt="">
      <span class="text"><span class="name">${highlight(name, item.name)}</span><span class="description">${highlight(dirName(item.path), item.dir)}</span></span>${separator}</div>`;
  }).join('');
  list.hidden = rows.length === 0;
  list.querySelector('.focused')?.scrollIntoView({ block: 'nearest' });
}

function update() {
  rows = results(parse(widget.querySelector('input').value).query);
  focused = 0;
  render();
}

function close() {
  // Removing the box takes the focus from its input, which calls this again.
  const closing = widget;
  widget = undefined;
  closing?.remove();
}

function accept() {
  const item = rows[focused];
  const { line, column } = parse(widget.querySelector('input').value);
  close();
  if (item) pick(item.path, line && { line, column, length: 0 });
}

const KEYS = {
  ArrowDown: () => { focused = (focused + 1) % rows.length; },
  ArrowUp: () => { focused = (focused - 1 + rows.length) % rows.length; },
  PageDown: () => { focused = Math.min(focused + 10, rows.length - 1); },
  PageUp: () => { focused = Math.max(focused - 10, 0); },
};

/** Opens the box. `onPick` receives the chosen path and, when one was typed, the place in it. */
export function quickOpen(onPick) {
  if (widget) return widget.querySelector('input').select();
  pick = onPick;
  widget = document.createElement('div');
  widget.className = 'quick-open';
  widget.innerHTML = `<div class="quick-open-header"><div class="inputbox"><input type="text" spellcheck="false" autocomplete="off"
    placeholder="Search files by name (append : to go to line)"></div></div><div class="quick-open-list" hidden></div>`;
  document.body.append(widget);
  const input = widget.querySelector('input');
  input.addEventListener('input', update);
  input.addEventListener('blur', close);
  input.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') return close();
    if (event.key === 'Enter') return accept();
    if (!KEYS[event.key] || !rows.length) return;
    event.preventDefault();
    KEYS[event.key]();
    render();
  });
  // A press on a row must not take the focus from the input, which would close the box.
  widget.addEventListener('mousedown', (event) => event.preventDefault());
  widget.addEventListener('click', (event) => {
    const index = event.target.closest('[data-index]')?.dataset.index;
    if (index === undefined) return;
    focused = Number(index);
    accept();
  });
  update();
  input.focus();
}
