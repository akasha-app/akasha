import { t, time } from "./language.ts";
import { type Names, type Problem, whyWords } from "./now.ts";
import { callTitle, type Prose, type Task } from "./records.ts";

// ---- What waits for the person

export interface Target {
  id: string;
  name: string;
}

export interface Reach {
  kind: string;
  public: boolean;
  people: number;
  outside: number;
  apps: number;
}

export interface Action {
  id: string;
  /** Names the action as the person saw it. */
  ref: string;
  /** Names it among all that waits, as a report does. */
  wait: string;
  caller: { is: "secretary" | "akasha" | "ai"; id?: string; name?: string };
  /** The piece of work it is for. */
  subject: string;
  service: string;
  account: string;
  action: string;
  summary: string | null;
  as: "person" | "app" | null;
  target: Target | Target[] | null;
  reach: Reach | null;
  notifies: string[] | null;
  class: "read" | "private" | "final" | "reaching";
  /** Null where nobody could find out, which `unknown` then names. */
  can_be_undone: boolean | null;
  /** It could be undone, or nobody knew that it cannot, when it was agreed to. */
  undo_lost: boolean;
  unknown: string[];
  claims_to_read: boolean;
  shows: string;
  /** The part of it the person can write anew. */
  text: string | null;
  /** `text` is the person's own by now, and `shows` is what was asked for. */
  changed: boolean;
  handed: string | null;
  unseen: string[];
  reason: string | null;
  words: { at: string; text: string }[];
  why: string | null;
  doubt: string | null;
  created: string;
  task: number | null;
  /** The task until whose end the like of it can be let pass. */
  until_done: number | null;
}

export interface CrewQuestion {
  id: number;
  wait: string;
  errand: number;
  run: number | null;
  task: number;
  folder: string;
  what: string;
  detail: string;
  unseen: string[];
  options: { id: string; name: string; allows: boolean }[];
  at: string;
}

export interface Report extends Prose {
  id: string;
  task: number;
  title: string;
  at: string;
  /** Until when reading it is of use, and why. */
  until: string | null;
  because: string | null;
}

export interface SignedOut {
  id: string;
  wait: string;
  name: string;
  service: string;
  /** Whether anything ever arrives from there. */
  tells_news: boolean;
}

/** Something that was or will be done. */
export interface Step {
  words: string;
  task: number;
  at: string;
  /** Whether the one before told of it already. */
  seen: boolean;
}

export interface Passage {
  text: string;
  html: string | null;
  /** The records it rests on. */
  from: { kind: string; id: number }[];
}

/** What is written at the times the person set. A daily report asks nothing. */
export interface Brief {
  id: number;
  kind: "report" | "daily";
  planned: string;
  at: string;
  /** What the secretary says to it, which can be nothing. */
  passages: Passage[];
  plan: { done: Step[]; tomorrow: Step[]; ahead: Step[] } | null;
  /** The tasks that were done. */
  ended: number[];
  /** What it asks about for the first time, and what one before did. */
  waits: string[];
  carried: string[];
  read: boolean;
}

export interface Briefs extends Names {
  briefs: Brief[];
}

export interface News {
  rules: { mark: string; rules: string[] } | null;
  policy: { mark: string } | null;
  forgotten: { mark: string; at: string[] } | null;
}

export interface Lost {
  rule: string;
  decision: "allow" | "ask" | "never";
  everywhere: boolean;
}

export interface Held {
  why: string;
  until: string | null;
  errands: number[];
}

export interface Desk extends Names {
  passkey: boolean;
  holds: boolean;
  per_day: number;
  gate: Problem | null;
  stops: string | null;
  lost: Lost[];
  news: News;
  signed_out: SignedOut[];
  actions: Action[];
  asking: (Task & { wait: string })[];
  crew: CrewQuestion[];
  reports: Report[];
  held: Held[];
}

/** One thing that waits. What is asked for in one piece of work is one. */
export type Wait = { id: string; at: string } & (
  | { kind: "act"; actions: Action[] }
  | { kind: "question"; task: Task & { wait: string } }
  | { kind: "crew"; question: CrewQuestion }
  | { kind: "signin"; account: SignedOut }
  | { kind: "report"; report: Report }
  | { kind: "brief"; brief: Brief }
  | { kind: "news"; news: News }
);

/** One that hides something stands alone, so that it never goes along with
 * others. */
const togetherWith = ({ caller, subject, unseen, id }: Action) =>
  JSON.stringify([caller.is, caller.id, subject, unseen.length ? id : ""]);

function groupActions(actions: Action[]): Wait[] {
  const groups = new Map<string, Action[]>();
  for (const action of actions) {
    const key = togetherWith(action);
    groups.set(key, [...(groups.get(key) ?? []), action]);
  }
  return [...groups.values()].flatMap((of) => {
    const [first] = of;
    if (!first) return [];
    const at = first.created;
    return [{ kind: "act", id: `act-${first.id}`, at, actions: of }];
  });
}

/** Everything that waits, what stops the work first. */
export function waiting(
  desk: Desk,
  briefs: Brief[] = [],
): { asks: Wait[]; reads: Wait[] } {
  const { news } = desk;
  const isNews = !!(news.rules || news.policy || news.forgotten);
  return {
    asks: [
      ...desk.signed_out.map(
        (account): Wait => ({
          kind: "signin",
          id: `signin-${account.id}`,
          at: "",
          account,
        }),
      ),
      ...groupActions(desk.actions),
      ...desk.crew.map(
        (question): Wait => ({
          kind: "crew",
          id: `crew-${question.id}`,
          at: question.at,
          question,
        }),
      ),
      ...desk.asking.map(
        (task): Wait => ({
          kind: "question",
          id: `question-${task.id}`,
          at: task.updated,
          task,
        }),
      ),
    ],
    reads: [
      ...briefs
        .filter((brief) => !brief.read)
        .map(
          (brief): Wait => ({
            kind: "brief",
            id: `brief-${brief.id}`,
            at: brief.planned,
            brief,
          }),
        ),
      ...(isNews
        ? [
            {
              kind: "news",
              id: "news",
              at: news.forgotten?.at.at(-1) ?? "",
              news,
            } as const,
          ]
        : []),
      ...desk.reports.map(
        (report): Wait => ({
          kind: "report",
          id: `report-${report.id}`,
          at: report.at,
          report,
        }),
      ),
    ],
  };
}

/** What of it a report asks about still waits. */
export function stillWaits(desk: Desk, named: string[]): Wait[] {
  const names = (wait: Wait) => {
    switch (wait.kind) {
      case "act":
        return wait.actions.map((action) => action.wait);
      case "crew":
        return [wait.question.wait];
      case "signin":
        return [wait.account.wait];
      case "question":
        return desk.asking
          .filter((task) => task.id === wait.task.id)
          .map((task) => task.wait);
      default:
        return [];
    }
  };
  return waiting(desk).asks.filter((wait) =>
    names(wait).some((name) => named.includes(name)),
  );
}

/** How the tasks a report tells of ended, as far as nobody read it. */
export const outcomes = (desk: Desk, brief: Brief): Report[] =>
  desk.reports.filter(
    (report) =>
      brief.ended.includes(report.task) &&
      new Date(report.at) <= new Date(brief.at),
  );

/** The one an address names. Any of its actions names a group, which so keeps
 * its address when one of them is settled. */
export const isNamed = (wait: Wait, id: string | undefined) =>
  wait.kind === "act"
    ? wait.actions.some((action) => `act-${action.id}` === id)
    : wait.id === id;

// ---- An action in words

export const targets = (action: Action): Target[] =>
  action.target === null ? [] : [action.target].flat();

export const actionTitle = (action: Action) =>
  callTitle({
    service: action.service,
    account: action.account,
    tool: action.action,
    targets: targets(action).map((one) => one.name || one.id),
  });

const firstLine = (text: string) => text.trim().split("\n")[0] ?? "";

/** A line of Markdown without its marks, for a list. */
const unmarked = (line: string) =>
  line.replace(/^(#+|[-*>]|\d+\.)\s+/, "").replaceAll("**", "");

export function waitTitle(names: Names, wait: Wait): string {
  switch (wait.kind) {
    case "act": {
      const [first, ...more] = wait.actions;
      if (!first) return "";
      if (!more.length) return actionTitle(first);
      return (
        (first.task !== null && names.tasks[first.task]) ||
        t(`${wait.actions.length} actions`, `${wait.actions.length}つの操作`)
      );
    }
    case "question":
      return wait.task.title;
    case "crew":
      return firstLine(wait.question.what);
    case "signin":
      return t(
        `Sign in to ${wait.account.name} again`,
        `${wait.account.name} にもう一度ログインする`,
      );
    case "report":
      return wait.report.title;
    case "brief":
      return wait.brief.kind === "daily"
        ? t(
            `Daily report of ${time(wait.brief.planned)}`,
            `${time(wait.brief.planned)} の日報`,
          )
        : t(
            `Report of ${time(wait.brief.planned)}`,
            `${time(wait.brief.planned)} の報告`,
          );
    case "news":
      return wait.news.forgotten
        ? t("All passkeys were removed", "パスキーがすべて消されました")
        : t("Your limits changed", "決めごとが変わりました");
  }
}

export function waitLine(names: Names, wait: Wait): string {
  switch (wait.kind) {
    case "act": {
      const [first, ...more] = wait.actions;
      if (!first) return "";
      if (more.length) return wait.actions.map(actionTitle).join(t(", ", "、"));
      return firstLine(first.text ?? first.summary ?? first.shows);
    }
    case "question":
      return firstLine(wait.task.question ?? "");
    case "crew":
      return t(
        `The crew asks: ${names.errands[wait.question.errand]?.about ?? ""}`,
        `作業係が聞いている：${names.errands[wait.question.errand]?.about ?? ""}`,
      );
    case "signin":
      return t(
        "Nothing arrives and nothing goes out",
        "何も届かず、何も送れない",
      );
    case "report":
      return unmarked(firstLine(wait.report.text));
    case "brief": {
      const { ended, waits, carried } = wait.brief;
      const asked = waits.length + carried.length;
      return [
        ended.length &&
          t(`${ended.length} done`, `終わった仕事 ${ended.length}つ`),
        asked && t(`${asked} to answer`, `返事がいるもの ${asked}つ`),
      ]
        .filter(Boolean)
        .join(t(", ", "、"));
    }
    case "news":
      return t("To read", "確かめてください");
  }
}

const kinds: Record<string, () => string> = {
  "public channel": () => t("public channel", "公開チャンネル"),
  "private channel": () => t("private channel", "非公開チャンネル"),
  "direct message": () => t("direct message", "1対1の会話"),
  "group message": () => t("group message", "グループの会話"),
  repository: () => t("repository", "リポジトリ"),
};

/** Who can see an action. */
export function reachWords(reach: Reach | null): string {
  if (!reach) return "";
  const { people, outside, apps } = reach;
  const parts = [
    kinds[reach.kind]?.() ?? reach.kind,
    reach.public && t("anybody can see it", "だれでも見られる"),
    people && t(people === 1 ? "1 person" : `${people} people`, `${people}人`),
    outside && t(`${outside} from outside`, `うち社外 ${outside}人`),
    apps && t(apps === 1 ? "1 app" : `${apps} apps`, `アプリ ${apps}つ`),
  ];
  return parts.filter(Boolean).join(t(", ", "、"));
}

const whys: Record<string, () => string> = {
  rule: () =>
    t(
      "One of your rules says that you are asked.",
      "あなたの決めごとで、聞くことになっています。",
    ),
  model: () =>
    t("The model did not let it pass.", "確認役の AI が通しませんでした。"),
  not_judged: () =>
    t(
      "The model did not decide in time.",
      "確認役の AI が時間内に決められませんでした。",
    ),
  unheard: () =>
    t(
      "What was said before could not be read yet, so the model was not asked.",
      "前のやりとりがまだ読めないので、確認役の AI に聞けませんでした。",
    ),
  another_ai: () =>
    t(
      "Another AI asks for it, and no rule of yours allows that.",
      "ほかの AI が頼んでいて、それを許す決めごとがありません。",
    ),
  unknown: () =>
    t(
      "Nobody could tell what this action does.",
      "この操作が何をするのか、わかりませんでした。",
    ),
  may_have_happened: () =>
    t(
      "The same was tried before, and nobody can tell whether it happened. Look there first.",
      "前に同じことを試していて、できたかどうかわかりません。先に向こうを見てください。",
    ),
  it_changed: () =>
    t(
      "It changed since it was agreed to, or more people would see it now.",
      "前に決めた時から中身が変わったか、見える人が増えています。",
    ),
  beyond_consent: () =>
    t(
      "You let the like of this pass until this work is over. By now it is public, more people from outside see it, others are told, it goes out in another name, or nobody knows that any more. To let it go out settles this one alone.",
      "この仕事が終わるまで聞かないと決めた時から、公開になった、外部の人が増えた、通知先が増えた、名義が変わった、のどれかか、それがわからなくなりました。進めても、この1件だけです。",
    ),
};
/** What ends the silence before the task does. */
export const stillAsked = () =>
  t(
    "You are still asked where it becomes public, more people from outside see it, others are told, it goes out in another name, or nobody knows that any more.",
    "公開になる、外部の人が増える、通知先が増える、名義が変わる、のどれかか、それがわからなくなった時は、また聞きます。",
  );
const lostUndo = (action: Action) =>
  isFinal(action)
    ? t(
        "Since it was agreed to, it turned out that it cannot be undone.",
        "決めた後で、元に戻せないとわかりました。",
      )
    : t(
        "It could be undone when it was agreed to. Now nobody knows whether it can.",
        "決めた時は元に戻せましたが、今は戻せるかどうかわかりません。",
      );

export const askedWhy = (action: Action) =>
  [action.why && whys[action.why]?.(), action.undo_lost && lostUndo(action)]
    .filter(Boolean)
    .join(" ");

const unknowns: Record<string, () => string> = {
  only_reads: () => t("whether it changes anything", "何かを変えるか"),
  reaches_others: () => t("whether others learn of it", "ほかの人に伝わるか"),
  can_be_undone: () => t("whether it can be undone", "元に戻せるか"),
  target: () => t("what it is done to", "何に対して行うか"),
  within: () => t("where that lies", "それがどこにあるか"),
  reach: () => t("who can see it", "だれに見えるか"),
  as: () => t("in whose name it goes out", "だれの名前で出るか"),
  notifies: () => t("who is notified", "だれに通知が行くか"),
};
export const unknownWords = (action: Action) =>
  action.unknown.map((name) => unknowns[name]?.() ?? name).join(t(", ", "、"));

/** Whether it is known that nothing takes it back. */
export const isFinal = (action: Action) => action.can_be_undone === false;

/** Each kind of action once, for a rule that is made for it. */
export function likes(actions: Action[]): Action[] {
  const key = (one: Action) =>
    JSON.stringify([one.account, one.action, targets(one).map(({ id }) => id)]);
  return [...new Map(actions.map((one) => [key(one), one])).values()];
}

// ---- What the person should know of

/** A rule whose action is gone, and what holds in its place. */
export function lostWords(lost: Lost): [string, string] {
  const holds = {
    never: t(
      "Until you change it, it forbids everything there.",
      "直すまで、そこでは何もできません。",
    ),
    ask: t(
      "Until you change it, you are asked about everything there, and the secretary cannot look anything up there.",
      "直すまで、そこでは何でもあなたに聞き、秘書は調べものもできません。",
    ),
    allow: t("It allows nothing.", "何も許していません。"),
  }[lost.decision];
  const gone = lost.everywhere
    ? t(
        "An account has no action of the name in it.",
        "書かれた名前の操作がないアカウントがあります。",
      )
    : t(
        "The account has no action of the name in it.",
        "書かれた名前の操作が、そのアカウントにありません。",
      );
  return [
    t("A rule of yours fits nothing", "効いていない決めごとがあります"),
    `${lost.rule}${t(". ", "。")}${gone} ${holds}`,
  ];
}

export const heldWords = (held: Held) =>
  held.why === "daily_limit"
    ? t(
        "As many errands started today as `models.crew.per_day` in config.toml allows",
        "今日始められる作業の数（config.toml の `models.crew.per_day`）に達した",
      )
    : held.why === "usage_share"
      ? t(
          "More of the usage limits is spent than `runs.share` in config.toml allows",
          "利用枠の決めた分（config.toml の `runs.share`）を使いきった",
        )
      : whyWords(held.why);
