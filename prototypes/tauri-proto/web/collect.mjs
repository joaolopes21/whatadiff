// Collects what the prototype page needs into ../ui:
//   fixture.json          a snapshot of a real repo, read with git, and the
//                         icon of every file and folder name in it
//   icons/                the images of the user's VS Code file icon theme
//   themes/monokai.json   the user's VS Code color theme, as plain JSON
// usage: node collect.mjs <repo> <vscode-extensions-dir>
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { LANGUAGE_BY_EXTENSION } from './src/icons.js';

const [repo, extensions] = process.argv.slice(2);
const ui = path.resolve(import.meta.dirname, '../ui');

const git = (...args) => execFileSync('git', ['-C', repo, ...args], { encoding: 'utf8', maxBuffer: 64 << 20 });
const show = (spec) => { try { return git('show', spec); } catch { return ''; } };
const read = (file) => { try { return fs.readFileSync(path.join(repo, file), 'utf8'); } catch { return ''; } };

const staged = [];
const changes = [];
for (const record of git('status', '--porcelain=v1', '-z', '--untracked-files=all').split('\0')) {
  if (!record) continue;
  const [x, y] = record;
  const file = record.slice(3);
  if (x === '?') { changes.push({ path: file, status: 'U', old: '', new: read(file) }); continue; }
  if (x !== ' ') staged.push({ path: file, status: x, old: show(`HEAD:${file}`), new: x === 'D' ? '' : show(`:${file}`) });
  if (y !== ' ') changes.push({ path: file, status: y, old: show(`:${file}`), new: y === 'D' ? '' : read(file) });
}

const tracked = git('ls-files', '-z').split('\0').filter(Boolean);
const untracked = changes.filter((c) => c.status === 'U').map((c) => c.path);
const files = {};
for (const file of [...tracked, ...untracked]) if (fs.existsSync(path.join(repo, file))) files[file] = read(file);

const commits = git('log', '-n', '200', '--format=%H%x1f%P%x1f%s%x1f%an%x1f%at%x1f%D')
  .split('\n').filter(Boolean).map((line) => {
    const [id, parents, subject, author, time, refs] = line.split('\x1f');
    return { id, parents: parents ? parents.split(' ') : [], subject, author, time: Number(time), refs: refs ? refs.split(', ') : [] };
  });

// VS Code theme files allow comments and trailing commas.
const jsonc = (text) => JSON.parse(text
  .replace(/("(?:\\.|[^"\\])*")|\/\/[^\n]*|\/\*[\s\S]*?\*\//g, (m, str) => str ?? '')
  .replace(/,(\s*[}\]])/g, '$1'));

const find = (prefix) => path.join(extensions, fs.readdirSync(extensions).find((d) => d.startsWith(prefix)));

const theme = jsonc(fs.readFileSync(path.join(find('ashpowell.monokai-one-dark-vivid'), 'themes/monokai-one-dark-vivid-color-theme.json'), 'utf8'));
fs.mkdirSync(path.join(ui, 'themes'), { recursive: true });
fs.writeFileSync(path.join(ui, 'themes/monokai.json'), JSON.stringify({ ...theme, name: 'monokai', type: 'dark' }));

const iconsFrom = path.join(find('atommaterial.a-file-icon-vscode'), 'dist');
const iconTheme = JSON.parse(fs.readFileSync(path.join(iconsFrom, 'a-file-icon-vscode-icon-theme.json'), 'utf8'));
fs.rmSync(path.join(ui, 'icons'), { recursive: true, force: true });
for (const dir of ['files', 'folders', 'foldersOpen']) fs.cpSync(path.join(iconsFrom, dir), path.join(ui, 'icons', dir), { recursive: true });

// Resolves names in the order VS Code uses: whole name, then each extension
// from the longest, then the language of the file.
const image = (id) => iconTheme.iconDefinitions[id].iconPath.replace('./../dist/', '');
const LANGUAGE_BY_NAME = { '.gitignore': 'ignore', '.gitattributes': 'git', '.dockerignore': 'ignore' };
function fileIcon(name) {
  const lower = name.toLowerCase();
  if (iconTheme.fileNames[lower]) return image(iconTheme.fileNames[lower]);
  for (let dot = lower.indexOf('.'); dot !== -1; dot = lower.indexOf('.', dot + 1)) {
    const extension = lower.slice(dot + 1);
    if (iconTheme.fileExtensions[extension]) return image(iconTheme.fileExtensions[extension]);
  }
  const language = LANGUAGE_BY_NAME[lower] ?? LANGUAGE_BY_EXTENSION[lower.slice(lower.lastIndexOf('.') + 1)];
  return image(iconTheme.languageIds[language] ?? iconTheme.file);
}
const folderIcon = (name) => {
  const lower = name.toLowerCase();
  return [image(iconTheme.folderNames[lower] ?? iconTheme.folder), image(iconTheme.folderNamesExpanded[lower] ?? iconTheme.folderExpanded)];
};

const icons = { file: image(iconTheme.file), folder: [image(iconTheme.folder), image(iconTheme.folderExpanded)], files: {}, folders: {} };
for (const file of [...Object.keys(files), ...staged.map((c) => c.path), ...changes.map((c) => c.path)]) {
  const names = file.split('/');
  icons.files[names.at(-1)] = fileIcon(names.at(-1));
  for (const name of names.slice(0, -1)) icons.folders[name] = folderIcon(name);
}

fs.writeFileSync(path.join(ui, 'fixture.json'), JSON.stringify({
  repo: path.basename(repo),
  branch: git('rev-parse', '--abbrev-ref', 'HEAD').trim(),
  staged, changes, files, commits, icons,
}));

console.log(`fixture: ${staged.length} staged, ${changes.length} changes, ${Object.keys(files).length} files, ${commits.length} commits`);
