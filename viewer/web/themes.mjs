// Writes into ../ui/themes what the page needs of each Theme:
//   <id>.json   the Theme as VS Code stores it, for the editor's colors
//   more.css    the window's colors of the Themes that come from Shiki
// monokai.json is not written here. collect.mjs copies it from the user's VS Code.
// usage: node themes.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { THEMES } from './src/themes.js';

const here = path.dirname(fileURLToPath(import.meta.url));
const out = path.join(here, '../ui/themes');
fs.mkdirSync(out, { recursive: true });
fs.copyFileSync(path.join(here, 'src/terminal-pro.json'), path.join(out, 'terminal-pro.json'));

const mix = (color, percent, base = 'transparent') => `color-mix(in srgb, ${color} ${percent}%, ${base})`;

/**
 * The window's colors for a Theme, by the name VS Code gives each. A color the
 * Theme does not set takes VS Code's default for dark themes, or is worked out
 * of the Theme's text and background colors.
 */
function windowColors(colors) {
  const pick = (...ids) => ids.map((id) => colors[id]).find(Boolean);
  const editor = pick('editor.background') ?? '#1e1e1e';
  const side = pick('sideBar.background') ?? editor;
  const text = pick('sideBar.foreground', 'foreground', 'editor.foreground') ?? '#cccccc';
  const focus = pick('focusBorder') ?? '#007fd4';
  // The quiet selection VS Code draws in a list that does not have the keyboard. Its loud one hides the status colors of the names.
  const selection = pick('list.inactiveSelectionBackground') ?? mix(text, 14);
  const selectionText = pick('list.inactiveSelectionForeground') ?? text;
  const badge = pick('badge.background') ?? '#4d4d4d';
  return {
    '--vscode-sideBar-background': side,
    '--vscode-editor-background': editor,
    '--vscode-foreground': text,
    '--vscode-descriptionForeground': pick('descriptionForeground') ?? mix(text, 70),
    '--vscode-focusBorder': focus,
    '--vscode-icon-foreground': pick('icon.foreground') ?? '#c5c5c5',
    '--vscode-errorForeground': pick('errorForeground') ?? '#f48771',
    '--vscode-textLink-foreground': pick('textLink.foreground') ?? '#3794ff',
    '--vscode-input-background': pick('input.background') ?? mix(text, 8, side),
    '--vscode-input-foreground': pick('input.foreground') ?? text,
    '--vscode-input-placeholderForeground': pick('input.placeholderForeground') ?? mix(text, 50),
    '--vscode-inputOption-activeBackground': pick('inputOption.activeBackground') ?? mix(focus, 40),
    '--vscode-inputOption-activeBorder': pick('inputOption.activeBorder') ?? focus,
    '--vscode-inputOption-activeForeground': pick('inputOption.activeForeground') ?? '#ffffff',
    '--vscode-inputOption-hoverBackground': pick('inputOption.hoverBackground') ?? 'rgba(90, 93, 94, 0.5)',
    '--vscode-inputValidation-infoBackground': pick('inputValidation.infoBackground') ?? '#063b49',
    '--vscode-button-background': pick('button.background') ?? '#0e639c',
    '--vscode-button-foreground': pick('button.foreground') ?? '#ffffff',
    '--vscode-quickInput-background': pick('quickInput.background', 'editorWidget.background') ?? side,
    '--vscode-quickInput-foreground': pick('quickInput.foreground', 'editorWidget.foreground') ?? text,
    '--vscode-quickInputList-focusBackground': pick('quickInputList.focusBackground', 'list.activeSelectionBackground') ?? '#04395e',
    '--vscode-quickInputList-focusForeground': pick('quickInputList.focusForeground', 'list.activeSelectionForeground') ?? '#ffffff',
    '--vscode-list-activeSelectionBackground': selection,
    '--vscode-list-activeSelectionForeground': selectionText,
    '--vscode-list-focusOutline': pick('list.focusOutline') ?? focus,
    '--vscode-list-hoverBackground': pick('list.hoverBackground') ?? '#2a2d2e',
    '--vscode-list-highlightForeground': pick('list.highlightForeground') ?? '#2aaaff',
    '--vscode-editor-findMatchHighlightBackground': pick('editor.findMatchHighlightBackground') ?? 'rgba(234, 92, 0, 0.33)',
    '--vscode-search-resultsInfoForeground': mix(text, 65),
    '--vscode-badge-background': badge,
    '--vscode-badge-foreground': pick('badge.foreground') ?? '#ffffff',
    '--vscode-activityBar-foreground': pick('activityBar.foreground') ?? '#ffffff',
    '--vscode-activityBar-inactiveForeground': pick('activityBar.inactiveForeground') ?? mix('#ffffff', 40),
    '--vscode-activityBarBadge-background': pick('activityBarBadge.background') ?? '#007acc',
    '--vscode-activityBarBadge-foreground': pick('activityBarBadge.foreground') ?? '#ffffff',
    '--vscode-breadcrumb-foreground': pick('breadcrumb.foreground') ?? mix(text, 80),
    '--vscode-gitDecoration-addedResourceForeground': pick('gitDecoration.addedResourceForeground') ?? '#81b88b',
    '--vscode-gitDecoration-conflictingResourceForeground': pick('gitDecoration.conflictingResourceForeground') ?? '#e4676b',
    '--vscode-gitDecoration-deletedResourceForeground': pick('gitDecoration.deletedResourceForeground') ?? '#c74e39',
    '--vscode-gitDecoration-ignoredResourceForeground': pick('gitDecoration.ignoredResourceForeground') ?? '#8c8c8c',
    '--vscode-gitDecoration-modifiedResourceForeground': pick('gitDecoration.modifiedResourceForeground') ?? '#e2c08d',
    '--vscode-gitDecoration-renamedResourceForeground': pick('gitDecoration.renamedResourceForeground') ?? '#73c991',
    '--vscode-gitDecoration-untrackedResourceForeground': pick('gitDecoration.untrackedResourceForeground') ?? '#73c991',
    '--vscode-scmGraph-foreground1': '#ffb000',
    '--vscode-scmGraph-foreground2': '#dc267f',
    '--vscode-scmGraph-foreground3': '#994f00',
    '--vscode-scmGraph-foreground4': '#40b0a6',
    '--vscode-scmGraph-foreground5': '#b66dff',
    '--vscode-scmGraph-historyItemRefColor': '#59a4f9',
    '--vscode-scmGraph-historyItemRemoteRefColor': '#b180d7',
    '--vscode-scmGraph-historyItemHoverLabelForeground': editor,
    '--vscode-scmGraph-historyItemHoverDefaultLabelBackground': badge,
    '--vscode-scmGraph-historyItemHoverDefaultLabelForeground': pick('badge.foreground') ?? '#ffffff',
    '--vscode-scrollbarSlider-background': pick('scrollbarSlider.background') ?? 'rgba(121, 121, 121, 0.4)',
    '--vscode-scrollbarSlider-hoverBackground': pick('scrollbarSlider.hoverBackground') ?? 'rgba(100, 100, 100, 0.7)',
    '--vscode-scrollbarSlider-activeBackground': pick('scrollbarSlider.activeBackground') ?? 'rgba(191, 191, 191, 0.4)',
    // The Status bar has no background of its own here, so a theme's color for text on its colored bar does not fit.
    '--vscode-statusBar-foreground': mix(text, 60),
    '--vscode-statusBarItem-hoverBackground': mix(text, 12),
    '--vscode-editorGroupHeader-tabsBackground': pick('editorGroupHeader.tabsBackground') ?? side,
    '--vscode-tab-activeForeground': pick('tab.activeForeground') ?? '#ffffff',
    '--vscode-toolbar-hoverBackground': pick('toolbar.hoverBackground') ?? 'rgba(90, 93, 94, 0.31)',
    '--vscode-tree-indentGuidesStroke': pick('tree.indentGuidesStroke') ?? '#585858',
    '--vscode-tree-inactiveIndentGuidesStroke': mix(pick('tree.indentGuidesStroke') ?? '#585858', 40),
    '--vscode-diffEditor-diagonalFill': pick('diffEditor.diagonalFill') ?? 'rgba(204, 204, 204, 0.2)',
    // Many themes give their borders the color of the background. The cards need one that shows.
    '--card-border': mix(text, 13, side),
    '--image-squares': 'rgb(20, 20, 20)',
    '--activity-indicator': mix(text, 14),
  };
}

// Every color the hand-written Themes set must be set for the others too.
const byHand = fs.readFileSync(path.join(here, '../ui/themes.css'), 'utf8');
const needed = new Set(byHand.slice(0, byHand.indexOf('}')).match(/--[\w-]+(?=:)/g));

let css = '/* Written by themes.mjs. */\n';
for (const { id, shiki } of THEMES) {
  if (!shiki) continue;
  const theme = (await import(`@shikijs/themes/${id}`)).default;
  if (theme.type !== 'dark') throw new Error(`${id} is not a dark theme`);
  fs.writeFileSync(path.join(out, `${id}.json`), JSON.stringify({ name: id, type: theme.type, colors: theme.colors, tokenColors: theme.tokenColors ?? theme.settings }));
  const colors = windowColors(theme.colors ?? {});
  const missing = [...needed].filter((name) => !(name in colors));
  if (missing.length) throw new Error(`no value for ${missing.join(', ')}`);
  css += `.theme-${id} {\n${Object.entries(colors).map(([name, value]) => `  ${name}: ${value};`).join('\n')}\n}\n`;
}
fs.writeFileSync(path.join(out, 'more.css'), css);
