import {
  type Action,
  actionTitle,
  type CrewQuestion,
  type Wait,
} from "../src/desk.ts";
import { t } from "../src/language.ts";
import { askedFor } from "../src/records.ts";
import { verbOf } from "./calls.ts";
import { askKey } from "./matters.ts";

// What the person chose for each thing that is asked, until they send it. A
// choice holds only for what stood there when it was made.

export interface Pick {
  /** What was asked. */
  of: string;
  /** A choice by its name, or `OWN`. */
  choice: string;
}

/** That the person writes an answer of their own. */
export const OWN = "\0own";

export interface Choice {
  id: string;
  name: string;
  /** The secretary would take this one. */
  isAdvised?: boolean;
}

/** One thing to choose an answer to. */
export interface Part {
  /** What the choice is kept by. */
  key: string;
  /** What was asked when the choice was made. */
  of: string;
  /** Of a question that asks several things, which of them it is. */
  id?: string;
  /** What is asked, where it is asked in words. */
  ask?: string;
  /** Tells it from the others. */
  about: string;
  choices: Choice[];
  /** Whether words of one's own are an answer too. */
  isFree?: boolean;
  /** What the answer was kept by before the question had parts. */
  before?: string;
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

const yourAnswer = () => t("Your answer", "あなたの返事");

/** What there is to choose, or nothing where there is no choice. */
export function partsOf(wait: Wait): Part[] {
  const key = askKey(wait);
  if (wait.kind === "act") return wait.actions.map(partOf);
  if (wait.kind === "crew") {
    const { id, options } = wait.question;
    return [
      {
        key,
        of: String(id),
        about: yourAnswer(),
        choices: options.map(({ id, name }) => ({ id, name })),
      },
    ];
  }
  if (wait.kind !== "question") return [];
  const { question, parts } = wait.task;
  if (!parts.length)
    return [
      {
        key,
        of: question ?? "",
        about: yourAnswer(),
        choices: [],
        isFree: true,
      },
    ];
  return parts
    .filter(({ answer }) => answer === null)
    .map((part, at) => ({
      key: `${key} ${part.id}`,
      of: askedFor(question, part),
      id: part.id,
      ask: part.ask,
      about: part.ask,
      choices: part.choices.map((name) => ({
        id: name,
        name,
        isAdvised: name === part.advised,
      })),
      isFree: true,
      ...(at ? {} : { before: key }),
    }));
}

/** Another one tells that it asks something else by now. */
export const markOf = (wait: Wait) =>
  JSON.stringify(
    wait.kind === "news"
      ? wait.news
      : [wait.id, ...partsOf(wait).map(({ key, of }) => [key, of])],
  );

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
  /** Whether nothing else of it stays open. */
  isWhole: boolean;
}

/** Lets actions out or drops them, as they are now. Words of the person's own
 * go in the place of a text. */
export function actStep(
  what: "send" | "drop",
  actions: Action[],
  own: (key: string) => string | undefined,
): Step {
  const named = actions.map(actionTitle).join(t(", ", "、"));
  const texts = actions.flatMap((action): [string, string][] => {
    const text = own(action.id);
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

const answerStep = (
  ref: string,
  said: { part: Part; answer: string }[],
): Step => {
  const words = said
    .map(({ part: { ask }, answer }) =>
      ask ? t(`${ask}: ${answer}`, `${ask}は「${answer}」`) : answer,
    )
    .join(t(", ", "、"));
  return {
    path: "/tasks",
    fields: [
      ["do", "answer"],
      ["task", ref],
      ...said.flatMap(({ part: { id }, answer }): [string, string][] => [
        ...(id === undefined ? [] : [["part", id] as [string, string]]),
        ["answer", answer],
      ]),
    ],
    words: t(`You answered: ${words}`, `あなたの返事：${words}`),
    keys: said.map(({ part }) => part.key),
  };
};

export const crewStep = (
  question: CrewQuestion,
  option: { id: string; name: string },
): Step => ({
  path: "/crew",
  fields: [
    ["do", "answer"],
    ["question", String(question.id)],
    ["choice", option.id],
  ],
  words: t(`You answered: ${option.name}`, `あなたの返事：${option.name}`),
  keys: [`crew-${question.id}`],
});

/** What is sent for one of them, or nothing while none of it is decided. All
 * that was decided of a question goes at once, since an answer changes what the
 * next one would have to name. */
export function replyTo(
  wait: Wait,
  chosen: (part: Part) => string | undefined,
  own: (key: string) => string | undefined,
): Reply | undefined {
  const parts = partsOf(wait);
  const steps: Step[] = [];
  if (wait.kind === "act") {
    for (const what of ["send", "drop"] as const) {
      const those = wait.actions.filter((one) => chosen(partOf(one)) === what);
      if (those.length) steps.push(actStep(what, those, own));
    }
  } else if (wait.kind === "question") {
    const said = parts.flatMap((part) => {
      const choice = chosen(part);
      const answer = (choice === OWN ? own(part.key) : choice)?.trim();
      return answer ? [{ part, answer }] : [];
    });
    if (said.length) steps.push(answerStep(wait.task.ref, said));
  } else if (wait.kind === "crew") {
    const choice = parts[0] && chosen(parts[0]);
    const option = wait.question.options.find(({ id }) => id === choice);
    if (option) steps.push(crewStep(wait.question, option));
  }
  if (!steps.length) return undefined;
  const many = steps.flatMap(({ keys }) => keys).length;
  return { ask: askKey(wait), steps, isWhole: many === parts.length };
}
