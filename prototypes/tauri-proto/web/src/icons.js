// Resolves a file or folder name to an icon of the VS Code icon theme,
// following the lookup order VS Code uses.

let theme;

export async function loadIcons() {
  theme = await (await fetch('icons/theme.json')).json();
}

const url = (id) => `icons/${theme.icons[id] ?? theme.icons[theme.file]}`;

export function fileIcon(name) {
  const lower = name.toLowerCase();
  if (theme.fileNames[lower]) return url(theme.fileNames[lower]);
  for (let dot = lower.indexOf('.'); dot !== -1; dot = lower.indexOf('.', dot + 1)) {
    const extension = lower.slice(dot + 1);
    if (theme.fileExtensions[extension]) return url(theme.fileExtensions[extension]);
  }
  const language = LANGUAGE_BY_NAME[lower] ?? LANGUAGE_BY_EXTENSION[lower.slice(lower.lastIndexOf('.') + 1)];
  if (language && theme.languageIds[language]) return url(theme.languageIds[language]);
  return url(theme.file);
}

export function folderIcon(name, expanded) {
  const lower = name.toLowerCase();
  const id = expanded ? theme.folderNamesExpanded[lower] ?? theme.folderExpanded : theme.folderNames[lower] ?? theme.folder;
  return url(id);
}

const LANGUAGE_BY_NAME = { '.gitignore': 'ignore', '.gitattributes': 'git', '.dockerignore': 'ignore' };

export const LANGUAGE_BY_EXTENSION = {
  rs: 'rust', md: 'markdown', toml: 'toml', json: 'json', js: 'javascript', mjs: 'javascript', ts: 'typescript',
  tsx: 'tsx', jsx: 'jsx', css: 'css', html: 'html', yml: 'yaml', yaml: 'yaml', sh: 'shellscript', py: 'python',
};
