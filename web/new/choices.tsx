import type { JSX } from "@solidjs/web";
import { createSignal, createStore, createUniqueId, For, Show } from "solid-js";
import type { Action, Wait } from "../src/desk.ts";
import { t } from "../src/language.ts";
import { send } from "../src/server.ts";
import { type Part, type Pick, pickOf, type Reply, replyTo } from "./picks.ts";
import { leaveTrace, returning } from "./settled.ts";
import { pause } from "./still.ts";

const [picks, setPicks] = createStore<Record<string, Pick | undefined>>({});
const [owns, setOwns] = createStore<Record<string, string>>({});

/** What the person wrote in the place of a text, until it goes out. */
export const ownOf = ({ id }: Action): string | undefined => owns[id];
export const write = (action: Action, text: string) =>
  setOwns((all) => {
    all[action.id] = text;
  });
const choose = (key: string, pick?: Pick) =>
  setPicks((all) => {
    if (pick) all[key] = pick;
    else delete all[key];
  });

export const replyOf = (wait: Wait & { kind: "act" }) =>
  replyTo(wait, (part) => pickOf(picks, part), ownOf);

const [isSending, setSending] = createSignal(false);

/** Sends each step by itself. What does not come through stays as it was.
 * Whether all of it did is the answer. */
export async function reply({ ask, steps }: Reply): Promise<boolean> {
  // A second press would answer what was answered already.
  if (isSending()) return false;
  setSending(true);
  const said: string[] = [];
  try {
    for (const { path, fields, words, keys } of steps) {
      const sent = keys.map((key) => ({
        key,
        own: owns[key],
        of: picks[key]?.of,
      }));
      if (!(await send(path, fields, words))) continue;
      said.push(words);
      // What the person wrote or chose meanwhile was not sent.
      for (const { key, of } of sent) if (picks[key]?.of === of) choose(key);
      setOwns((all) => {
        for (const { key, own } of sent) if (all[key] === own) delete all[key];
      });
    }
  } finally {
    setSending(false);
    pause();
  }
  if (said.length) leaveTrace(ask, said.join(t(". ", "。")));
  return said.length === steps.length;
}

/** The same, and the person goes on from where they answered. */
export async function answer(one: Reply) {
  const back = returning(one.ask);
  await reply(one);
  back();
}

/** The answers there are to what is asked. None is chosen at first. */
export const OnePart = (props: { part: Part; more?: JSX.Element }) => {
  // One question can stand in two places, and radios of one name are one group.
  const name = createUniqueId();
  const chosen = () => pickOf(picks, props.part);
  return (
    <fieldset class="picks">
      <legend class="hush">{props.part.about}</legend>
      <For each={props.part.choices} keyed={(one) => one.id}>
        {(one) => (
          <label>
            <input
              type="radio"
              name={name}
              checked={chosen() === one().id}
              onChange={() =>
                choose(props.part.key, {
                  of: props.part.of,
                  choice: one().id,
                })
              }
            />
            <span>{one().name}</span>
          </label>
        )}
      </For>
      <Show when={chosen() !== undefined}>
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
