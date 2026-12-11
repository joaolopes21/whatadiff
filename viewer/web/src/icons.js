// The icon of a file or folder name, from the icon theme Atom Material Icons.
//
// The theme's own mapping is 459 KB of JSON that cost the page about 4 MB once
// parsed. collect.mjs writes the same mapping as plain text, and the lookups
// below search that text, so the page holds one string and no objects.

import { languageOf } from './languages.js';

let defaults = ['', '', ''];
let sections = ['\n', '\n', '\n', '\n'];
const files = new Map();
const folders = new Map();

export async function loadIcons() {
  const [first, ...rest] = (await (await fetch('icons/map.txt')).text()).split('\f');
  defaults = first.split('\t');
  sections = rest;
}

/** The text after `key` and a tab on its line, or nothing. */
function find(section, key) {
  const at = section.indexOf(`\n${key}\t`);
  if (at === -1) return undefined;
  const start = at + key.length + 2;
  return section.slice(start, section.indexOf('\n', start));
}

// VS Code's order: the whole name, then each extension from the longest, then
// the language of the file.
function resolveFile(name) {
  const [names, extensions, , languages] = sections;
  const lower = name.toLowerCase();
  let found = find(names, lower);
  for (let dot = lower.indexOf('.'); !found && dot !== -1; dot = lower.indexOf('.', dot + 1)) {
    found = find(extensions, lower.slice(dot + 1));
  }
  return found ?? find(languages, languageOf(name)) ?? defaults[0];
}

export function fileIcon(name) {
  if (!files.has(name)) files.set(name, `icons/${resolveFile(name)}`);
  return files.get(name);
}

export function folderIcon(name, expanded) {
  if (!folders.has(name)) {
    const pair = find(sections[2], name.toLowerCase())?.split('\t') ?? defaults.slice(1);
    folders.set(name, pair.map((path) => `icons/${path}`));
  }
  return folders.get(name)[expanded ? 1 : 0];
}
