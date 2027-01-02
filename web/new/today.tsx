import type { JSX } from "@solidjs/web";
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  Show,
  untrack,
} from "solid-js";
import { type Desk, heldWords, isNamed, type Wait } from "../src/desk.ts";
import { t, time } from "../src/language.ts";
import {
  type Now,
  runTitle,
  today,
  type Waiting,
  waitPlace,
  waitTitle,
  who,
  whyWords,
} from "../src/now.ts";
import { type Task, taskLine } from "../src/records.ts";
import { clock, createReading } from "../src/server.ts";
import { Ask, AskedMatter, answerByKeys } from "./asked.tsx";
import { reply } from "./choices.tsx";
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
  type Matter as AskedOf,
  apart,
  askKey,
  asksOf,
  byUrgency,
  carries,
  gather,
  hold,
  nameIn,
  newsOf,
  type Place,
  placeOf,
} from "./matters.ts";
import type { Step } from "./picks.ts";
import {
  type Brief,
  type Briefs,
  briefName,
  briefPlace,
  byReason,
  dailyOf,
  inOrder,
  isReport,
  latestOf,
  neighbours,
  type Stretch,
} from "./reports.ts";
import { go, goInstead, one, page } from "./route.ts";
import { askPlace, returning, tracesOf } from "./settled.ts";
import { onDay } from "./story.ts";
import { Chapter, Matter, type Records, Story } from "./telling.tsx";
import { troubles } from "./troubles.ts";
import { Line, Opens, Sign, Told } from "./ui.tsx";
import { Problems } from "./unable.tsx";
import { Urgent } from "./urgent.tsx";

// The sheet that lies open: the latest report. It stays as it is while it is
// read, and what came meanwhile is told of at the foot of the window.

/** What was written while the page was read. */
const [news, setNews] = createSignal<{ report?: Brief; daily?: Brief }>({});
/** What waits for an answer on the sheet, what stands still until then, and the
 * accounts whose sign-in ended. */
const [left, setLeft] = createSignal({
  urgent: 0,
  rest: 0,
  held: 0,
  signedOut: 0,
});

export { left };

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

interface Asked {
  waits: Wait[];
  matters: AskedOf[];
}
interface Asks extends Record<Place, Asked> {
  /** The report they belong to. */
  id?: number;
  /** What was asked in a report before. */
  carried: string[];
}

const OneAsked = (props: {
  matter: AskedOf;
  of: Asked;
  desk: Desk;
  until: Date;
  since?: Date;
  records: Records;
  after?: (wait: Wait) => JSX.Element;
}) => (
  <AskedMatter
    matter={props.matter}
    waits={props.of.waits}
    desk={props.desk}
    until={props.until}
    since={props.since}
    records={props.records}
    after={props.after}
  />
);

/** That somebody may have changed what the secretary may do. */
const ToKnow = (props: { wait?: Wait; desk: Desk }) => (
  <Show when={props.wait || tracesOf("news").length}>
    <section class="to-know form">
      <Ask ask="news" desk={props.desk} wait={props.wait} />
    </section>
  </Show>
);

const [tooLate, setTooLate] = createSignal<string[]>([]);

/** That a report came too late to ask about it, from which the secretary
 * learns. */
const TooLate = (props: { brief: Brief; wait: Wait }) => {
  const name = () =>
    nameIn(props.wait, [...props.brief.waits, ...props.brief.carried]) ?? "";
  return (
    <Show when={name() && !tooLate().includes(name())}>
      <button
        type="button"
        class="acts"
        onClick={async () => {
          const wait = name();
          const step: Step = {
            path: "/reports",
            fields: [
              ["do", "sooner"],
              ["report", String(props.brief.id)],
              ["wait", wait],
            ],
            words: t(
              "You would have been asked sooner",
              "もっと早く聞いてほしかったと伝えた",
            ),
            keys: [],
          };
          const ask = askKey(props.wait);
          const back = returning(ask);
          if (await reply({ ask, steps: [step] }))
            setTooLate((all) => [...all, wait]);
          back();
        }}
      >
        <Sign name="clock" />
        {t("This came too late", "もっと早く聞いてほしかった")}
      </button>
    </Show>
  );
};

/** What the report asks, and what it asks again. */
const Calm = (props: {
  brief: Brief;
  of: Asked;
  carried: string[];
  desk: Desk;
  until: Date;
  since: Date;
  records: Records;
}) => {
  const isCarried = ({ asks }: AskedOf) =>
    asks.every((ask) => props.carried.includes(ask));
  const fresh = () => props.of.matters.filter((one) => !isCarried(one));
  const carried = () => props.of.matters.filter(isCarried);
  const after = (wait: Wait) => <TooLate brief={props.brief} wait={wait} />;
  return (
    <Show when={props.of.matters.length}>
      <section class="chapter calm" aria-labelledby="calm">
        <h2 id="calm">
          <Sign name="ask" />
          {t("Not urgent, but there is this too", "急ぎではない確認")}
        </h2>
        <p class="quiet">
          {t(
            "What you leave open is asked again in the next report.",
            "答えなければ、次の報告でもう一度聞きます。",
          )}
        </p>
        <For each={fresh()} keyed={(one) => one.key}>
          {(matter) => <OneAsked {...props} after={after} matter={matter()} />}
        </For>
        <Show when={carried().length}>
          <div class="carried">
            <h3>{t("Still waiting from before", "前から待っているもの")}</h3>
            <For each={carried()} keyed={(one) => one.key}>
              {(matter) => (
                <OneAsked {...props} after={after} matter={matter()} />
              )}
            </For>
          </div>
        </Show>
      </section>
    </Show>
  );
};

const Gist = (props: {
  /** Its own chapter tells of what is urgent. */
  isCalm: boolean;
  /** The address led to something that does not wait any more. */
  isGone: boolean;
  now?: Now;
}) => (
  <div class={["gist", { beside: !props.isCalm }]}>
    <p class="none" role="status">
      {props.isGone
        ? t(
            "What you came for does not wait for you any more.",
            "お探しの確認は、もうあなたを待っていません。",
          )
        : ""}
    </p>
    <Show when={props.isCalm}>
      <p class="none">{t("Nothing is urgent.", "急ぎの用はありません。")}</p>
    </Show>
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

/** What came after the report. It can wait for the next, and need not. */
const NextTime = (props: {
  of: Briefs;
  after: Stretch["after"];
  asked: Asked;
  desk: Desk;
  until: Date;
  records: Records;
}) => {
  const next = () => props.of.next.find(isReport);
  const parts = () => {
    const { done, arrived } = props.after ?? { done: 0, arrived: 0 };
    const asks = props.asked.waits.length;
    return [
      asks && t(`${asks} to answer`, `確認 ${asks}件`),
      done && t(`${done} finished`, `終えたこと ${done}件`),
      arrived && t(`${arrived} arrived`, `届いたもの ${arrived}件`),
    ].filter(Boolean);
  };
  return (
    <Show when={next() || props.asked.matters.length}>
      <section class={["next-time", { open: !!props.asked.matters.length }]}>
        <p>
          <Show
            when={next()}
            fallback={t("For the next report: ", "次の報告に載せるもの：")}
          >
            {(next) =>
              t(
                `For the ${briefName(next()).toLowerCase()}, about ${time(next().planned, clock())}: `,
                `${briefName(next())}（${time(next().planned, clock())} ごろ）に載せるもの：`,
              )
            }
          </Show>
          {parts().length
            ? parts().join(list)
            : t("nothing so far", "まだありません")}
          {t(".", "。")}
        </p>
        <For each={props.asked.matters} keyed={(one) => one.key}>
          {(matter) => (
            <OneAsked
              matter={matter()}
              of={props.asked}
              desk={props.desk}
              until={props.until}
              records={props.records}
            />
          )}
        </For>
      </section>
    </Show>
  );
};

/** Whether the person can close the page is theirs to know at its end. */
/** How many of a line are named. The tasks among them all
 * stand with what goes on. */
const NAMED = 3;

const Why = (props: { of?: Waiting }) => (
  <Show when={props.of}>
    {(one) => (
      <>
        {t(`, ${whyWords(one().why)}`, `。${whyWords(one().why)}`)}
        <Show when={one().until}>
          {(until) => t(` from ${time(until())}`, `（${time(until())} から）`)}
        </Show>
        {t(".", "。")}
      </>
    )}
  </Show>
);

const Close = (props: {
  urgent: number;
  rest: number;
  isNews: boolean;
  now?: Now;
}) => (
  <footer class="close">
    <p class="over">
      {props.urgent
        ? t(
            `That is all. ${props.urgent} urgent still wait for your answer.`,
            `以上です。急ぎの確認が、あと${props.urgent}件あります。`,
          )
        : props.isNews
          ? t(
              "That is all. Look at the first lines of this page before you close it.",
              "以上です。閉じる前に、いちばん上の知らせを確かめてください。",
            )
          : props.rest
            ? t(
                "That is all. What is open can wait, so you can close this.",
                "以上です。残りは急ぎではないので、閉じて大丈夫です。",
              )
            : t(
                "That is all. Nothing here needs you, so you can close this.",
                "以上です。あなたがすることはないので、閉じて大丈夫です。",
              )}
    </p>
    <Show when={props.now}>
      {(now) => (
        <>
          <For each={byReason(now().waiting)} keyed={false}>
            {(line) => (
              <p>
                {t("Comes next: ", "このあと：")}
                <For each={line().slice(0, NAMED)} keyed={false}>
                  {(one, n) => (
                    <>
                      {n ? list : ""}
                      <a class="goes" href={waitPlace(now(), one())}>
                        {waitTitle(now(), one())}
                      </a>
                    </>
                  )}
                </For>
                <Show when={line().length > NAMED}>
                  {t(
                    ` and ${line().length - NAMED} more`,
                    ` ほか${line().length - NAMED}件`,
                  )}
                </Show>
                <Why of={line()[0]} />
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
  asks: Asks;
}) => {
  const from = () => new Date(props.brief.since);
  const until = () => new Date(props.brief.at);
  return (
    <>
      <Lead id="edition" brief={props.brief} names={props.of} />
      <MadeOf brief={props.brief} />
      <Calm
        brief={props.brief}
        of={props.asks.brief}
        carried={props.asks.carried}
        desk={props.desk}
        since={from()}
        until={until()}
        records={props.of}
      />
      <Recorded
        of={props.of}
        since={from()}
        until={until()}
        open={{
          tasks: props.tasks.map(({ id }) => id),
          Shown: () => (
            <GoesOn
              tasks={props.tasks.filter(({ id }) => !isAsked(props.asks, id))}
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

/** What is asked above is told of there. */
const isAsked = ({ urgent, brief }: Asks, id: number) =>
  [...urgent.matters, ...brief.matters].some(({ task }) => task === id);

/** Before there is any report, the records of the day so far. */
const NoReport = (props: {
  day: Stretch;
  tasks: Task[];
  desk: Desk;
  asks: Asks;
}) => {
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
              tasks={props.tasks.filter(({ id }) => !isAsked(props.asks, id))}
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

/** What is asked, by where it is asked. It stays there until another report
 * lies open. */
function askedNow(
  had: Asks | undefined,
  desk: Desk,
  of: Briefs,
  id: number | undefined,
): Asks {
  const brief = of.briefs.find((one) => one.id === id);
  const before = had?.id === id ? had : undefined;
  const { waits: pressing } = of.urgent;
  const waiting = byUrgency(asksOf(desk, pressing), pressing);
  const placed = waiting.map((wait) => ({
    wait,
    place: placeOf(wait, of, brief),
  }));
  const at = (place: Place): Asked => {
    const here = placed.filter((one) => one.place === place);
    const elsewhere = placed.filter((one) => one.place !== place);
    const waits = here.map(({ wait }) => wait);
    return {
      waits,
      matters: hold(
        before?.[place].matters ?? [],
        place === "urgent" ? apart(desk, waits) : gather(desk, waits),
        elsewhere.map(({ wait }) => askKey(wait)),
      ),
    };
  };
  const asked = at("brief");
  // What was answered is not among what waits any more.
  const live = asked.waits.map(askKey);
  const carried = [
    ...(before?.carried.filter((ask) => !live.includes(ask)) ?? []),
    ...asked.waits.filter((wait) => brief && carries(brief, wait)).map(askKey),
  ];
  return { id, urgent: at("urgent"), brief: asked, next: at("next"), carried };
}

const NO_RECORDS: Records = { arrived: [], sent: [], runs: [] };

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
  const asks = createMemo((had?: Asks) => {
    const [of, waiting] = [briefs.told(), desk.told()];
    return of && waiting ? askedNow(had, waiting, of, held()?.id) : had;
  });
  const isLate = () =>
    !!asks() &&
    !!(asks()?.urgent.matters.length || asks()?.next.matters.length);
  const day = createReading<Stretch>({
    path: () =>
      briefs.told() && (!held() || isLate()) ? `/api/day/${now()}` : undefined,
  });
  const dayEnd = createMemo(() => dayOf(now()) ?? new Date());
  answerByKeys();

  /** The chat leads to what waits by an address of its own. */
  const target = createMemo(() => {
    if (page() !== "wait" || (held() && !reading.told())) return undefined;
    const waiting = desk.told();
    const wait =
      asks() &&
      waiting &&
      [
        ...newsOf(waiting),
        ...asksOf(waiting, briefs.told()?.urgent.waits),
      ].find((wait) => isNamed(wait, one()));
    return wait && askPlace(askKey(wait));
  });
  /** What the address led to, once that is known. What is answered here was
   * there when the person came. */
  const come = createMemo((had?: { to?: string; isFound: boolean }) => {
    const to = page() === "wait" ? one() : undefined;
    return had && had.to === to && had.isFound
      ? had
      : { to, isFound: !!target() };
  });
  const isGone = () =>
    !!come().to && !come().isFound && !!asks() && (!held() || !!reading.told());
  // How a task ended is told of with the task.
  const ended = createMemo(() =>
    isGone()
      ? desk.told()?.reports.find(({ id }) => `report-${id}` === one())?.task
      : undefined,
  );
  createEffect(ended, (task) => {
    if (task !== undefined) goInstead(`/tasks/${task}`);
  });
  const arrival = createMemo(() => target() && one());
  createEffect(arrival, (arrival) => {
    const to = untrack(target);
    return arrival && to ? keepAt(to) : undefined;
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
  createEffect(
    () => {
      const waiting = desk.told();
      const held = (props.now?.running ?? []).filter(({ run }) =>
        waiting?.crew.some((question) => question.run === run),
      );
      return {
        urgent: asks()?.urgent.waits.length ?? 0,
        rest:
          (waiting ? Math.min(1, newsOf(waiting).length) : 0) +
          (asks()?.brief.waits.length ?? 0) +
          (asks()?.next.waits.length ?? 0),
        held: held.length,
        signedOut: waiting?.signed_out.length ?? 0,
      };
    },
    (left) => void setLeft(left),
  );
  createEffect(turn, (turn) => (turn ? keepAt("edition") : undefined));

  return (
    <Told from={briefs}>
      {(of) => (
        <Told from={desk}>
          {(desk) => (
            <Show when={asks()}>
              {(asks) => (
                <article class="report">
                  <div class="above">
                    <DayHead day={clock()} at={brief()?.planned}>
                      <Sheets day={clock()} of={of()} open={brief()?.id} />
                    </DayHead>
                    <Problems of={troubles(props.now, desk())} />
                    <Gist
                      isCalm={!asks().urgent.waits.length}
                      isGone={isGone()}
                      now={props.now}
                    />
                    <ToKnow wait={newsOf(desk())[0]} desk={desk()} />
                    <Show when={asks().urgent.matters.length}>
                      <Urgent
                        matters={asks().urgent.matters}
                        waits={asks().urgent.waits}
                        of={of().urgent}
                        desk={desk()}
                        until={dayEnd()}
                        records={day.told() ?? NO_RECORDS}
                      />
                    </Show>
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
                            asks={asks()}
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
                                asks={asks()}
                              />
                              <Close
                                urgent={asks().urgent.waits.length}
                                rest={asks().brief.waits.length}
                                isNews={!!newsOf(desk())[0]}
                                now={props.now}
                              />
                            </>
                          )}
                        </Show>
                      )}
                    </Told>
                  </Show>
                  <NextTime
                    of={of()}
                    after={reading.told()?.after}
                    asked={asks().next}
                    desk={desk()}
                    until={dayEnd()}
                    records={day.told() ?? NO_RECORDS}
                  />
                  <Turns
                    before={turnsOf(inOrder(of().briefs), brief()).to}
                    day={turnsOf(inOrder(of().briefs), brief()).day}
                  />
                </article>
              )}
            </Show>
          )}
        </Told>
      )}
    </Told>
  );
};
