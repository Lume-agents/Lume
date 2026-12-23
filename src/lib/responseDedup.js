/** @param {string | null | undefined} value */
function chatTextKey(value) {
  return String(value ?? "")
    .replace(/\r\n?/g, "\n")
    .replace(/[ \t]+$/gm, "")
    .trim();
}

const semanticSeparator = (() => {
  try {
    return new RegExp("[^\\p{L}\\p{N}]+", "gu");
  } catch {
    return /[^a-z0-9\u00c0-\u024f\u0370-\u052f\u1e00-\u1eff\u3040-\u30ff\u3400-\u9fff]+/gi;
  }
})();

/** @param {string | null | undefined} value */
function comparableResponseText(value) {
  return chatTextKey(value).replace(/(?:…|\.\.\.)$/, "").trimEnd();
}

/** @param {string | null | undefined} value */
function semanticResponseText(value) {
  return comparableResponseText(value)
    .normalize("NFKC")
    .toLocaleLowerCase("en-US")
    .replace(/```[a-z0-9_+-]*/gi, " ")
    .replace(semanticSeparator, " ")
    .trim()
    .replace(/\s+/g, " ");
}

/**
 * What two texts are compared by. Each part is worked out the first time it is needed.
 * @typedef {{ key: string, compact?: string, words?: Set<string>, semantic?: string }} Comparable
 */

/**
 * The texts compared lately. Every step of an agent compares the answers of the conversation with one another again,
 * and preparing the same sixty answers each time kept the window busy for a third of a second.
 * @type {Map<string, Comparable>}
 */
const comparables = new Map();
const MAX_COMPARABLES = 600;

/** @param {string | null | undefined} value @returns {Comparable} */
function comparable(value) {
  const text = String(value ?? "");
  const known = comparables.get(text);
  if (known) return known;
  const made = { key: comparableResponseText(text) };
  // The oldest go first; one that is still in use only has to be prepared once more.
  if (comparables.size >= MAX_COMPARABLES) {
    for (const old of [...comparables.keys()].slice(0, MAX_COMPARABLES / 4)) comparables.delete(old);
  }
  comparables.set(text, made);
  return made;
}

/** @param {Comparable} text */
function semanticOf(text) {
  return (text.semantic ??= semanticResponseText(text.key));
}

/** @param {Comparable} text */
function compactOf(text) {
  return (text.compact ??= semanticOf(text).replace(/\s+/g, ""));
}

/** @param {Comparable} text */
function wordsOf(text) {
  return (text.words ??= new Set(semanticOf(text).split(" ").filter((word) => word.length >= 3)));
}

/**
 * @param {string | null | undefined} left
 * @param {string | null | undefined} right
 */
export function sameResponseText(left, right) {
  const leftText = comparable(left);
  const rightText = comparable(right);
  const leftKey = leftText.key;
  const rightKey = rightText.key;
  if (!leftKey || !rightKey) return false;
  if (leftKey === rightKey) return true;

  const [shorter, longer] =
    leftKey.length <= rightKey.length ? [leftKey, rightKey] : [rightKey, leftKey];
  if (shorter.length >= 256 && longer.startsWith(shorter)) return true;

  const leftCompact = compactOf(leftText);
  const rightCompact = compactOf(rightText);
  if (!leftCompact || !rightCompact) return false;
  if (leftCompact === rightCompact) return true;

  const [compactShorter, compactLonger] = leftCompact.length <= rightCompact.length
    ? [leftCompact, rightCompact]
    : [rightCompact, leftCompact];
  if (compactShorter.length >= 120 && compactLonger.startsWith(compactShorter)) {
    return true;
  }
  if (compactShorter.length / compactLonger.length < 0.72) return false;

  const leftWords = wordsOf(leftText);
  const rightWords = wordsOf(rightText);
  const fewer = Math.min(leftWords.size, rightWords.size);
  if (fewer < 12) return false;
  let sharedWords = 0;
  for (const word of leftWords) if (rightWords.has(word)) sharedWords += 1;
  return sharedWords / fewer >= 0.9;
}

/**
 * @param {string | undefined} current
 * @param {string | undefined} candidate
 * @param {number} currentCreatedAt
 * @param {number} candidateCreatedAt
 * @returns {string | undefined}
 */
export function latestResponseText(
  current,
  candidate,
  currentCreatedAt = 0,
  candidateCreatedAt = 0,
) {
  if (!chatTextKey(candidate)) return current;
  if (!chatTextKey(current)) return candidate;
  return Number(candidateCreatedAt) >= Number(currentCreatedAt) ? candidate : current;
}
