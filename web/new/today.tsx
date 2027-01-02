import { createEffect, createMemo, createSignal, For, Show } from "solid-js";
import { type Desk, heldWords } from "../src/desk.ts";
import { t, time } from "../src/language.ts";
import {
  type Now,
  runTitle,
  today,
  waitPlace,
  waitTitle,
  who,
  whyWords,
} from "../src/now.ts";
import { type Task, taskLine } from "../src/records.ts";
import { clock, createReading } from "../src/server.ts";
import { beside, dayName, dayOf } from "./days.ts";
import {
  DayHead,
  Lead,
  ReadIt,
  Recorded,
  Sheets,
  type Turn,
  Turns,
} from "./edition.tsx";
import {
  type Brief,
  type Briefs,
  briefName,
  briefPlace,
  dailyOf,
  inOrder,
  isReport,
  latestOf,
  neighbours,
  type Stretch,
} from "./reports.ts";
import { go, one, page } from "./route.ts";
import { onDay } from "./story.ts";
import { Chapter, Matter, Story } from "./telling.tsx";
import { Line, Opens, Sign, Told } from "./ui.tsx";

// The sheet that lies open: the latest report. It stays as it is while it is
// read, and what came meanwhile is told of at the foot of the window.

/** What was written while the page was read. */
const [news, setNews] = createSignal<{ report?: Brief; daily?: Brief }>({});
/** Counts how often the person let a new report in. */
const [turn, setTurn] = createSignal(0);
/** The latest day report the person knows of. */
const [met, setMet] = createSignal<number | null>();

/** What came takes the place of what was read, once the person wants it to. */
export const Slips = () => (
  <div class="slips" role="status">
    <Show when={news().daily}>
      {(one) => (
        <button
          type="button"
          class="slip calm"
          onClick={() => go(briefPlace(one()))}
        >
          {t("The day report is written", "日報が書けました")}
        </button>
      )}
    </Show>
    <Show when={news().report}>
      {(one) => (
        <button
          type="button"
          class="slip calm"
          onClick={() => {
            setTurn(turn() + 1);
            go("/");
          }}
        >
          {t(
            `The ${briefName(one()).toLowerCase()} is written`,
            `${briefName(one())}が書けました`,
          )}
        </button>
      )}
    </Show>
  </div>
);

/** So long, what stands above a place may still be read and push it down. */
const SETTLES = 2000;
const ACTS = ["wheel", "touchstart", "pointerdown", "keydown"] as const;

/** Goes to a place, and stays there until the person does something. */
function keepAt(id: string) {
  const reach = () => {
    // It is drawn anew once what it tells of was read.
    const place = document.getElementById(id);
    if (place !== document.activeElement) place?.focus({ preventScroll: true });
    place?.scrollIntoView({ block: "start", behavior: "instant" });
  };
  const sizes = new ResizeObserver(reach);
  sizes.observe(document.body);
  const end = () => {
    clearTimeout(late);
    sizes.disconnect();
    for (const act of ACTS) removeEventListener(act, end);
  };
  const late = setTimeout(end, SETTLES);
  for (const act of ACTS) addEventListener(act, end, { passive: true });
  return end;
}

/** What a task that goes on is at. */
const signs: Record<Task["state"], string> = {
  held: "going",
  due: "going",
  asking: "ask",
  later: "calendar",
  parked: "clock",
  done: "done",
  dropped: "no",
};

const list = t(", ", "、");
const quoted = (words: string) => t(`“${words}”`, `「${words}」`);

const Gist = (props: { of: Briefs; now?: Now }) => (
  <div class="gist">
    <p class="none">
      {props.of.urgent.waits.length
        ? t(
            `${props.of.urgent.waits.length} urgent`,
            `急ぎの確認が${props.of.urgent.waits.length}件あります。`,
          )
        : t("Nothing is urgent.", "急ぎの用はありません。")}
    </p>
    <Show when={props.now?.running.length ? props.now : undefined}>
      {(now) => (
        <p class="working">
          <For each={now().running} keyed={(run) => run.run}>
            {(run) => (
              <a class="goes" href={`/journal/${run().run}`}>
                <Sign name="now" />
                {t("At work", "動作中")} {who(run())}
                {t(": ", "：")}
                {runTitle(now(), run())}
              </a>
            )}
          </For>
        </p>
      )}
    </Show>
  </div>
);

/** All that is open, and the work that Akasha holds back. */
const GoesOn = (props: {
  tasks: Task[];
  desk: Desk;
  until: Date;
  since?: Date;
  records: Stretch;
}) => (
  <Show when={props.tasks.length || props.desk.held.length}>
    <Chapter kind="going" name={t("Goes on", "続けていること")}>
      <For each={props.tasks} keyed={(one) => one.id}>
        {(task) => (
          <Matter
            sign={signs[task().state]}
            task={task().id}
            title={task().title}
          >
            <p class="quiet">{taskLine(task())}</p>
            {/* There can be many, so each is read only once it is opened. */}
            {/* One that was begun anew has it above, where it was finished. */}
            <Show
              when={!props.records.done.some((one) => one.task === task().id)}
            >
              {" "}
              <Opens sign="history" name={t("What happened", "経緯")}>
                {() => (
                  <Story
                    open
                    task={task().id}
                    until={props.until}
                    since={props.since}
                    records={props.records}
                  />
                )}
              </Opens>
            </Show>
          </Matter>
        )}
      </For>
      <For each={props.desk.held} keyed={false}>
        {(held) => (
          <Line who={t("Held back", "止めてある")}>
            <p>
              {held()
                .errands.map((errand) =>
                  quoted(props.desk.errands[errand]?.about ?? String(errand)),
                )
                .join(list)}
              {t(": ", "：")}
              {heldWords(held())}
              {t(".", "。")}
            </p>
          </Line>
        )}
      </For>
    </Chapter>
  </Show>
);

/** What the signs beside the words mean, and what the rest is made from. */
const MadeOf = (props: { brief: Brief }) => (
  <p class="made-of">
    <Sign name="message" />
    <Sign name="crew" />
    {t(
      `mark words of the secretary and its crew. The rest was put together by this page from the records since ${time(props.brief.since)}.`,
      `の付いた文は、秘書や作業係が書いたものです。ほかは、${time(props.brief.since)} からの記録を、この画面がまとめました。`,
    )}
  </p>
);

/** What came after the report. It is told of in the next. */
const NextTime = (props: {
  of: Briefs;
  after: NonNullable<Stretch["after"]>;
}) => {
  const next = () => props.of.next.find(isReport);
  const parts = () => {
    const { done, arrived } = props.after;
    return [
      done && t(`${done} finished`, `終えたこと ${done}件`),
      arrived && t(`${arrived} arrived`, `届いたもの ${arrived}件`),
    ].filter(Boolean);
  };
  return (
    <Show when={next()}>
      {(next) => (
        <section class="next-time">
          <p>
            {t(
              `For the ${briefName(next()).toLowerCase()}, about ${time(next().planned, clock())}: `,
              `${briefName(next())}（${time(next().planned, clock())} ごろ）に載せるもの：`,
            )}
            {parts().length
              ? parts().join(list)
              : t("nothing so far", "まだありません")}
            {t(".", "。")}
          </p>
        </section>
      )}
    </Show>
  );
};

const Close = (props: { now?: Now }) => (
  <footer class="close">
    <p class="over">{t("That is all.", "以上です。")}</p>
    <Show when={props.now}>
      {(now) => (
        <>
          <For each={now().waiting} keyed={false}>
            {(one) => (
              <p>
                {t("Comes next: ", "このあと：")}
                <a class="goes" href={waitPlace(now(), one())}>
                  {waitTitle(now(), one())}
                </a>
                {t(`, ${whyWords(one().why)}`, `。${whyWords(one().why)}`)}
                <Show when={one().until}>
                  {(until) =>
                    t(` from ${time(until())}`, `（${time(until())} から）`)
                  }
                </Show>
                {t(".", "。")}
              </p>
            )}
          </For>
          <Show when={today(now()).length}>
            <p>
              {t("Today so far: ", "今日ここまで：")}
              {today(now()).join(list)}
              {t(".", "。")}
            </p>
          </Show>
        </>
      )}
    </Show>
  </footer>
);

const Report = (props: {
  brief: Brief;
  of: Stretch;
  tasks: Task[];
  desk: Desk;
}) => {
  const from = () => new Date(props.brief.since);
  const until = () => new Date(props.brief.at);
  return (
    <>
      <Lead id="edition" brief={props.brief} names={props.of} />
      <MadeOf brief={props.brief} />
      <Recorded
        of={props.of}
        since={from()}
        until={until()}
        open={{
          tasks: props.tasks.map(({ id }) => id),
          Shown: () => (
            <GoesOn
              tasks={props.tasks}
              desk={props.desk}
              since={from()}
              until={until()}
              records={props.of}
            />
          ),
        }}
      />
      <ReadIt brief={props.brief} />
    </>
  );
};

/** Before there is any report, the records of the day so far. */
const NoReport = (props: { day: Stretch; tasks: Task[]; desk: Desk }) => {
  const until = () => dayOf(props.day.date) ?? clock();
  return (
    <>
      <p class="made-of">
        {t(
          "No report is written yet. This page put together what was recorded today.",
          "報告はまだ書かれていません。今日の記録を、この画面がまとめました。",
        )}
      </p>
      <Recorded
        of={props.day}
        until={until()}
        open={{
          tasks: props.tasks.map(({ id }) => id),
          Shown: () => (
            <GoesOn
              tasks={props.tasks}
              desk={props.desk}
              until={until()}
              records={props.day}
            />
          ),
        }}
      />
    </>
  );
};

const turnsOf = (briefs: Brief[], brief?: Brief): { to: Turn; day?: Turn } => {
  const yesterday = beside(clock(), -1);
  const day = {
    to: `/day/${dayName(yesterday)}`,
    name: dailyOf(briefs, yesterday)
      ? t("The day report of yesterday", "昨日の日報")
      : t("What was recorded yesterday", "昨日の記録"),
  };
  const { before } = brief ? neighbours(briefs, brief) : {};
  return before && onDay(before.planned, clock())
    ? {
        to: {
          to: briefPlace(before),
          name: t(
            `${briefName(before)} (${time(before.at)})`,
            `${briefName(before)}（${time(before.at)}）`,
          ),
        },
        day,
      }
    : { to: day };
};

export const TodayPage = (props: { now?: Now }) => {
  const briefs = createReading<Briefs>({ path: () => "/api/briefs" });
  const desk = createReading<Desk>({ path: () => "/api/desk" });
  const open = createReading<{ tasks: Task[] }>({
    path: () => "/api/tasks?limit=1000",
  });
  const latest = () => latestOf(briefs.told()?.briefs ?? [], "report");
  /** The one that is read on a page of its own. */
  const shown = () => (page() === "report" ? Number(one()) : undefined);
  /** The report that lies open, by its number. */
  const held = createMemo((had?: { turn: number; id: number }) => {
    const id = latest()?.id;
    if (id === undefined || had?.id === id) return had;
    // Whoever read the new one on a page of its own finds it here as well.
    return had && had.turn === turn() && shown() !== id
      ? had
      : { turn: turn(), id };
  });
  const reading = createReading<Stretch>({
    path: () => {
      const id = held()?.id;
      return id === undefined ? undefined : `/api/briefs/${id}`;
    },
  });
  const brief = () => reading.told()?.briefs[0];
  // The clock goes on with each answer, and the day it tells only at midnight.
  const now = createMemo(() => dayName(clock()));
  const day = createReading<Stretch>({
    path: () => (briefs.told() && !held() ? `/api/day/${now()}` : undefined),
  });

  createEffect(
    () => ({
      isRead: !!briefs.told(),
      report: latest(),
      held: held()?.id,
      daily: latestOf(briefs.told()?.briefs ?? [], "daily"),
      met: met(),
      shown: shown(),
    }),
    ({ isRead, report, held, daily, met, shown }) => {
      if (!isRead) return;
      // What was there when the page was opened is no news.
      if (met === undefined || shown === daily?.id) setMet(daily?.id ?? null);
      setNews({
        report: report && report.id !== held ? { ...report } : undefined,
        daily:
          daily && met !== undefined && daily.id !== met && shown !== daily.id
            ? { ...daily }
            : undefined,
      });
    },
  );
  createEffect(turn, (turn) => (turn ? keepAt("edition") : undefined));

  return (
    <Told from={briefs}>
      {(of) => (
        <Told from={desk}>
          {(desk) => (
            <article class="report">
              <div class="above">
                <DayHead day={clock()} at={brief()?.planned}>
                  <Sheets day={clock()} of={of()} open={brief()?.id} />
                </DayHead>
                <Gist of={of()} now={props.now} />
              </div>
              <Show
                when={held()}
                fallback={
                  <Told from={day}>
                    {(day) => (
                      <NoReport
                        day={day()}
                        tasks={open.told()?.tasks ?? []}
                        desk={desk()}
                      />
                    )}
                  </Told>
                }
              >
                <Told from={reading}>
                  {(stretch) => (
                    <Show when={stretch().briefs[0]}>
                      {(brief) => (
                        <>
                          <Report
                            brief={brief()}
                            of={stretch()}
                            tasks={open.told()?.tasks ?? []}
                            desk={desk()}
                          />
                          <Close now={props.now} />
                          <Show when={stretch().after}>
                            {(after) => <NextTime of={of()} after={after()} />}
                          </Show>
                        </>
                      )}
                    </Show>
                  )}
                </Told>
              </Show>
              <Turns
                before={turnsOf(inOrder(of().briefs), brief()).to}
                day={turnsOf(inOrder(of().briefs), brief()).day}
              />
            </article>
          )}
        </Told>
      )}
    </Told>
  );
};
