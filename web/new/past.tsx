import type { JSX } from "@solidjs/web";
import { Show } from "solid-js";
import { t, time } from "../src/language.ts";
import { createReading } from "../src/server.ts";
import { beside, dayName, dayOf, dayWords } from "./days.ts";
import {
  DayHead,
  isOfToday,
  Lead,
  Plan,
  ReadIt,
  Recorded,
  Sheets,
  Turns,
} from "./edition.tsx";
import {
  type Brief,
  type Briefs,
  briefName,
  briefPlace,
  dailyOf,
  isReport,
  neighbours,
  type Stretch,
} from "./reports.ts";
import { one } from "./route.ts";
import { DayOfReport, Opens, Told } from "./ui.tsx";

// What was written, each on a page of its own. Nothing waits for an answer
// here.

const createBriefs = () => createReading<Briefs>({ path: () => "/api/briefs" });
/** What stands beside the reports of a day. */
type Beside = Pick<Briefs, "next" | "diary">;
const besideOf = (told: Briefs | undefined): Beside => ({
  next: told?.next ?? [],
  diary: told?.diary ?? [],
});
const dayOfBrief = ({ planned }: Brief) => new Date(planned);

const Daily = (props: { brief: Brief; all: Brief[]; of: Stretch }) => {
  const day = () => dayOfBrief(props.brief);
  const at = () => time(props.brief.at, day());
  const last = () => {
    const last = dailyOf(props.all, day());
    return last?.id === props.brief.id ? undefined : last;
  };
  return (
    <>
      <Lead brief={props.brief} names={props.of} />
      <Show when={last()}>
        {(last) => (
          <p class="made-of">
            {t(
              `It tells of the day until ${at()}. `,
              `この日の ${at()} までをまとめたものです。`,
            )}
            <a class="goes" href={briefPlace(last())}>
              {t(
                `The day report of ${time(last().at, day())}`,
                `${time(last().at, day())} の日報`,
              )}
            </a>
          </p>
        )}
      </Show>
      <Show when={props.brief.plan}>
        {(plan) => (
          <Plan
            plan={plan()}
            day={day()}
            until={new Date(props.brief.at)}
            records={props.of}
          />
        )}
      </Show>
      <ReadIt brief={props.brief} />
    </>
  );
};

const dayBefore = (day: Date) => {
  const before = beside(day, -1);
  return {
    to: `/day/${dayName(before)}`,
    name: t(`Before: ${dayWords(before)}`, `前の日（${dayWords(before)}）`),
  };
};

const dayAfter = (day: Date) => {
  if (isOfToday(day)) return;
  const after = beside(day, 1);
  return isOfToday(after)
    ? { to: "/", name: t("Today", "今日の報告") }
    : {
        to: `/day/${dayName(after)}`,
        name: t(`After: ${dayWords(after)}`, `次の日（${dayWords(after)}）`),
      };
};

const Page = (props: {
  day: Date;
  all: Brief[];
  beside: Beside;
  brief?: Brief;
  children: JSX.Element;
}) => (
  <article class="report past">
    <DayHead day={props.day} at={props.brief?.planned}>
      <Sheets
        day={props.day}
        of={{ ...props.beside, briefs: props.all }}
        open={props.brief?.id}
      />
    </DayHead>
    {props.children}
  </article>
);

const Day = (props: { day: Date; of: Stretch; beside: Beside }) => {
  const brief = () => dailyOf(props.of.briefs, props.day);
  const Whole = () => <Recorded of={props.of} until={props.day} />;
  return (
    <Page
      day={props.day}
      all={props.of.briefs}
      beside={props.beside}
      brief={brief()}
    >
      <Show
        when={brief()}
        fallback={
          <>
            <p class="made-of">
              {isOfToday(props.day)
                ? t(
                    "No day report is written yet. This page put together what was recorded so far.",
                    "日報はまだ書かれていません。ここまでの記録を、この画面がまとめました。",
                  )
                : t(
                    "No day report was written. This page put the records together.",
                    "この日の日報はありません。記録を、この画面がまとめました。",
                  )}
            </p>
            <Whole />
          </>
        }
      >
        {(brief) => (
          <>
            <Daily brief={brief()} all={props.of.briefs} of={props.of} />
            <div class="chapter all-of-it">
              <Opens
                name={t(
                  "See all that was recorded that day",
                  "この日の記録をすべて見る",
                )}
              >
                {() => <Whole />}
              </Opens>
            </div>
          </>
        )}
      </Show>
      <Turns before={dayBefore(props.day)} after={dayAfter(props.day)} />
    </Page>
  );
};

export const DayPage = () => {
  const day = () => dayOf(one());
  const briefs = createBriefs();
  const reading = createReading<Stretch>({
    path: () => (day() ? `/api/day/${one()}` : undefined),
  });
  return (
    <Show
      when={day()}
      fallback={
        <p class="gist">
          {t("There is no such day.", "そのような日はありません。")}
        </p>
      }
    >
      {(day) => (
        <DayOfReport value={day()}>
          <Told from={reading}>
            {(of) => (
              <Day day={day()} of={of()} beside={besideOf(briefs.told())} />
            )}
          </Told>
        </DayOfReport>
      )}
    </Show>
  );
};

const Report = (props: { brief: Brief; of: Stretch }) => {
  const day = () => dayOfBrief(props.brief);
  const from = () => time(props.brief.since, day());
  const to = () => time(props.brief.at, day());
  return (
    <>
      <Lead brief={props.brief} names={props.of} />
      <p class="made-of">
        {t(
          `Below, this page put together the records from ${from()} to ${to()}.`,
          `ここから下は、${from()} から ${to()} までの記録を、この画面がまとめました。`,
        )}
      </p>
      <Recorded
        of={props.of}
        since={new Date(props.brief.since)}
        until={new Date(props.brief.at)}
      />
      <ReadIt brief={props.brief} />
    </>
  );
};

const Written = (props: { brief: Brief; of: Stretch }) => {
  const day = () => dayOfBrief(props.brief);
  const briefs = createBriefs();
  const isListed = () =>
    briefs.told()?.briefs.some(({ id }) => id === props.brief.id);
  // Only the latest are listed. Of an older one its day tells what is beside it.
  const then = createReading<Stretch>({
    path: () =>
      briefs.told() && !isListed() ? `/api/day/${dayName(day())}` : undefined,
  });
  const all = () =>
    (isListed() ? briefs.told() : then.told())?.briefs ?? [props.brief];
  const turn = (to: Brief | undefined) =>
    to && {
      to: briefPlace(to),
      name: t(
        `${briefName(to)} (${time(to.at, day())})`,
        `${briefName(to)}（${time(to.at, day())}）`,
      ),
    };
  return (
    <Page
      day={day()}
      all={all()}
      beside={besideOf(briefs.told())}
      brief={props.brief}
    >
      <Show
        when={isReport(props.brief)}
        fallback={<Daily brief={props.brief} all={all()} of={props.of} />}
      >
        <Report brief={props.brief} of={props.of} />
      </Show>
      <Turns
        before={turn(neighbours(all(), props.brief).before)}
        after={turn(neighbours(all(), props.brief).after)}
        day={isReport(props.brief) ? dayBefore(day()) : undefined}
      />
    </Page>
  );
};

export const ReportPage = () => {
  const reading = createReading<Stretch>({
    path: () => `/api/briefs/${encodeURIComponent(one() ?? "")}`,
  });
  return (
    <Told from={reading}>
      {(of) => (
        <Show when={of().briefs[0]}>
          {(brief) => (
            <DayOfReport value={dayOfBrief(brief())}>
              <Written brief={brief()} of={of()} />
            </DayOfReport>
          )}
        </Show>
      )}
    </Told>
  );
};
