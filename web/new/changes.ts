export interface Change {
  how: "same" | "gone" | "come" | "skip";
  text: string;
}

/** So many lines around a change are told with it. */
const AROUND = 2;
/** Beyond so many pairs of lines they are not compared one by one. */
const MOST = 4_000_000;

const as = (how: Change["how"], lines: string[]): Change[] =>
  lines.map((text) => ({ how, text }));

function compared(a: string[], b: string[]): Change[] {
  if (a.length * b.length > MOST) return [...as("gone", a), ...as("come", b)];
  const wide = b.length + 1;
  /** The most lines that the rests of both have in common. */
  const common = new Uint32Array((a.length + 1) * wide);
  const at = (i: number, j: number) => common[i * wide + j] ?? 0;
  for (let i = a.length - 1; i >= 0; i--)
    for (let j = b.length - 1; j >= 0; j--)
      common[i * wide + j] =
        a[i] === b[j]
          ? at(i + 1, j + 1) + 1
          : Math.max(at(i + 1, j), at(i, j + 1));
  const told: Change[] = [];
  let [i, j] = [0, 0];
  while (i < a.length && j < b.length) {
    if (a[i] === b[j]) {
      told.push({ how: "same", text: a[i++] ?? "" });
      j++;
    } else if (at(i + 1, j) >= at(i, j + 1))
      told.push({ how: "gone", text: a[i++] ?? "" });
    else told.push({ how: "come", text: b[j++] ?? "" });
  }
  return [...told, ...as("gone", a.slice(i)), ...as("come", b.slice(j))];
}

/** What became of a text, line by line, with a little of what stands around
 * it. */
export function changes(before: string, after: string): Change[] {
  const [a, b] = [before.split("\n"), after.split("\n")];
  const least = Math.min(a.length, b.length);
  let start = 0;
  while (start < least && a[start] === b[start]) start++;
  let end = 0;
  while (end < least - start && a.at(-1 - end) === b.at(-1 - end)) end++;
  const all = [
    ...as("same", a.slice(0, start)),
    ...compared(a.slice(start, a.length - end), b.slice(start, b.length - end)),
    ...as("same", a.slice(a.length - end)),
  ];
  const changed = all.flatMap(({ how }, n) => (how === "same" ? [] : n));
  if (!changed.length) return [];
  const near = new Set(
    changed.flatMap((n) =>
      Array.from({ length: 2 * AROUND + 1 }, (_, by) => n + by - AROUND),
    ),
  );
  return all.flatMap((one, n): Change[] =>
    near.has(n)
      ? [one]
      : n === 0 || near.has(n - 1)
        ? [{ how: "skip", text: "" }]
        : [],
  );
}
