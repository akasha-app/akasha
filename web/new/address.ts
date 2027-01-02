/** The pages there are. Every other address is for the server to answer. */
const OURS = [
  "",
  "accounts",
  "wait",
  "now",
  "more",
  "tasks",
  "inbox",
  "journal",
  "sent",
  "ledger",
  "rules",
  "ais",
  "settings",
  "day",
  "report",
  "diary",
  "archive",
];

/** Pages that are gone. Notices and bookmarks still lead there. */
const MOVED: Record<string, string> = {
  "/more": "/settings",
  "/day": "/",
  "/report": "/",
};

export function isOurs(path: string) {
  const [plain = ""] = path.split(/[?#]/);
  return OURS.includes(plain.split("/")[1] ?? "");
}

/** The address a thing is shown under, where that is another. */
export function movedTo(path: string, search = ""): string | undefined {
  // An entry of the ledger is shown with the call it is about.
  const call = new URLSearchParams(search).get("call");
  if (path === "/ledger" && call) return `/sent/${encodeURIComponent(call)}`;
  const brief = /^\/wait\/brief-(\d+)$/.exec(path);
  if (brief) return `/report/${brief[1]}`;
  return MOVED[path.replace(/\/$/, "")];
}

/** Whether it is the report of today, which the questions are a part of. */
export const isReport = (path: string) => /^\/(?:wait(?:\/.*)?)?$/.test(path);
