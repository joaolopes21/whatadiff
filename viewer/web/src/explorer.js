// The Explorer: the repo's files as a tree.

import { fileIcon, folderIcon } from './icons.js';
import { repo, state, row, pane, esc } from './store.js';

// Which status a folder shows when its files have different ones. Same order as VS Code's git extension.
const STATUS_WEIGHT = { '!': 9, U: 7, A: 5, R: 5, C: 5, D: 4, M: 2, T: 2 };
// VS Code sorts names without regard to case and reads digits as numbers.
const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

const folder = (flag) => ({ dirs: new Map(), files: [], flag });

let tree;
let fileStatus = new Map();
let folderStatus = new Map();

/** Call when the file list or the content of a closed folder changed. */
export function filesChanged() {
  tree = undefined;
}

/** Call when the Changes changed. */
export function statusChanged() {
  fileStatus = new Map();
  folderStatus = new Map();
  for (const change of [...repo.staged, ...repo.changes, ...repo.merge]) {
    fileStatus.set(change.path, change.status);
    // A deleted file has no row, and VS Code does not mark its folders.
    if (change.status === 'D') continue;
    for (let slash = change.path.indexOf('/'); slash !== -1; slash = change.path.indexOf('/', slash + 1)) {
      const dir = change.path.slice(0, slash);
      const best = folderStatus.get(dir);
      if (!best || STATUS_WEIGHT[change.status] > STATUS_WEIGHT[best]) folderStatus.set(dir, change.status);
    }
  }
}

export const statusOf = (path) => fileStatus.get(path);

function reach(root, parts, flag) {
  let node = root;
  for (const part of parts) {
    if (!node.dirs.has(part)) node.dirs.set(part, folder(node.flag));
    node = node.dirs.get(part);
  }
  if (flag) node.flag = flag;
  return node;
}

/** Fills a folder the Agent does not expand with what was loaded for it. */
function fillLazy(node, path) {
  node.lazy = path;
  for (const entry of repo.lazy.get(path) ?? []) {
    if (entry.dir) fillLazy(reach(node, [entry.name]), `${path}/${entry.name}`);
    else node.files.push({ name: entry.name, flag: node.flag });
  }
}

function buildTree() {
  const root = folder();
  const add = (path, flag) => {
    const parts = path.split('/');
    if (path.endsWith('/')) {
      const node = reach(root, parts.slice(0, -1), flag);
      if (flag) fillLazy(node, path.slice(0, -1));
    } else {
      reach(root, parts.slice(0, -1)).files.push({ name: parts.at(-1), flag });
    }
  };
  for (const path of repo.files) add(path);
  for (const path of repo.ignored) add(path, 'ignored');
  for (const path of repo.nested) add(path, 'nested');
  return root;
}

function rows(node, prefix, depth) {
  let html = '';
  for (const first of [...node.dirs.keys()].sort(collator.compare)) {
    // A folder whose only child is another folder shares one row with it, as in VS Code.
    const names = [first];
    let dir = node.dirs.get(first);
    while (dir.files.length === 0 && dir.dirs.size === 1 && dir.lazy === undefined) {
      const [only] = dir.dirs.keys();
      names.push(only);
      dir = dir.dirs.get(only);
    }
    const path = prefix + names.join('/');
    const open = state.expandedDirs.has(path);
    html += row({
      key: `dir:${path}`, depth, twistie: open ? 'open' : 'closed', icon: folderIcon(names.at(-1), open),
      name: names.map(esc).join('<span class="separator">/</span>'),
      status: dir.flag === 'ignored' ? 'ignored' : folderStatus.get(path), dot: true,
    });
    if (open) html += rows(dir, `${path}/`, depth + 1);
  }
  for (const file of node.files.sort((a, b) => collator.compare(a.name, b.name))) {
    const path = prefix + file.name;
    html += row({
      key: `file:${path}`, depth, icon: fileIcon(file.name), name: esc(file.name), leafSpace: true,
      status: file.flag === 'ignored' ? 'ignored' : fileStatus.get(path),
    });
  }
  return html;
}

/** The path of a closed folder whose content has to be asked for, when `path` is one. */
export function lazyFolder(path) {
  let node = tree ??= buildTree();
  for (const part of path.split('/')) node = node?.dirs.get(part);
  return node?.lazy !== undefined && !repo.lazy.has(path);
}

export function explorerView() {
  tree ??= buildTree();
  return pane('pane:files', repo.name, () => rows(tree, '', 1));
}
