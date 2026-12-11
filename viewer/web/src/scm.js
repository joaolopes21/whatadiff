// The Source Control view: the groups of Changes and the Graph.

import { fileIcon, folderIcon } from './icons.js';
import { lanes, rowSvg, throughSvg } from './graph.js';
import { repo, state, row, pane, esc, baseName, dirName, collator } from './store.js';

// Each group of Changes, with the icon beside its title.
const GROUPS = [['merge', 'Merge Changes', 'warning'], ['staged', 'Staged Changes', 'check'], ['changes', 'Changes', 'edit']];
const REF_ICON = { head: 'target', branch: 'git-branch', remote: 'cloud', tag: 'tag' };

/** Where a renamed file came from, as short as it can be said. */
function renamedFrom(change) {
  const dir = dirName(change.path);
  const from = dirName(change.from) === dir ? baseName(change.from) : change.from;
  return `${dir ? `${dir} ` : ''}← ${from}`;
}

function changeRow(key, change, depth, extra) {
  return row({
    key, depth, icon: fileIcon(baseName(change.path)), name: esc(baseName(change.path)),
    description: change.from ? renamedFrom(change) : dirName(change.path), status: change.status, extra,
  });
}

/** The Changes of a group nested under their folders, as VS Code's "View as Tree" lists them. */
function changeTree(id, list) {
  const root = { dirs: new Map(), files: [] };
  for (const change of list) {
    let node = root;
    for (const part of change.path.split('/').slice(0, -1)) {
      if (!node.dirs.has(part)) node.dirs.set(part, { dirs: new Map(), files: [] });
      node = node.dirs.get(part);
    }
    node.files.push(change);
  }
  return treeRows(id, root, '', 1);
}

function treeRows(id, node, prefix, depth) {
  let html = '';
  for (const first of [...node.dirs.keys()].sort(collator.compare)) {
    // A folder whose only child is another folder shares one row with it.
    const names = [first];
    let dir = node.dirs.get(first);
    while (dir.files.length === 0 && dir.dirs.size === 1) {
      const [only] = dir.dirs.keys();
      names.push(only);
      dir = dir.dirs.get(only);
    }
    const path = prefix + names.join('/');
    const open = !state.closedChangeDirs.has(`${id}:${path}`);
    html += row({
      key: `changedir:${id}:${path}`, depth, twistie: open ? 'open' : 'closed', icon: folderIcon(names.at(-1), open),
      name: names.map(esc).join('<span class="separator">/</span>'),
    });
    if (open) html += treeRows(id, dir, `${path}/`, depth + 1);
  }
  for (const change of node.files.sort((a, b) => collator.compare(baseName(a.path), baseName(b.path)))) {
    html += row({
      key: `${id}:${change.path}`, depth, icon: fileIcon(baseName(change.path)), name: esc(baseName(change.path)),
      description: change.from && `← ${change.from}`, status: change.status, leafSpace: true,
    });
  }
  return html;
}

const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
/** The units of a time span, largest first, as VS Code shortens them. */
const SPANS = [[365 * DAY, 'yr'], [30 * DAY, 'mo'], [7 * DAY, 'wk'], [DAY, 'day'], [HOUR, 'hr'], [MINUTE, 'min']];

/** How long ago a commit was made, in VS Code's short words: "now", "5 mins", "2 wks". `time` is in seconds. */
export function timeSince(time) {
  const seconds = Math.max(0, Date.now() / 1000 - time);
  const span = SPANS.find(([length]) => seconds >= length);
  if (!span) return 'now';
  const count = Math.floor(seconds / span[0]);
  return `${count} ${span[1]}${count === 1 ? '' : 's'}`;
}

function changeGroup([id, title, icon]) {
  const list = repo[id];
  if (!list.length) return '';
  const open = !state.collapsed.has(id);
  const header = `<div class="row group" data-group="${id}"><div class="twistie codicon codicon-chevron-${open ? 'down' : 'right'}" style="padding-left:8px"></div>
    <div class="label"><span class="group-icon codicon codicon-${icon}"></span><span class="text"><span class="name">${title}</span></span></div><span class="count">${list.length}</span></div>`;
  const byPath = [...list].sort((a, b) => (a.path < b.path ? -1 : 1));
  const rows = !open ? '' : state.changesTree ? changeTree(id, list) : byPath.map((change) => changeRow(`${id}:${change.path}`, change, 2)).join('');
  return `<div class="change-group" data-changes="${id}">${header}${rows}</div>`;
}

function graphRows() {
  return lanes(repo.commits).map((item, index) => {
    const { commit } = item;
    const key = `commit:${commit.id}`;
    // As in VS Code, the first ref shows its name and the others only their icon.
    const refs = commit.refs.map((ref, i) => `<div class="ref ref-${ref.kind}" title="${esc(ref.name)}"><span class="codicon codicon-${REF_ICON[ref.kind]}"></span>${i === 0 ? `<span>${esc(ref.name)}</span>` : ''}</div>`).join('');
    let html = `<div class="row history${index === 0 ? ' current' : ''}${state.selected === key ? ' selected' : ''}" data-key="${key}">
      ${rowSvg(item, index === 0)}<div class="label"><span class="text"><span class="name">${esc(commit.subject)}</span><span class="description">${esc(commit.author)}</span></span></div>${refs ? `<div class="refs">${refs}</div>` : ''}
      <span class="when" data-time="${commit.time}" title="${esc(new Date(commit.time * 1000).toLocaleString())}">${timeSince(commit.time)}</span></div>`;
    if (state.expandedCommits.has(commit.id)) {
      const through = throughSvg(item);
      const changes = repo.commitChanges.get(commit.id);
      html += changes
        ? changes.map((change) => `<div class="commit-file">${through}${changeRow(`commitfile:${commit.id}:${change.path}`, change, 1, ' in-commit')}</div>`).join('')
        : `<div class="commit-file">${through}<div class="row in-commit loading">Loading…</div></div>`;
    }
    return html;
  }).join('');
}

export function scmView() {
  // The button says what a click changes to, as VS Code's does.
  const toggle = state.changesTree
    ? '<a class="action codicon codicon-list-flat" data-sidebar-action="changes-view" title="View as List"></a>'
    : '<a class="action codicon codicon-list-tree" data-sidebar-action="changes-view" title="View as Tree"></a>';
  return pane('pane:changes', 'Changes', () => GROUPS.map(changeGroup).join(''), toggle)
    + pane('pane:graph', 'Graph', graphRows);
}
