import type { JSX } from "@solidjs/web";
import { createSignal, createStore, createUniqueId, For, Show } from "solid-js";
import type { Action, Wait } from "../src/desk.ts";
import { t } from "../src/language.ts";
import { send } from "../src/server.ts";
import {
  OWN,
  type Part,
  type Pick,
  partsOf,
  pickOf,
  type Reply,
  replyTo,
} from "./picks.ts";
import { leaveTrace, returning } from "./settled.ts";
import { pause } from "./still.ts";
import { Sign, Warn } from "./ui.tsx";

const [picks, setPicks] = createStore<Record<string, Pick | undefined>>({});
const [owns, setOwns] = createStore<Record<string, string>>({});

/** What the person wrote in the place of a text, until it goes out. */
export const ownOf = (key: string): string | undefined => owns[key];
export const write = ({ id }: Action, text: string) =>
  setOwns((all) => {
    all[id] = text;
  });
const choose = (key: string, pick?: Pick) =>
  setPicks((all) => {
    if (pick) all[key] = pick;
    else delete all[key];
  });

export const replyOf = (wait: Wait) =>
  replyTo(wait, (part) => pickOf(picks, part), ownOf);

const [isSending, setSending] = createSignal(false);

type Said = Omit<Reply, "isWhole">;

/** Sends each step by itself. What does not come through stays as it was.
 * Whether all of it did is the answer. */
export async function reply(...all: Said[]): Promise<boolean> {
  // A second press would answer what was answered already.
  if (isSending()) return false;
  setSending(true);
  let isWhole = true;
  // What is sent is what there was when the person pressed.
  const sent = new Map(
    all
      .flatMap(({ steps }) => steps)
      .flatMap(({ keys }) => keys)
      .map((key) => [
        key,
        { own: owns[key], of: picks[key]?.of, choice: picks[key]?.choice },
      ]),
  );
  try {
    for (const { ask, steps } of all) {
      const said: string[] = [];
      for (const { path, fields, words, keys } of steps) {
        if (!(await send(path, fields, words))) continue;
        said.push(words);
        // What the person wrote or chose meanwhile was not sent.
        for (const key of keys) {
          const { own, of, choice } = sent.get(key) ?? {};
          if (owns[key] !== own) continue;
          setOwns((all) => {
            delete all[key];
          });
          if (picks[key]?.of === of && picks[key]?.choice === choice)
            choose(key);
        }
      }
      if (said.length) leaveTrace(ask, said.join(t(". ", "。")));
      if (said.length < steps.length) isWhole = false;
    }
  } finally {
    setSending(false);
    pause();
  }
  return isWhole;
}

/** The same, and the person goes on from where they answered. */
export async function answer(one: Said) {
  const back = returning(one.ask);
  await reply(one);
  back();
}

/** The answers there are to what is asked. None is chosen at first, and what
 * the secretary would take is only marked. */
export const OnePart = (props: { part: Part; more?: JSX.Element }) => {
  // One question can stand in two places, and radios of one name are one group.
  const name = createUniqueId();
  const chosen = () => pickOf(picks, props.part);
  const many = () => props.part.choices.length;
  const begun = () => {
    const { before } = props.part;
    return before === undefined ? undefined : owns[before];
  };
  const draft = () => owns[props.part.key] ?? begun() ?? "";
  /** What was chosen or written was for what was asked before. */
  const isStale = () => {
    if (!props.part.isFree || chosen() !== undefined) return false;
    return !!picks[props.part.key] || !!begun()?.trim();
  };
  const set = (choice: string) => {
    const { key, of, before } = props.part;
    const text = draft();
    choose(key, { of, choice });
    if (before === undefined || owns[before] === undefined) return;
    setOwns((all) => {
      all[key] = text;
      delete all[before];
    });
  };
  const setOwn = (text: string) => {
    set(OWN);
    setOwns((all) => {
      all[props.part.key] = text;
    });
  };
  return (
    <fieldset class="picks">
      <legend class={{ hush: !props.part.ask }}>{props.part.about}</legend>
      <Show when={isStale()}>
        <Warn>
          {t(
            "The question changed meanwhile. Change your answer to fit it.",
            "質問が変わりました。返事を直すと送れます。",
          )}
        </Warn>
      </Show>
      <For each={props.part.choices} keyed={(one) => one.id}>
        {(one) => (
          <label>
            <input
              type="radio"
              name={name}
              checked={chosen() === one().id}
              onChange={() => set(one().id)}
            />
            <span>{one().name}</span>
            <Show when={one().isAdvised}>
              <small>
                <Sign name="advice" />
                {t("The secretary would", "秘書のすすめ")}
              </small>
            </Show>
          </label>
        )}
      </For>
      <Show when={props.part.isFree && many()}>
        <label>
          <input
            type="radio"
            name={name}
            checked={chosen() === OWN}
            onChange={() => set(OWN)}
          />
          <span>{t("Write another answer", "別の返事を書く")}</span>
          <Sign name="pencil" />
        </label>
      </Show>
      <Show
        when={
          props.part.isFree &&
          (!many() || chosen() === OWN || (isStale() && draft()))
        }
      >
        <textarea
          rows="2"
          aria-label={props.part.about}
          placeholder={t("Your answer", "あなたの返事")}
          value={draft()}
          onInput={(event) => setOwn(event.currentTarget.value)}
        />
      </Show>
      <Show when={many() && chosen() !== undefined}>
        <button
          type="button"
          class="acts"
          onClick={(event) => {
            // The button goes, and the focus is not to go with it.
            event.currentTarget
              .closest("fieldset")
              ?.querySelector("input")
              ?.focus();
            choose(props.part.key);
          }}
        >
          {t("Not decided yet", "まだ決めない")}
        </button>
      </Show>
      {props.more}
    </fieldset>
  );
};

export const Choices = (props: { wait: Wait }) => (
  <For each={partsOf(props.wait)} keyed={(part) => part.key}>
    {(part) => <OnePart part={part()} />}
  </For>
);
