import { createEffect, For, Show } from "solid-js";
import type { Desk, Wait } from "../src/desk.ts";
import { t } from "../src/language.ts";
import { Acts } from "./acts.tsx";
import { isSuspect, Suspect } from "./caution.tsx";
import { askKey, type Matter } from "./matters.ts";
import { askPlace, tracesOf } from "./settled.ts";
import { type Records, Story } from "./telling.tsx";
import { Line, Ref, Sign } from "./ui.tsx";

// Each thing that waits, until it is answered and after.

type Act = Wait & { kind: "act" };

/** What the person said to it so far. */
const Traces = (props: { of: string; isSettled: boolean }) => (
  <>
    <For each={tracesOf(props.of)}>
      {(trace) => (
        <Line voice="person" at={trace.at}>
          <p class="trace">{trace.words}</p>
        </Line>
      )}
    </For>
    <Show when={props.isSettled && !tracesOf(props.of).length}>
      <Line>
        <p class="trace">
          {t("This was settled elsewhere.", "ほかの所で済みました。")}
        </p>
      </Line>
    </Show>
  </>
);

const Ask = (props: { ask: string; desk: Desk; wait?: Act }) => (
  <section
    class={["ask", { settled: !props.wait }]}
    id={askPlace(props.ask)}
    data-asks
    tabindex="-1"
  >
    <Traces of={props.ask} isSettled={!props.wait} />
    <Show when={props.wait}>
      {(wait) => <Acts desk={props.desk} ask={props.ask} wait={wait()} />}
    </Show>
  </section>
);

export const AskedMatter = (props: {
  matter: Matter;
  /** Those that are asked about in this place. */
  waits: Wait[];
  desk: Desk;
  until: Date;
  since?: Date;
  records: Records;
}) => {
  const wait = (ask: string) =>
    props.waits.find(
      (wait): wait is Act => wait.kind === "act" && askKey(wait) === ask,
    );
  const actions = () =>
    props.matter.asks.flatMap((ask) => wait(ask)?.actions ?? []);
  return (
    <article class={["matter", "form", { settled: !actions().length }]}>
      <header class="form-head">
        <h3>
          <Show when={actions().length}>
            <span class="kind-of">
              <Sign name="may" />
              {t("To permit", "許可")}
            </span>
          </Show>
          <span>
            {props.matter.title}
            <Suspect when={actions().some(({ shows }) => isSuspect(shows))} />
          </span>
          <Show when={props.matter.task}>
            {(task) => <Ref kind="tasks" of={task()} />}
          </Show>
        </h3>
      </header>
      <For each={props.matter.asks}>
        {(ask) => <Ask ask={ask} desk={props.desk} wait={wait(ask)} />}
      </For>
      <Show when={props.matter.task}>
        {(task) => (
          <footer class="form-foot">
            <Story
              why
              task={task()}
              until={props.until}
              since={props.since}
              records={props.records}
              quoted={actions().flatMap(({ words }) =>
                words.map(({ at }) => at),
              )}
            />
          </footer>
        )}
      </Show>
    </article>
  );
};

/** The keys that answer press the button of the question one is at. */
export const answerByKeys = () =>
  createEffect(
    () => undefined,
    () => {
      const press = (event: KeyboardEvent) => {
        if (event.key !== "Enter" || !(event.metaKey || event.ctrlKey)) return;
        if (event.repeat || document.querySelector("[role=dialog]")) return;
        const ask = document.activeElement?.closest("[data-asks]");
        const button = ask?.querySelector<HTMLElement>(
          ".bar > .go:not(:disabled)",
        );
        if (button?.checkVisibility()) button.click();
      };
      document.addEventListener("keydown", press);
      return () => document.removeEventListener("keydown", press);
    },
  );
