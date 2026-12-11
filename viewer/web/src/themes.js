// The Themes, in the order the picker lists them.
//
// The first two have their window colors written by hand in ui/themes.css.
// The others are files of Shiki's collection, named by `shiki`, and
// themes.mjs works their window colors out of each file.

export const THEMES = [
  { id: 'monokai', label: 'Monokai One Dark Vivid' },
  { id: 'terminal-pro', label: 'Terminal Pro' },
  { id: 'dark-plus', label: 'Dark+', shiki: true },
  { id: 'github-dark', label: 'GitHub Dark', shiki: true },
  { id: 'github-dark-dimmed', label: 'GitHub Dark Dimmed', shiki: true },
  { id: 'one-dark-pro', label: 'One Dark Pro', shiki: true },
  { id: 'dracula', label: 'Dracula', shiki: true },
  { id: 'tokyo-night', label: 'Tokyo Night', shiki: true },
  { id: 'catppuccin-mocha', label: 'Catppuccin Mocha', shiki: true },
  { id: 'nord', label: 'Nord', shiki: true },
  { id: 'gruvbox-dark-medium', label: 'Gruvbox Dark', shiki: true },
  { id: 'solarized-dark', label: 'Solarized Dark', shiki: true },
  { id: 'night-owl', label: 'Night Owl', shiki: true },
  { id: 'rose-pine', label: 'Rosé Pine', shiki: true },
  { id: 'ayu-dark', label: 'Ayu Dark', shiki: true },
];
