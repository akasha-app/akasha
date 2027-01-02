import type { JSX } from "@solidjs/web";
import { createEffect, For, Match, Show, Switch } from "solid-js";
import type { Desk, Wait } from "../src/desk.ts";
import { t } from "../src/language.ts";
import { Acts } from "./acts.tsx";
import { isSuspect, Suspect } from "./caution.tsx";
import { askKey, type Matter } from "./matters.ts";
import { markOf } from "./picks.ts";
import {
  OfAccount,
  OfChange,
  OfCrew,
  OfOutcome,
  OfSecretary,
} from "./questions.tsx";
import { askPlace, tracesOf } from "./settled.ts";
import { pause } from "./still.ts";
import { type Records, Story } from "./telling.tsx";
import { Line, Ref, Sign } from "./ui.tsx";

// Each thing that waits, until it is answered and after.

const kinds: Partial<
  Record<Wait["kind"], () => [sign: string, words: string]>
> = {
  act: () => ["may", t("To permit", "許可")],
  question: () => ["choose", t("To answer", "質問")],
  crew: () => ["crew", t("The crew asks", "作業係の質問")],
  signin: () => ["login", t("To sign in", "ログイン")],
  report: () => ["report", t("To read", "報告")],
};
/** What sort of answer is asked for. */
const KindOf = (props: { kind: Wait["kind"] }) => (
  <Show when={kinds[props.kind]?.()}>
    {(shown) => (
      <span class="kind-of">
        <Sign name={shown()[0]} />
        {shown()[1]}
      </span>
    )}
  </Show>
);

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

/** One thing that is asked, until it is answered and after. */
export const Ask = (props: {
  ask: string;
  desk: Desk;
  wait?: Wait;
  /** Why it cannot wait. */
  because?: () => JSX.Element;
  isAmongMore?: boolean;
  /** It is asked on another page than the report, which stays in the window
   * and has the address of it. */
  isApart?: boolean;
}) => {
  const as = <K extends Wait["kind"]>(kind: K) => {
    const { wait } = props;
    return wait?.kind === kind
      ? (wait as Extract<Wait, { kind: K }>)
      : undefined;
  };
  // A press that was meant for what stood there before answers nothing.
  let before: string | undefined;
  createEffect(
    () => props.wait && markOf(props.wait),
    (now) => {
      if (before !== undefined && now !== before) pause();
      before = now ?? before;
    },
  );
  const more = () => ({
    ask: props.ask,
    because: props.because,
    isAmongMore: props.isAmongMore,
  });
  return (
    <section
      class={["ask", { settled: !props.wait }]}
      id={props.isApart ? undefined : askPlace(props.ask)}
      data-ask={props.ask}
      data-asks
      tabindex="-1"
    >
      <Traces of={props.ask} isSettled={!props.wait} />
      <Switch>
        <Match when={as("act")}>
          {(wait) => <Acts {...more()} desk={props.desk} wait={wait()} />}
        </Match>
        <Match when={as("question")}>
          {(wait) => <OfSecretary {...more()} wait={wait()} />}
        </Match>
        <Match when={as("crew")}>
          {(wait) => <OfCrew {...more()} desk={props.desk} wait={wait()} />}
        </Match>
        <Match when={as("signin")}>
          {(wait) => <OfAccount {...more()} account={wait().account} />}
        </Match>
        <Match when={as("report")}>
          {(wait) => <OfOutcome {...more()} report={wait().report} />}
        </Match>
        <Match when={as("news")}>
          {(wait) => <OfChange {...more()} news={wait().news} />}
        </Match>
      </Switch>
    </section>
  );
};

export const AskedMatter = (props: {
  matter: Matter;
  /** Those that are asked about in this place. */
  waits: Wait[];
  desk: Desk;
  until: Date;
  since?: Date;
  records: Records;
  /** Until when it is to be answered. */
  due?: JSX.Element;
  because?: (wait: Wait) => JSX.Element;
  /** What else one can say to it. */
  after?: (wait: Wait) => JSX.Element;
  /** It is one of several that are answered together. */
  isAmongMore?: boolean;
}) => {
  const wait = (ask: string) =>
    props.waits.find((wait) => askKey(wait) === ask);
  const live = () => props.matter.asks.flatMap((ask) => wait(ask) ?? []);
  const actions = () =>
    live().flatMap((one) => (one.kind === "act" ? one.actions : []));
  return (
    <article
      class={[
        "matter",
        "form",
        { settled: !live().length, "row-of": !!props.isAmongMore },
      ]}
      data-asks
    >
      <header class="form-head">
        {props.due}
        <h3 data-step tabindex="-1">
          <Show when={live()[0]}>{(one) => <KindOf kind={one().kind} />}</Show>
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
        {(ask) => (
          <Ask
            ask={ask}
            desk={props.desk}
            wait={wait(ask)}
            because={
              props.because &&
              (() => (
                <Show when={wait(ask)}>{(one) => props.because?.(one())}</Show>
              ))
            }
            isAmongMore={props.isAmongMore}
          />
        )}
      </For>
      <Show when={props.matter.task || (props.after && live()[0])}>
        <footer class={["form-foot", { "row-foot": !!props.after }]}>
          <Show when={props.matter.task}>
            {(task) => (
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
            )}
          </Show>
          <Show when={live()[0]}>{(one) => props.after?.(one())}</Show>
        </footer>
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
        // What is answered together with others has its button below them all.
        const at = document.activeElement;
        const button =
          at?.closest(".ask")?.querySelector<HTMLElement>(".bar > .go") ??
          at
            ?.closest(".bundle")
            ?.querySelector<HTMLElement>(".bundle-foot > .go");
        if (button?.matches(":not(:disabled)") && button.checkVisibility())
          button.click();
      };
      document.addEventListener("keydown", press);
      return () => document.removeEventListener("keydown", press);
    },
  );
