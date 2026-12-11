// Finds the letters of a query, in order, inside file names and paths, and
// ranks the files, for Quick Open.

const MAX_QUERY = 64;
const MAX_TARGET = 512;
const CONSECUTIVE = 5;
const scores = new Int32Array(MAX_QUERY * MAX_TARGET);
const cameFrom = new Int16Array(MAX_QUERY * MAX_TARGET);

function letterScore(query, target, i, j) {
  let score = query[i] === target[j] ? 2 : 1;
  if (j === 0) return score + 8;
  const before = target[j - 1];
  if (before === '/' || before === '\\') score += 5;
  else if ('_-. :\'"'.includes(before)) score += 4;
  else if (target[j] !== target[j].toLowerCase() && before === before.toLowerCase()) score += 2;
  return score;
}

/**
 * Scores `query` against `target`. Returns the score and where each letter
 * was found, or nothing when the letters are not all there in order.
 */
export function fuzzy(query, target) {
  const n = Math.min(query.length, MAX_QUERY);
  const m = Math.min(target.length, MAX_TARGET);
  const queryLower = query.toLowerCase();
  const targetLower = target.toLowerCase();
  for (let i = 0, from = 0; i < n; i++) {
    from = targetLower.indexOf(queryLower[i], from) + 1;
    if (from === 0) return undefined;
  }
  // scores[i, j] is the best score with letter i of the query found at j.
  for (let i = 0; i < n; i++) {
    let best = -1;
    let bestAt = -1;
    for (let j = i; j < m; j++) {
      const cell = i * MAX_TARGET + j;
      // The best place for the letter before this one, anywhere to the left.
      if (i > 0 && j > 1 && scores[cell - MAX_TARGET - 2] > best) {
        best = scores[cell - MAX_TARGET - 2];
        bestAt = j - 2;
      }
      scores[cell] = -1;
      if (queryLower[i] !== targetLower[j]) continue;
      let previous = 0;
      let from = -1;
      if (i > 0) {
        const beside = j > 0 ? scores[cell - MAX_TARGET - 1] : -1;
        if (beside !== -1 && beside + CONSECUTIVE >= best) [previous, from] = [beside + CONSECUTIVE, j - 1];
        else if (best !== -1) [previous, from] = [best, bestAt];
        else continue;
      }
      scores[cell] = previous + letterScore(query, target, i, j);
      cameFrom[cell] = from;
    }
  }
  let end = -1;
  for (let j = n - 1; j < m; j++) {
    if (scores[(n - 1) * MAX_TARGET + j] > (end === -1 ? -1 : scores[(n - 1) * MAX_TARGET + end])) end = j;
  }
  if (end === -1) return undefined;
  const positions = new Array(n);
  for (let i = n - 1, j = end; i >= 0; j = cameFrom[i * MAX_TARGET + j], i--) positions[i] = j;
  return { score: scores[(n - 1) * MAX_TARGET + end], positions };
}

/**
 * Ranks file paths for a query. A match inside the file name beats a match
 * spread over the path, as in VS Code. Returns the best `limit`, each with the
 * positions found in its name and in its folder.
 */
export function rankFiles(query, paths, limit) {
  const found = [];
  const wantsPath = query.includes('/');
  const lower = query.toLowerCase();
  for (const path of paths) {
    const slash = path.lastIndexOf('/');
    const name = path.slice(slash + 1);
    const inName = wantsPath ? undefined : fuzzy(query, name);
    if (inName) {
      // The whole name, with or without its extension, comes first. Then a name that starts with the query.
      const nameLower = name.toLowerCase();
      const whole = nameLower === lower || nameLower.slice(0, nameLower.lastIndexOf('.')) === lower;
      const bonus = whole ? 3 << 16 : nameLower.startsWith(lower) ? 2 << 16 : 1 << 16;
      found.push({ path, score: inName.score + bonus, name: inName.positions, dir: [] });
      continue;
    }
    const inPath = fuzzy(query, path);
    if (!inPath) continue;
    found.push({
      path, score: inPath.score,
      name: inPath.positions.filter((p) => p > slash).map((p) => p - slash - 1),
      dir: inPath.positions.filter((p) => p < slash),
    });
  }
  found.sort((a, b) => b.score - a.score || a.path.length - b.path.length || (a.path < b.path ? -1 : 1));
  return found.slice(0, limit);
}
