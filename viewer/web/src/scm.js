// The Source Control view: the groups of Changes and the Graph.

import { fileIcon } from './icons.js';
import { lanes, rowSvg, throughSvg } from './graph.js';
import { repo, state, row, pane, esc, baseName, dirName } from './store.js';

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

function changeGroup([id, title, icon]) {
  const list = repo[id];
  if (!list.length) return '';
  const open = !state.collapsed.has(id);
  const header = `<div class="row group" data-group="${id}"><div class="twistie codicon codicon-chevron-${open ? 'down' : 'right'}" style="padding-left:8px"></div>
    <div class="label"><span class="group-icon codicon codicon-${icon}"></span><span class="text"><span class="name">${title}</span></span></div><span class="count">${list.length}</span></div>`;
  const byPath = [...list].sort((a, b) => (a.path < b.path ? -1 : 1));
  const rows = open ? byPath.map((change) => changeRow(`${id}:${change.path}`, change, 2)).join('') : '';
  return `<div class="change-group" data-changes="${id}">${header}${rows}</div>`;
}

function graphRows() {
  return lanes(repo.commits).map((item, index) => {
    const { commit } = item;
    const key = `commit:${commit.id}`;
    // As in VS Code, the first ref shows its name and the others only their icon.
    const refs = commit.refs.map((ref, i) => `<div class="ref ref-${ref.kind}" title="${esc(ref.name)}"><span class="codicon codicon-${REF_ICON[ref.kind]}"></span>${i === 0 ? `<span>${esc(ref.name)}</span>` : ''}</div>`).join('');
    let html = `<div class="row history${index === 0 ? ' current' : ''}${state.selected === key ? ' selected' : ''}" data-key="${key}">
      ${rowSvg(item, index === 0)}<div class="label"><span class="text"><span class="name">${esc(commit.subject)}</span><span class="description">${esc(commit.author)}</span></span></div>${refs ? `<div class="refs">${refs}</div>` : ''}</div>`;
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
  return pane('pane:changes', 'Changes', () => GROUPS.map(changeGroup).join(''))
    + pane('pane:graph', 'Graph', graphRows);
}
