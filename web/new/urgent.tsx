import { createEffect, createSignal, For, Show } from "solid-js";
import type { Desk, Wait } from "../src/desk.ts";
import { span, t, time } from "../src/language.ts";
import { clock } from "../src/server.ts";
import { AskedMatter } from "./asked.tsx";
import { reply, replyOf } from "./choices.tsx";
import { askKey, isAmong, type Matter, namesOf } from "./matters.ts";
import { partsOf, type Reply } from "./picks.ts";
import type { Briefs, Pressing } from "./reports.ts";
import { returning } from "./settled.ts";
import type { Records } from "./telling.tsx";
import { Figures, Said, Sign } from "./ui.tsx";

// All that cannot wait on one sheet. Each thing gets an answer of its own, and
// only what the person decided on is sent. None of it is answered for them.

const HOUR = 3_600_000;
/** A dial is full while this much is left. */
const DIAL = 6 * HOUR;

/** Until when it is of use. How near that is, words and weight tell as well. */
const Due = (props: { at: string }) => {
  const left = () => Date.parse(props.at) - clock().getTime();
  const nearness = () =>
    left() < HOUR ? "now" : left() < 3 * HOUR ? "near" : "far";
  return (
    <p class={["due", nearness()]}>
      <span
        class="dial"
        aria-hidden="true"
        ref={(dial) => {
          createEffect(left, (left) => {
            const part = Math.max(0, Math.min(1, left / DIAL));
            dial.style.setProperty("--left", `${part * 100}%`);
          });
        }}
      />
      <strong>
        <Figures
          of={t(
            `by ${time(props.at, clock())}`,
            `${time(props.at, clock())} まで`,
          )}
        />
      </strong>
      <span>
        {left() > 0
          ? t(
              `${span(clock().toISOString(), new Date(props.at))} left`,
              `あと${span(clock().toISOString(), new Date(props.at))}`,
            )
          : t("its time is over", "過ぎています")}
      </span>
    </p>
  );
};

/** Why it cannot wait. */
const Because = (props: { of?: Pressing }) => (
  <>
    <Show when={props.of?.again}>
      <p class="once-more">
        {t(
          "You put this off. This is the one time you are told again.",
          "「あとで」にしたものです。お知らせは、これが最後です。",
        )}
      </p>
    </Show>
    <Show when={props.of?.why}>{(why) => <Said>{why()}</Said>}</Show>
  </>
);

const Defer = (props: {
  wait: Wait;
  /** Those of its names that are urgent. */
  of: Pressing[];
  after: () => void;
}) => {
  const say = async (
    why: "put_off" | "can_wait",
    names: string[],
    words: string,
  ) => {
    const fields = [["why", why], ...names.map((name) => ["wait", name])] as [
      string,
      string,
    ][];
    const step = { path: "/later", fields, words, keys: [] };
    const ask = askKey(props.wait);
    const back = returning(ask, props.after);
    if (await reply({ ask, steps: [step] })) back();
  };
  // Where one of them can be told of no more, none of them is put off.
  const remind = () =>
    props.of.every((one) => one.remind) ? props.of[0]?.remind : undefined;
  return (
    <>
      <Show when={remind()}>
        {(at) => (
          <button
            type="button"
            class="acts"
            onClick={() =>
              void say(
                "put_off",
                props.of.map(({ wait }) => wait),
                t(
                  `You put it off until ${time(at(), clock())}`,
                  `${time(at(), clock())} まで、あとにした`,
                ),
              )
            }
          >
            <Sign name="clock" />
            {t(
              `Later, once more at ${time(at(), clock())}`,
              `あとで（${time(at(), clock())} に再通知）`,
            )}
          </button>
        )}
      </Show>
      <button
        type="button"
        class="acts"
        onClick={() =>
          void say(
            "can_wait",
            namesOf(props.wait),
            t("You said that it can wait", "急ぎではないとした"),
          )
        }
      >
        <Sign name="flagoff" />
        {t("Not urgent", "急ぎではない")}
      </button>
    </>
  );
};

const [isApart, setApart] = createSignal(false);

export const Urgent = (props: {
  matters: Matter[];
  waits: Wait[];
  of: Briefs["urgent"];
  desk: Desk;
  until: Date;
  records: Records;
}) => {
  let head: HTMLHeadingElement | undefined;
  const live = (ask: string) =>
    props.waits.find((wait) => askKey(wait) === ask);
  const pressing = (wait: Wait) =>
    props.of.waits.filter((one) => isAmong(wait, [one.wait]));
  // Each can be put off by itself, and so has a sheet or a row of its own. One
  // that is settled keeps its place, so that nothing is arranged anew while
  // the others are answered.
  const isBundle = () => props.matters.length > 1 && !isApart();
  const replies = () =>
    props.waits.map(replyOf).filter((one): one is Reply => !!one);
  const rest = () =>
    props.waits.length - replies().filter(({ isWhole }) => isWhole).length;
  const dueOf = ({ asks }: Matter) =>
    asks
      .flatMap((ask) => live(ask) ?? [])
      .flatMap(pressing)
      .flatMap(({ due }) => due ?? [])
      .toSorted((a, b) => Date.parse(a) - Date.parse(b))[0];
  /** What was answered is gone, and the person goes on with what is left. */
  const toHead = () => {
    head?.focus({ preventScroll: true });
    head?.scrollIntoView({ block: "nearest" });
  };
  return (
    <section class="chapter urgent" aria-labelledby="urgent">
      <h2 id="urgent" tabindex="-1" ref={head}>
        <Sign name="flag" />
        {t("Urgent", "急ぎの確認")}
        <Show when={props.waits.length}>
          {(many) => (
            <mark>
              <strong class="many">{many()}</strong>
              {t("", "件")}
            </mark>
          )}
        </Show>
      </h2>
      <div class="chapter-line">
        <Show when={props.matters.length > 1 && props.waits.length}>
          <p class="apart">
            <button
              type="button"
              class="acts"
              onClick={() => setApart(!isApart())}
            >
              {isApart()
                ? t("Back onto one sheet", "1枚にまとめて答える")
                : t("Answer one by one", "1件ずつに分けて答える")}
            </button>
          </p>
        </Show>
      </div>
      <div
        class={isBundle() ? "bundle" : "singles"}
        data-asks={isBundle() ? "" : undefined}
      >
        <For each={props.matters} keyed={(one) => one.key}>
          {(matter) => (
            <AskedMatter
              matter={matter()}
              waits={props.waits}
              desk={props.desk}
              until={props.until}
              records={props.records}
              isAmongMore={isBundle()}
              due={
                <Show when={dueOf(matter())}>{(at) => <Due at={at()} />}</Show>
              }
              because={(wait) => <Because of={pressing(wait)[0]} />}
              after={(wait) => (
                <Defer wait={wait} of={pressing(wait)} after={toHead} />
              )}
            />
          )}
        </For>
        <Show
          when={isBundle() && props.waits.some((wait) => partsOf(wait).length)}
        >
          <div class={["bundle-foot", { held: !!replies().length }]}>
            <button
              type="button"
              class="go"
              disabled={!replies().length}
              onClick={async () => {
                const back = returning("urgent", toHead);
                await reply(...replies());
                back();
              }}
            >
              {replies().length
                ? t(
                    `Send these ${replies().length} answers`,
                    `選んだ${replies().length}件に返事をする`,
                  )
                : t("Nothing is chosen yet", "まだ何も選んでいません")}
            </button>
            <Show when={replies().length && rest()}>
              <p class="hint">
                {replies().every(({ isWhole }) => isWhole)
                  ? t(
                      `The other ${rest()} stay here.`,
                      `残りの${rest()}件は、ここに残ります。`,
                    )
                  : t(
                      `${rest()} stay here, with what you left open in them.`,
                      `まだ決めていないところのある${rest()}件は、ここに残ります。`,
                    )}
              </p>
            </Show>
          </div>
        </Show>
      </div>
    </section>
  );
};
