import {
  createEffect,
  createMemo,
  createSignal,
  createStore,
  reconcile,
} from "solid-js";
import { t } from "./language.ts";
import { name } from "./name.ts";
import { poll } from "./poll.ts";

/** How long an answer may take before the person is told. */
const PATIENCE = 15_000;

/** What the server wrote into the page. */
export const onPage = (name: string) =>
  document.querySelector<HTMLMetaElement>(`meta[name=akasha-${name}]`)?.content;

/** Akasha answered, but not with what was asked for. */
export class Refusal extends Error {
  constructor(
    readonly status: number,
    words: string,
    readonly code?: string,
  ) {
    super(words);
  }
}

let isLeaving = false;

/** Several questions can learn at once that the login is over. */
function toLogin() {
  if (!isLeaving) location.assign("/login");
  isLeaving = true;
}

/** Asks the server for something, or sends it a form. Without a patience it is
 * waited for as long as it takes. */
export async function ask<T>(
  path: string,
  form?: URLSearchParams,
  patience: number | null = PATIENCE,
): Promise<T> {
  const answer = await fetch(path, {
    signal: patience === null ? null : AbortSignal.timeout(patience),
    headers: { accept: "application/json" },
    ...(form && { method: "POST", body: form }),
  });
  const said = await answer.json();
  if (answer.status === 401 || said.go?.startsWith("/login")) toLogin();
  if (!answer.ok) throw new Refusal(answer.status, said.error, said.code);
  return said;
}

/** When something was read last. What is told in "minutes ago" follows it. */
export const [clock, setClock] = createSignal(new Date());

const looks = new Set<() => Promise<void>>();

/** Reads everything on the page again, since something was done to it. */
export const lookAgain = () => {
  for (const look of looks) void look();
};

/** What an address of the server tells, kept as it is there. */
export function createReading<T extends object>(of: {
  /** What the server is asked for, or nothing. */
  path: () => string | undefined;
  /** How long what it tells may be out of date, where that is no matter of
   * seconds. */
  every?: number;
}) {
  const [told, setTold] = createStore<{ here?: T }>({});
  const [lost, setLost] = createSignal(false);
  const [refusal, setRefusal] = createSignal<Refusal>();
  const [heard, setHeard] = createSignal<string>();
  let thing: string | undefined;

  const keep = (here: T | undefined) => {
    setTold((all) => {
      if (here && all.here) reconcile(here, name)(all.here);
      else all.here = here;
    });
  };
  // What it is made from may change and say the same. Asking again for that would
  // never end where the answer itself is what changed it.
  const asked = createMemo(() => of.path());
  createEffect(asked, (path) => {
    // What was there stays while more of the same is read.
    if (path?.split("?")[0] !== thing) keep(undefined);
    thing = path?.split("?")[0];
    setRefusal(undefined);
    if (!path) return;
    const reading = poll<T & { page?: string }>({
      read: () => ask(path),
      heard: (said) => {
        // Another Akasha answers than the one this page came from.
        if (said.page && said.page !== onPage("page")) return location.reload();
        keep(said);
        setHeard(path);
        setClock(new Date());
        setLost(false);
        setRefusal(undefined);
      },
      lost: (error) => {
        const refused = error instanceof Refusal ? error : undefined;
        if (refused?.status === 404) keep(undefined);
        setRefusal(refused);
        setLost(!refused);
      },
      isSeen: () => !document.hidden,
      every: of.every,
    });
    const seen = () => {
      if (!document.hidden) void reading.look();
    };
    document.addEventListener("visibilitychange", seen);
    looks.add(reading.look);
    void reading.look();
    return () => {
      reading.stop();
      looks.delete(reading.look);
      document.removeEventListener("visibilitychange", seen);
    };
  });
  /** Whether what is there is the answer to what is asked now, and not to
   * what was asked before. */
  const isCurrent = () => heard() === of.path();
  return { told: () => told.here, isCurrent, lost, refusal };
}

// ---- What the person does

/** What came of the last step, for a moment. */
export const [notice, setNotice] = createSignal<{
  words: string;
  bad?: boolean;
}>();
let fades: ReturnType<typeof setTimeout> | undefined;

export function notify(words: string, bad = false) {
  clearTimeout(fades);
  setNotice({ words, bad });
  fades = setTimeout(() => setNotice(undefined), bad ? 8000 : 3000);
}

/** Why a step came to nothing, in the language of the person. */
export function why(error: unknown): string {
  if (!(error instanceof Refusal))
    return t("Akasha does not answer.", "Akasha から返事がありません。");
  const { status, message, code } = error;
  if (code === "busy")
    return t(
      "The secretary is at work. Try again once the run is over.",
      "いま秘書が動いています。終わってから、もう一度試してください。",
    );
  return (
    {
      403: t(message, "本人だと確かめられませんでした。"),
      404: t(message, "もうないか、途中で変わりました。"),
    }[status] ?? message
  );
}

/** Sends a form as the page of the server did. */
export function submit<T>(
  path: string,
  fields: Record<string, string> | [name: string, value: string][],
  patience?: number | null,
): Promise<T> {
  const form = new URLSearchParams(fields);
  form.set("proof", onPage("proof") ?? "");
  return ask(path, form, patience);
}

/** Sends a form in place of which the browser shows what comes next. */
export function leave(path: string, fields: [name: string, value: string][]) {
  const form = document.createElement("form");
  Object.assign(form, { method: "post", action: path, hidden: true });
  for (const [name, value] of [...fields, ["proof", onPage("proof") ?? ""]]) {
    const field = document.createElement("input");
    Object.assign(field, { type: "hidden", name, value });
    form.append(field);
  }
  document.body.append(form);
  form.submit();
}

/** The same, and tells `done` once it is.
 * Whether it was is the answer. */
export async function send(
  path: string,
  fields: Record<string, string> | [name: string, value: string][],
  done: string,
): Promise<boolean> {
  try {
    await submit(path, fields);
  } catch (error) {
    const reason = why(error);
    notify(
      t(`That was not done. ${reason}`, `できませんでした。${reason}`),
      true,
    );
    return false;
  } finally {
    lookAgain();
  }
  notify(done);
  return true;
}
