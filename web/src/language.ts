/** The language the person set in `config.toml`, or that of their browser. */
const tag = () =>
  globalThis.document?.documentElement.lang ||
  globalThis.navigator?.language ||
  "en";

/** Both wordings stand together, so that neither changes without the other. */
export const t = (en: string, ja: string, language = tag()) =>
  /^ja\b/i.test(language) ? ja : en;

/** A time of today is told by the clock alone. */
export function time(at: string, now = new Date(), language = tag()): string {
  const date = new Date(at);
  const today = date.toDateString() === now.toDateString();
  // Not the tag itself: one such as `x-ours` is a language, but no locale.
  return new Intl.DateTimeFormat(t("en", "ja", language), {
    hour: "numeric",
    minute: "2-digit",
    hourCycle: "h23",
    ...(today ? {} : { month: "short", day: "numeric" }),
  }).format(date);
}

/** How long it has been going on, or took. */
export function span(from: string, to: Date, language = tag()): string {
  const passed = to.getTime() - new Date(from).getTime();
  const minutes = Math.max(0, Math.floor(passed / 60_000));
  if (minutes < 1) return t("just begun", "始まったばかり", language);
  if (minutes < 60) return t(`${minutes} min`, `${minutes}分`, language);
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60];
  return t(`${hours} h ${rest} min`, `${hours}時間${rest}分`, language);
}
