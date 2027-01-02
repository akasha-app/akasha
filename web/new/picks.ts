import { type Action, actionTitle, type Wait } from "../src/desk.ts";
import { t } from "../src/language.ts";
import { verbOf } from "./calls.ts";
import { askKey } from "./matters.ts";

// What the person chose for each thing that is asked, until they send it. A
// choice holds only for what stood there when it was made.

export interface Pick {
  /** What was asked. */
  of: string;
  /** A choice by its name. */
  choice: string;
}

export interface Choice {
  id: string;
  name: string;
}

/** One thing to choose an answer to. */
export interface Part {
  /** What the choice is kept by. */
  key: string;
  /** What was asked when the choice was made. */
  of: string;
  /** Tells it from the others. */
  about: string;
  choices: Choice[];
}

export const partOf = (action: Action): Part => ({
  key: action.id,
  of: action.ref,
  about: actionTitle(action),
  choices: [
    { id: "send", name: verbOf(action) },
    { id: "drop", name: t("Drop it", "やめる") },
  ],
});

/** One that was made for something else by now is none. */
export const pickOf = (
  picks: Record<string, Pick | undefined>,
  { key, of }: Part,
) => {
  const pick = picks[key];
  return pick?.of === of ? pick.choice : undefined;
};

/** One thing that is sent. */
export interface Step {
  path: string;
  fields: [string, string][];
  /** What the person said, as it is told after. */
  words: string;
  /** What it answers. */
  keys: string[];
}

export interface Reply {
  ask: string;
  steps: Step[];
}

/** Lets actions out or drops them, as they are now. Words of the person's own
 * go in the place of a text. */
export function actStep(
  what: "send" | "drop",
  actions: Action[],
  own: (action: Action) => string | undefined,
): Step {
  const named = actions.map(actionTitle).join(t(", ", "、"));
  const texts = actions.flatMap((action): [string, string][] => {
    const text = own(action);
    return text === undefined ? [] : [[`text:${action.ref}`, text]];
  });
  return {
    path: "/actions",
    fields: [
      ["do", what],
      ...actions.map(({ ref }): [string, string] => ["ref", ref]),
      ...(what === "send" ? texts : []),
    ],
    words:
      what === "send"
        ? t(`You let it go out: ${named}`, `あなたが進めた：${named}`)
        : t(`You dropped it: ${named}`, `あなたがやめた：${named}`),
    keys: actions.map(({ id }) => id),
  };
}

/** What is sent for one of them, or nothing while none of it is decided. */
export function replyTo(
  wait: Wait & { kind: "act" },
  chosen: (part: Part) => string | undefined,
  own: (action: Action) => string | undefined,
): Reply | undefined {
  const steps = (["send", "drop"] as const).flatMap((what) => {
    const those = wait.actions.filter((one) => chosen(partOf(one)) === what);
    return those.length ? [actStep(what, those, own)] : [];
  });
  return steps.length ? { ask: askKey(wait), steps } : undefined;
}
