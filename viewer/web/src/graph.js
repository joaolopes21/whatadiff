// The commit Graph, drawn the way VS Code draws it: one small SVG per row,
// lanes 11px apart, rows 22px high.

const W = 11;
const H = 22;
const LANE_COLORS = ['var(--vscode-scmGraph-foreground1)', 'var(--vscode-scmGraph-foreground2)', 'var(--vscode-scmGraph-foreground3)', 'var(--vscode-scmGraph-foreground4)', 'var(--vscode-scmGraph-foreground5)'];
const REF_COLOR = 'var(--vscode-scmGraph-historyItemRefColor)';

/** Gives every commit the lanes that enter its row and the lanes that leave it. */
export function lanes(commits) {
  let next = 0;
  let previous = [];
  return commits.map((commit, row) => {
    const input = previous;
    const output = [];
    let firstParentPlaced = false;
    for (const lane of input) {
      if (lane.id !== commit.id) { output.push(lane); continue; }
      if (!firstParentPlaced && commit.parents.length) {
        output.push({ id: commit.parents[0], color: lane.color });
        firstParentPlaced = true;
      }
    }
    for (let i = firstParentPlaced ? 1 : 0; i < commit.parents.length; i++) {
      const color = row === 0 && i === 0 ? REF_COLOR : LANE_COLORS[next++ % LANE_COLORS.length];
      output.push({ id: commit.parents[i], color });
    }
    previous = output;
    return { commit, input, output };
  });
}

const path = (d, color) => `<path d="${d}" style="stroke:${color}"/>`;

export function rowSvg({ commit, input, output }, isHead) {
  const inputIndex = input.findIndex((lane) => lane.id === commit.id);
  const circle = inputIndex !== -1 ? inputIndex : input.length;
  const circleColor = output[circle]?.color ?? input[circle]?.color ?? REF_COLOR;
  const x = (lane) => W * (lane + 1);
  let out = 0;
  let body = '';

  input.forEach((lane, index) => {
    if (lane.id === commit.id) {
      if (index === circle) out++;
      else body += path(`M ${x(index)} 0 A ${W} ${W} 0 0 1 ${x(index) - W} ${W} H ${x(circle)}`, lane.color);
      return;
    }
    if (out < output.length && lane.id === output[out].id) {
      if (index === out) body += path(`M ${x(index)} 0 V ${H}`, lane.color);
      else body += path(`M ${x(index)} 0 V 6 A 5 5 0 0 1 ${x(index) - 5} ${H / 2} H ${x(out) + 5} A 5 5 0 0 0 ${x(out)} ${H / 2 + 5} V ${H}`, lane.color);
      out++;
    }
  });

  for (let i = 1; i < commit.parents.length; i++) {
    const target = output.findLastIndex((lane) => lane.id === commit.parents[i]);
    if (target === -1) continue;
    body += path(`M ${W * target} ${H / 2} A ${W} ${W} 0 0 1 ${x(target)} ${H} M ${W * target} ${H / 2} H ${x(circle)}`, output[target].color);
  }
  if (inputIndex !== -1) body += path(`M ${x(circle)} 0 V ${H / 2}`, input[inputIndex].color);
  if (commit.parents.length) body += path(`M ${x(circle)} ${H / 2} V ${H}`, circleColor);

  const dot = (r, stroke, fill) => `<circle cx="${x(circle)}" cy="${H / 2}" r="${r}" style="stroke-width:${stroke}px${fill ? `;fill:${circleColor}` : ''}"/>`;
  if (isHead) body += dot(7, 2, true) + dot(2, 4, false);
  else if (commit.parents.length > 1) body += dot(6, 2, true) + dot(3, 2, true);
  else body += dot(5, 2, true);

  const width = W * (Math.max(input.length, output.length, 1) + 1);
  return `<svg class="graph" width="${width}" height="${H}">${body}</svg>`;
}

/** The lines that pass beside the rows listed under an expanded commit. */
export function throughSvg({ input, output }) {
  const body = output.map((lane, index) => path(`M ${W * (index + 1)} 0 V ${H}`, lane.color)).join('');
  const width = W * (Math.max(input.length, output.length, 1) + 1);
  return `<svg class="graph" width="${width}" height="${H}">${body}</svg>`;
}
