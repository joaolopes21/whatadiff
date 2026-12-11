// The page's line to the Agent. The Viewer's Rust side only carries the
// messages: requests go out through `send`, and every line the Agent writes
// comes back through one channel.

const { invoke, Channel } = window.__TAURI__.core;

const waiting = new Map();
const held = new Map();
let nextId = 0;

/** Starts the Agent. `onEvent` receives what it says without being asked. */
export function connect(onEvent) {
  const channel = new Channel();
  channel.onmessage = (message) => {
    if (message.event === 'closed') {
      for (const request of waiting.values()) request.reject(new Error('The Agent stopped.'));
      waiting.clear();
      held.clear();
    }
    if (message.event) return onEvent(message);
    const request = waiting.get(message.id);
    waiting.delete(message.id);
    if (message.err !== undefined) request?.reject(new Error(message.err));
    else request?.resolve(message);
  };
  return invoke('connect', { channel });
}

function request(body) {
  const id = ++nextId;
  return new Promise((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    invoke('send', { line: JSON.stringify({ id, ...body }) }).catch(reject);
  });
}

export const ask = async (op, args) => (await request({ op, ...args })).ok;

/**
 * Asks a question that is asked again every time the repo changes. `slot`
 * names the place its answer is shown. While the answer stays the same the
 * Agent does not send it again, and this returns the very same object, so the
 * caller can compare with `===` to know that nothing changed.
 */
export async function askAgain(slot, op, args) {
  const key = JSON.stringify([op, args]);
  const last = held.get(slot);
  const reply = await request({ op, ...args, etag: last?.key === key ? last.etag : undefined });
  if (reply.same) return last.value;
  held.set(slot, { key, etag: reply.etag, value: reply.ok });
  return reply.ok;
}
