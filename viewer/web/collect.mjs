// Collects what the page takes from the user's VS Code into ../ui:
//   icons/               the images of the file icon theme
//   icons/map.txt        which image each file name, extension, folder name and
//                        language gets, as text (src/icons.js reads it)
//   themes/monokai.json  the color theme, as plain JSON
// usage: node collect.mjs <vscode-extensions-dir>
import fs from 'node:fs';
import path from 'node:path';

const [extensions] = process.argv.slice(2);
const ui = path.resolve(import.meta.dirname, '../ui');

// VS Code theme files allow comments and trailing commas.
const jsonc = (text) => JSON.parse(text
  .replace(/("(?:\\.|[^"\\])*")|\/\/[^\n]*|\/\*[\s\S]*?\*\//g, (m, str) => str ?? '')
  .replace(/,(\s*[}\]])/g, '$1'));

const find = (prefix) => {
  const dir = fs.readdirSync(extensions).filter((d) => d.startsWith(prefix)).sort().at(-1);
  if (!dir) throw new Error(`no VS Code extension ${prefix}* in ${extensions}`);
  return path.join(extensions, dir);
};

const theme = jsonc(fs.readFileSync(path.join(find('ashpowell.monokai-one-dark-vivid'), 'themes/monokai-one-dark-vivid-color-theme.json'), 'utf8'));
fs.mkdirSync(path.join(ui, 'themes'), { recursive: true });
fs.writeFileSync(path.join(ui, 'themes/monokai.json'), JSON.stringify({ ...theme, name: 'monokai', type: 'dark' }));

const iconsFrom = path.join(find('atommaterial.a-file-icon-vscode'), 'dist');
const iconTheme = JSON.parse(fs.readFileSync(path.join(iconsFrom, 'a-file-icon-vscode-icon-theme.json'), 'utf8'));
fs.rmSync(path.join(ui, 'icons'), { recursive: true, force: true });
for (const dir of ['files', 'folders', 'foldersOpen']) fs.cpSync(path.join(iconsFrom, dir), path.join(ui, 'icons', dir), { recursive: true });

const image = (id) => iconTheme.iconDefinitions[id].iconPath.replace('./../dist/', '');
const section = (entries) => `\n${entries.map((fields) => fields.join('\t')).join('\n')}\n`;
// The theme names a few icons it does not ship. Those entries are left out.
const byName = (map) => Object.entries(map).filter(([, id]) => iconTheme.iconDefinitions[id]).map(([name, id]) => [name.toLowerCase(), image(id)]);
const folderNames = Object.keys({ ...iconTheme.folderNames, ...iconTheme.folderNamesExpanded });
const map = [
  [image(iconTheme.file), image(iconTheme.folder), image(iconTheme.folderExpanded)].join('\t'),
  section(byName(iconTheme.fileNames)),
  section(byName(iconTheme.fileExtensions)),
  section(folderNames.map((name) => [
    name.toLowerCase(),
    image(iconTheme.folderNames[name] ?? iconTheme.folder),
    image(iconTheme.folderNamesExpanded[name] ?? iconTheme.folderExpanded),
  ])),
  section(byName(iconTheme.languageIds)),
].join('\f');
fs.writeFileSync(path.join(ui, 'icons/map.txt'), map);

console.log(`icons: ${folderNames.length} folder names, ${Object.keys(iconTheme.fileNames).length} file names, map ${(map.length / 1024).toFixed(0)} KB`);
