import { For, Show } from "solid-js";
import type { Passage } from "../src/desk.ts";
import { t } from "../src/language.ts";
import { createReading } from "../src/server.ts";
import { dayOf, dayWords, weekday } from "./days.ts";
import { daysBeside, type Entry } from "./diary.ts";
import { pages, Turns } from "./edition.tsx";
import { Prose } from "./prose.tsx";
import type { Briefs } from "./reports.ts";
import { one } from "./route.ts";
import { Ref, Sign, Told } from "./ui.tsx";

const turnTo = (day: string | undefined) => {
  const date = dayOf(day);
  return date && { to: `/diary/${day}`, name: dayWords(date) };
};

const From = (props: { of: Passage["from"] }) => (
  <Show when={props.of.length}>
    <p class="hint">
      {t("From", "もとの記録")}{" "}
      <For each={props.of} keyed={false}>
        {(one) => (
          <>
            <Ref kind={pages[one().kind] ?? one().kind} of={one().id} />{" "}
          </>
        )}
      </For>
    </p>
  </Show>
);

const Leaf = (props: { day: string; of: Entry }) => (
  <div class="leaf">
    <Show when={dayOf(props.day)}>
      {(date) => (
        <h1>
          <Sign name="diary" />
          {dayWords(date())}
          <small>{weekday(date())}</small>
        </h1>
      )}
    </Show>
    <Show when={props.of.mood}>
      {(mood) => (
        <p class="mood">
          {t("Mood: ", "きもち：")}
          {mood()}
        </p>
      )}
    </Show>
    <For
      each={props.of.passages}
      keyed={false}
      fallback={
        <p class="quiet">
          {t(
            "It wrote nothing that day.",
            "この日は、日記を書きませんでした。",
          )}
        </p>
      }
    >
      {(passage) => (
        <section>
          <Prose lead isOurs text={passage().text} html={passage().html} />
          <From of={passage().from} />
        </section>
      )}
    </For>
  </div>
);

/** What the secretary writes for itself. It asks for nothing, nothing counts
 * it, and no notice leads to it. */
export const DiaryPage = () => {
  const briefs = createReading<Briefs>({ path: () => "/api/briefs" });
  const days = () => briefs.told()?.diary ?? [];
  const day = () => one() ?? days().toSorted().at(-1);
  const entry = createReading<Entry>({
    path: () => {
      const named = day();
      return named && `/api/diary/${encodeURIComponent(named)}`;
    },
  });
  const beside = () => daysBeside(days(), day() ?? "");
  return (
    <article class="report diary">
      <Show
        when={day()}
        fallback={
          <Told from={briefs}>
            {() => (
              <p class="quiet">
                {t("Nothing is written yet.", "まだ何も書かれていません。")}
              </p>
            )}
          </Told>
        }
      >
        {(day) => (
          <Told from={entry}>{(of) => <Leaf day={day()} of={of()} />}</Told>
        )}
      </Show>
      <Turns before={turnTo(beside().before)} after={turnTo(beside().after)} />
      <p class="made-of">
        {t(
          "The secretary writes this for itself, from what was recorded that day, and only when there is something to write. It is no report: nothing here needs an answer.",
          "秘書が自分のために、その日の記録から書いている日記です。書くことがあった日だけ書きます。報告ではないので、返事も確認もいりません。",
        )}
      </p>
    </article>
  );
};
