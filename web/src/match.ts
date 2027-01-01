const plain = (words: string) => words.normalize("NFKC").toLowerCase();

/** What tells whether a text holds every word the person wrote. */
export function matcher(words: string): (text: string) => boolean {
  const wanted = plain(words).split(/\s+/).filter(Boolean);
  return (text) => {
    const held = plain(text);
    return wanted.every((word) => held.includes(word));
  };
}
