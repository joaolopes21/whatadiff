// Serves the page in a plain browser against a real Agent, to drive it with
// browser tools. It stands in for the Viewer's Rust side: the page finds the
// same `invoke` and `Channel` it finds inside Tauri.
// usage: node dev.mjs <repo> [port]
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

const [repo, port = '8791'] = process.argv.slice(2);
const ui = path.resolve(import.meta.dirname, '../ui');
const agentProgram = path.resolve(import.meta.dirname, '../../target/release/whatadiff');
const TYPES = { html: 'text/html', js: 'text/javascript', css: 'text/css', json: 'application/json', svg: 'image/svg+xml', ttf: 'font/ttf', txt: 'text/plain', wasm: 'application/wasm' };

const SHIM = `<script>
const session = Math.random().toString(36).slice(2);
window.__TAURI__ = { core: {
  Channel: class {},
  invoke: async (command, args) => {
    if (command === 'session') return (await fetch('/dev/session')).json();
    if (command === 'connect') {
      new EventSource('/dev/agent?s=' + session).onmessage = (event) => args.channel.onmessage(JSON.parse(event.data));
    } else if (command === 'send') {
      await fetch('/dev/send?s=' + session, { method: 'POST', body: args.line });
    }
  },
} };
</script>`;

/** One Agent per open page, by the id the page chose. */
const agents = new Map();

http.createServer((request, response) => {
  const url = new URL(request.url, 'http://localhost');
  const session = url.searchParams.get('s');
  if (url.pathname === '/dev/session') {
    return response.end(JSON.stringify(repo
      ? { version: '0.1.0', distro: 'Ubuntu', repo: path.resolve(repo), recent: [] }
      : { version: '0.1.0', recent: [{ distro: 'Ubuntu', repo: '/home/ana/repos/whatadiff' }, { distro: 'Debian', repo: '/srv/site' }] }));
  }
  if (url.pathname === '/dev/agent') {
    agents.get(session)?.kill();
    const agent = spawn(agentProgram, ['agent'], { cwd: repo, stdio: ['pipe', 'pipe', 'inherit'] });
    agents.set(session, agent);
    response.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store' });
    let rest = '';
    agent.stdout.on('data', (chunk) => {
      const lines = (rest + chunk).split('\n');
      rest = lines.pop();
      for (const line of lines) response.write(`data: ${line}\n\n`);
    });
    agent.on('exit', () => response.write(`data: ${JSON.stringify({ event: 'closed', message: '' })}\n\n`));
    request.on('close', () => agent.kill());
    return undefined;
  }
  if (url.pathname === '/dev/send') {
    let body = '';
    request.on('data', (chunk) => { body += chunk; });
    return request.on('end', () => { agents.get(session)?.stdin.write(`${body}\n`); response.end(); });
  }
  const file = path.join(ui, url.pathname === '/' ? 'index.html' : decodeURIComponent(url.pathname));
  if (!file.startsWith(ui) || !fs.existsSync(file)) return response.writeHead(404).end();
  response.writeHead(200, { 'content-type': TYPES[file.split('.').pop()] ?? 'application/octet-stream', 'cache-control': 'no-store' });
  if (file.endsWith('index.html')) return response.end(fs.readFileSync(file, 'utf8').replace('<script', `${SHIM}<script`));
  return fs.createReadStream(file).pipe(response);
}).listen(Number(port), '127.0.0.1', () => console.log(`http://127.0.0.1:${port}`));
