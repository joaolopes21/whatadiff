// The icon of a file or folder name. The side that reads the repo resolves
// names against the VS Code icon theme (see collect.mjs), because the theme's
// mapping is 459 KB of JSON that cost the page about 4 MB.

let icons;

export function useIcons(resolved) {
  icons = resolved;
}

export const fileIcon = (name) => `icons/${icons.files[name] ?? icons.file}`;

export const folderIcon = (name, expanded) => `icons/${(icons.folders[name] ?? icons.folder)[expanded ? 1 : 0]}`;

export const LANGUAGE_BY_EXTENSION = {
  rs: 'rust', md: 'markdown', toml: 'toml', json: 'json', js: 'javascript', mjs: 'javascript', ts: 'typescript',
  tsx: 'tsx', jsx: 'jsx', css: 'css', html: 'html', yml: 'yaml', yaml: 'yaml', sh: 'shellscript', py: 'python',
};
