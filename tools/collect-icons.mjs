// Collects the file icons from the VS Code extension Atom Material Icons into
// viewer/assets/icons:
//   files/, folders/, foldersOpen/   the images that some name uses
//   LICENSE.md                       the license they come under
//   map.txt                          which image each file name, extension,
//                                    folder name and language gets, as text
//                                    (viewer/src/icons.rs reads it)
// The result is kept in the repo, so a build needs no VS Code. This runs only
// to take a newer version of the icons.
// usage: node tools/collect-icons.mjs <vscode-extensions-dir>
import fs from 'node:fs';
import path from 'node:path';

const [extensions] = process.argv.slice(2);
const out = path.resolve(import.meta.dirname, '../viewer/assets/icons');

const prefix = 'atommaterial.a-file-icon-vscode';
const dir = fs.readdirSync(extensions).filter((d) => d.startsWith(prefix)).sort().at(-1);
if (!dir) throw new Error(`no VS Code extension ${prefix}* in ${extensions}`);
const dist = path.join(extensions, dir, 'dist');
const iconTheme = JSON.parse(fs.readFileSync(path.join(dist, 'a-file-icon-vscode-icon-theme.json'), 'utf8'));

const used = new Set();
const fileOf = (id) => iconTheme.iconDefinitions[id].iconPath.replace('./../dist/', '');
const image = (id) => {
  used.add(fileOf(id));
  return fileOf(id);
};
// The theme names a few icons it does not define, and defines a few whose image it does not ship.
const shipped = (id) => iconTheme.iconDefinitions[id] && fs.existsSync(path.join(dist, fileOf(id)));
const section = (entries) => `\n${entries.map((fields) => fields.join('\t')).join('\n')}\n`;
const byName = (map) => Object.entries(map).filter(([, id]) => shipped(id)).map(([name, id]) => [name.toLowerCase(), image(id)]);
const folderNames = Object.keys({ ...iconTheme.folderNames, ...iconTheme.folderNamesExpanded });
const map = [
  [image(iconTheme.file), image(iconTheme.folder), image(iconTheme.folderExpanded)].join('\t'),
  section(byName(iconTheme.fileNames)),
  section(byName(iconTheme.fileExtensions)),
  section(folderNames.map((name) => [
    name.toLowerCase(),
    image([iconTheme.folderNames[name]].find(shipped) ?? iconTheme.folder),
    image([iconTheme.folderNamesExpanded[name]].find(shipped) ?? iconTheme.folderExpanded),
  ])),
  section(byName(iconTheme.languageIds)),
].join('\f');

fs.rmSync(out, { recursive: true, force: true });
for (const file of used) {
  fs.mkdirSync(path.dirname(path.join(out, file)), { recursive: true });
  fs.copyFileSync(path.join(dist, file), path.join(out, file));
}
fs.copyFileSync(path.join(extensions, dir, 'LICENSE.md'), path.join(out, 'LICENSE.md'));
fs.writeFileSync(path.join(out, 'map.txt'), map);

console.log(`icons: ${used.size} images, ${folderNames.length} folder names, ${Object.keys(iconTheme.fileNames).length} file names, map ${(map.length / 1024).toFixed(0)} KB`);
