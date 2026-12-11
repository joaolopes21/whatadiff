// Which language a file is written in, by its name. The ids are the ones
// VS Code uses, and monaco.js has a grammar for each.

const BY_NAME = {
  dockerfile: 'docker', containerfile: 'docker', makefile: 'make', gnumakefile: 'make', '.gitignore': 'ignore',
  '.dockerignore': 'ignore', '.npmignore': 'ignore', '.gitattributes': 'git', '.gitmodules': 'ini', '.editorconfig': 'ini',
  '.bashrc': 'shellscript', '.zshrc': 'shellscript', '.profile': 'shellscript', 'cargo.lock': 'toml',
};

const BY_EXTENSION = {
  rs: 'rust', md: 'markdown', toml: 'toml', json: 'json', jsonc: 'jsonc', js: 'javascript', mjs: 'javascript',
  cjs: 'javascript', ts: 'typescript', mts: 'typescript', cts: 'typescript', tsx: 'tsx', jsx: 'jsx', css: 'css',
  scss: 'scss', less: 'less', html: 'html', htm: 'html', vue: 'vue', svelte: 'svelte', yml: 'yaml', yaml: 'yaml',
  sh: 'shellscript', bash: 'shellscript', zsh: 'shellscript', py: 'python', go: 'go', java: 'java', kt: 'kotlin',
  c: 'c', h: 'c', cpp: 'cpp', cc: 'cpp', hpp: 'cpp', cs: 'csharp', php: 'php', rb: 'ruby', swift: 'swift', lua: 'lua',
  sql: 'sql', xml: 'xml', svg: 'xml', xsd: 'xml', xsl: 'xml', csproj: 'xml', props: 'xml', targets: 'xml',
  ps1: 'powershell', psm1: 'powershell', bat: 'bat', cmd: 'bat', ini: 'ini', cfg: 'ini', conf: 'ini', env: 'ini',
  diff: 'diff', patch: 'diff', graphql: 'graphql', gql: 'graphql', bicep: 'bicep', tf: 'terraform', proto: 'proto',
  dockerfile: 'docker', mk: 'make', lock: 'json',
};

export function languageOf(name) {
  const lower = name.toLowerCase();
  return BY_NAME[lower] ?? BY_EXTENSION[lower.slice(lower.lastIndexOf('.') + 1)] ?? 'plaintext';
}

/** The name the Status bar shows for a language id. */
export const LANGUAGE_LABEL = {
  plaintext: 'Plain Text', javascript: 'JavaScript', typescript: 'TypeScript', tsx: 'TypeScript JSX', jsx: 'JavaScript JSX',
  shellscript: 'Shell Script', csharp: 'C#', cpp: 'C++', json: 'JSON', jsonc: 'JSON with Comments', css: 'CSS',
  scss: 'SCSS', html: 'HTML', xml: 'XML', sql: 'SQL', yaml: 'YAML', toml: 'TOML', php: 'PHP', ini: 'Ini',
  docker: 'Dockerfile', make: 'Makefile', powershell: 'PowerShell', bat: 'Batch', graphql: 'GraphQL',
  proto: 'Protocol Buffers', git: 'Git Attributes',
};
