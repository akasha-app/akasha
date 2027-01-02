/** What is asked, apart from what it rests on. The secretary writes both in one
 * text, and only the question is to catch the eye. */
export function questionOf(text: string): {
  question: string;
  grounds: string;
} {
  const parts = text
    .trim()
    .split(/\n\s*\n/)
    .filter((one) => one.trim());
  const asks = parts.findIndex((one) => /[?？]/.test(one));
  const at = Math.max(asks, 0);
  return {
    question: parts[at] ?? "",
    grounds: parts.filter((_, index) => index !== at).join("\n\n"),
  };
}
