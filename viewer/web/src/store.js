// What the page knows and what the user chose, shared by every view.

import { THEMES } from './themes.js';

export const $ = (selector) => document.querySelector(selector);
export const esc = (text) => text.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
export const baseName = (path) => path.slice(path.lastIndexOf('/') + 1);
export const dirName = (path) => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '');

/** The repo as the Agent last reported it. */
export const repo = {
  name: '',
  distro: '',
  branch: '',
  staged: [],
  changes: [],
  merge: [],
  files: [],
  ignored: [],
  nested: [],
  /** The content of the folders the Agent does not expand, by path. */
  lazy: new Map(),
  commits: [],
  moreCommits: true,
  /** The Changes of the commits the user expanded, by commit id. */
  commitChanges: new Map(),
  connected: false,
};

export const state = {
  view: 'scm',
  collapsed: new Set(),
  expandedDirs: new Set(),
  expandedCommits: new Set(),
  selected: null,
  open: null,
  /** The index in THEMES of the Theme in use. The window remembers it by id. */
  theme: Math.max(0, THEMES.findIndex((theme) => theme.id === localStorage.getItem('theme'))),
  inline: false,
  hiddenLines: false,
  follow: false,
  /** An SVG shows as text instead of as a picture. */
  svgSource: false,
  /** Files opened in this window, newest first. Quick Open lists them. */
  recent: [],
};

export { THEMES };
export const STATUS_CLASS = { M: 'modified', T: 'modified', A: 'added', C: 'added', D: 'deleted', R: 'renamed', U: 'untracked', '!': 'conflicting' };

/** One row of a sidebar tree, with VS Code's measurements. */
export function row({ key, depth, twistie, icon, name, description, status, dot, leafSpace = false, extra = '', badge = '' }) {
  const pad = depth * 8;
  const twistieHtml = twistie
    ? `<div class="twistie codicon codicon-chevron-${twistie === 'open' ? 'down' : 'right'}" style="padding-left:${pad}px"></div>`
    : `<div class="twistie" style="width:${pad + (leafSpace ? 22 : 0)}px"></div>`;
  const guides = Array.from({ length: depth - 1 }, (_, i) => `<i class="guide" style="left:${16 + i * 8}px"></i>`).join('');
  const statusClass = status ? ` git-${STATUS_CLASS[status] ?? status}` : '';
  const letter = status && status.length === 1;
  return `<div class="row${statusClass}${state.selected === key ? ' selected' : ''}${extra}" data-key="${esc(key)}">${guides}${twistieHtml}
    <div class="label">${icon ? `<img class="icon" src="${icon}" alt="">` : ''}<span class="text"><span class="name">${name}</span>${description ? `<span class="description">${esc(description)}</span>` : ''}</span></div>
    ${badge}${letter && dot ? '<span class="badge-dot codicon codicon-circle-filled"></span>' : ''}${letter && !dot ? `<span class="badge-letter">${status}</span>` : ''}</div>`;
}

export function paneHeader(id, title) {
  const open = !state.collapsed.has(id);
  return `<div class="pane-header" data-pane="${id}"><div class="codicon codicon-chevron-${open ? 'down' : 'right'}"></div><h3>${esc(title)}</h3></div>`;
}

export function pane(id, title, body) {
  const open = !state.collapsed.has(id);
  return `<div class="pane${open ? ' open' : ''}">${paneHeader(id, title)}${open ? `<div class="pane-body" data-scroll="${id}">${body()}</div>` : ''}</div>`;
}
