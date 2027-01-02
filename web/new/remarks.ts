/** Takes the remarks of HTML out of a text, in which they stand as letters
 * once the server drew it. One without an end stays. */
export function withoutRemarks(text: string, take?: (one: string) => void) {
  let rest = "";
  let from = 0;
  for (;;) {
    const start = text.indexOf("<!--", from);
    const end = start < 0 ? -1 : text.indexOf("-->", start + 4);
    if (end < 0) return rest + text.slice(from);
    take?.(text.slice(start, end + 3));
    rest += `${text.slice(from, start)} `;
    from = end + 3;
  }
}
