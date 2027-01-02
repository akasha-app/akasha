import { t, time } from "./language.ts";

export interface Job {
  for: "items" | "conversation" | "task" | "errand";
  sources?: string[];
  conversation?: string;
  task?: number;
  errand?: number;
}

export interface Run extends Job {
  run: number;
  started: string;
  ended?: string;
  outcome?: string;
  error?: string;
  refused?: number;
  hosts?: string[];
}

export interface Waiting {
  task?: number;
  errand?: number;
  conversation?: string;
  items?: number;
  why: string | null;
  until?: string;
}

export interface Problem {
  what: string;
  code: string;
  words: string;
}

/** An agent that cannot work. */
export interface Unable {
  who: string;
  code: string;
  since: string;
}

export interface Spent {
  at: string;
  share: number;
  limits: { percent: number; resets: string | null }[];
}

/** The titles of the tasks and what the errands are for, by number. */
export interface Names {
  tasks: Record<string, string>;
  errands: Record<string, { task: number; about: string }>;
}

/** What `/api/now` answers with. */
export interface Now extends Names {
  page: string;
  serving: string | null;
  at_login: { works: boolean } | null;
  problems: Problem[];
  unable: Unable[];
  /** How many messages of the person wait for an answer. */
  unanswered: number;
  today: Record<string, { used: number; limit?: number }>;
  running: Run[];
  waiting: Waiting[];
  questions: number | null;
  unread_reports: number;
  latest: Run[];
  usage: Record<string, Spent>;
}

/** How many things on the Desk wait for the person. */
export const waits = (now?: Now) =>
  (now?.questions ?? 0) + (now?.unread_reports ?? 0);

export const isCrews = (job: { errand?: number }) => job.errand !== undefined;

export const who = (job: { errand?: number }) =>
  isCrews(job) ? t("Crew", "作業係") : t("Secretary", "秘書");

const named = (names: Names, job: Partial<Job>) => {
  if (job.errand !== undefined)
    return (
      names.errands[job.errand]?.about ||
      t(`Errand ${job.errand}`, `作業 ${job.errand}`)
    );
  if (job.task !== undefined)
    return names.tasks[job.task] || t(`Task ${job.task}`, `仕事 ${job.task}`);
  if (job.conversation !== undefined)
    return t("A conversation", "チャットの会話");
};

export const runTitle = (names: Names, run: Run) =>
  named(names, run) ??
  t(
    `What arrived from ${run.sources?.join(", ")}`,
    `${run.sources?.join("、")} から届いたもの`,
  );

export const waitTitle = (now: Now, waiting: Waiting) =>
  named(now, waiting) ??
  t(
    waiting.items === 1
      ? "1 thing that arrived"
      : `${waiting.items} things that arrived`,
    `届いたもの ${waiting.items}件`,
  );

/** Where more is told about what waits. */
export function waitPlace(now: Now, waiting: Waiting): string {
  const task =
    waiting.errand === undefined
      ? waiting.task
      : now.errands[waiting.errand]?.task;
  return task === undefined ? "/inbox" : `/tasks/${task}`;
}

const whys: Record<string, () => string> = {
  later: () => t("Read together once a day", "1日に1回、まとめて読む"),
  running: () =>
    t("After the run busy with the same", "同じ件の実行が終わるのを待っている"),
  parallel_limit: () =>
    t("As many tasks as allowed are in work", "同時に進める数に達している"),
  clerks: () =>
    t("Every clerk that may work is busy", "秘書の手がすべてふさがっている"),
  daily_limit: () =>
    t("Today's limit of runs is reached", "今日の回数の上限に達した"),
  retry_later: () =>
    t("The last run moved nothing", "前の実行で進まなかったので、間をあける"),
  signed_out: () =>
    t(
      "The agent is signed out; sign it in with `akasha agent`",
      "AI がログアウトしている。`akasha agent` でログインする",
    ),
  unable: () => t("The agent cannot work", "AI が動けない"),
  no_crew: () =>
    t("config.toml names no crew", "config.toml に作業係の設定がない"),
  quiet: () =>
    t("Until none of your words waits", "あなたの言葉への返事が先に済むまで"),
  usage_share: () =>
    t("The share of the usage limits is spent", "利用枠の決めた分を使いきった"),
};
export const whyWords = (why: string | null) =>
  why ? (whys[why]?.() ?? why) : "";

const outcomes: Record<string, () => string> = {
  finished: () => t("Finished", "終わった"),
  stopped: () => t("Stopped", "途中で止まった"),
  timed_out: () => t("Took too long", "時間切れ"),
  signed_out: () => t("The agent is signed out", "AI がログアウトしている"),
  failed: () => t("Failed", "失敗した"),
  died: () => t("Ended without a word", "途中で落ちた"),
};

export const wentWell = (run: Run) => run.outcome === "finished";

export function outcomeWords(run: Run): string {
  if (!run.outcome) return t("Running", "動いている");
  const words = [outcomes[run.outcome]?.() ?? run.outcome];
  if (run.error) words.push(run.error);
  if (run.refused)
    words.push(t(`${run.refused} refused`, `${run.refused}件を断った`));
  if (run.hosts?.length)
    words.push(
      t(
        `not let through to ${run.hosts.join(", ")}`,
        `${run.hosts.join("、")} への通信を止めた`,
      ),
    );
  return words.join(t(", ", "、"));
}

const gate: Record<string, () => [string, string]> = {
  starting: () => [
    t("Gate is starting", "Gate が始まるところです"),
    t(
      "The system may be asking you whether Akasha may use its key.",
      "パソコンが「Akasha に鍵を使わせるか」を聞いているかもしれません。",
    ),
  ],
  asks_for_key: () => [
    t(
      "Answer the question on the screen of your Mac",
      "Mac の画面に出ている確認に答えてください",
    ),
    t(
      "It is probably asking whether Akasha may use the key of Gate. With “Always Allow” it does not ask again before the next update.",
      "Akasha に Gate の鍵を使わせてよいか、Mac が聞いているようです。「常に許可」を選ぶと、次の更新まで聞かれません。",
    ),
  ],
  part_ended: () => [
    t("A part of Gate ended", "Gate の一部が止まりました"),
    t("Start `akasha serve` again.", "`akasha serve` を始め直してください。"),
  ],
  already_running: () => [
    t("Gate does not run", "Gate が動いていません"),
    t(
      "Another Gate holds its folder. Stop that one.",
      "別の Gate が同じフォルダを使っています。そちらを止めてください。",
    ),
  ],
};

const board: Record<string, () => string> = {
  refused: () => "決めごとで禁じられています。",
  waiting: () => "あなたの返事を待っています。",
  missing_permission: () =>
    "ボードを読む許可がないままつながれています。設定のアカウントから、もう一度ログインしてください。",
  unknown_answer: () =>
    "この版の Akasha が知らない形で答えが返りました。直すには新しい版が要ります。",
  unknown_board: () =>
    "設定に書かれた名前の、開いているボードがありません。`tracker` の `board` と `owner` を見てください。",
  several_boards: () =>
    "設定に書かれた名前のボードがいくつもあります。使うものに別の名前を付けてください。",
};

/** What does not work, and what the person can do. */
export function problemWords(problem: Problem): [string, string] {
  const { what, code, words } = problem;
  if (what === "gate")
    return (
      gate[code]?.() ?? [
        t("Gate does not run", "Gate が動いていません"),
        t(
          words,
          `何も届かず、何も送れません（${code}）。くわしくは Gate のログにあります。`,
        ),
      ]
    );
  if (what === "board")
    return [
      t("The board of the tasks cannot be read", "仕事のボードが読めません"),
      t(
        words,
        board[code]?.() ??
          `設定の \`tracker\` とアカウントを見てください（${code}）。`,
      ),
    ];
  if (what === "screening")
    return [
      t(
        "What others write is not being checked",
        "届いた文を確かめられていません",
      ),
      t(
        words,
        `秘書をだまそうとする文がないかを、このところ確かめられていません（${code}）。届いたものは、確かめていないと伝えたうえで秘書に渡しています。また確かめられるようになると、この知らせは消えます。`,
      ),
    ];
  return [t(`Problem with ${what}`, `${what} に問題があります`), code];
}

const unableRoles: Record<string, () => string> = {
  secretary: () => t("The secretary", "秘書"),
  crew: () => t("The crew", "作業係"),
  triage: () => t("The sorting of what arrives", "届いたものの仕分け"),
  gate: () => t("The check of what goes out", "送るものの確認"),
};

const command = (who: string) =>
  who === "secretary" ? "`akasha agent`" : `\`akasha agent ${who}\``;

/** Why an agent cannot work, and what the person can do. */
const reasons: Record<string, (who: string) => [string, string]> = {
  signed_out: (who) => [
    t("The login of the AI has ended.", "AI のログインが切れています。"),
    who === "crew"
      ? t(
          "Sign in to your own agent again.",
          "ふだん使っている AI にログインし直してください。",
        )
      : t(
          `Sign it in with ${command(who)}.`,
          `${command(who)} でログインし直してください。`,
        ),
  ],
  unpaid: () => [
    t(
      "The plan of the AI has ended, or a payment is due.",
      "AI の契約が切れているか、支払いが済んでいません。",
    ),
    t(
      "Renew or pay where you have the plan.",
      "契約している AI のサイトで、契約と支払いを確かめてください。",
    ),
  ],
  usage_limit: () => [
    t("The usage limit of the AI is reached.", "AI の利用枠を使いきりました。"),
    t(
      "Wait until it starts anew, or raise it.",
      "枠が戻るのを待つか、枠を増やしてください。",
    ),
  ],
  no_program: () => [
    t(
      "The program of the AI is not there.",
      "AI のプログラムが見つかりません。",
    ),
    t(
      "Install it, or name it under `program` in config.toml.",
      "入れ直すか、config.toml の `program` に場所を書いてください。",
    ),
  ],
};

const holdsUp = ({ what, code }: Problem) =>
  what === "gate" && code === "asks_for_key";

/** Whether a page tells of it, since the warnings above each page do not. */
export const isBelow = (problem: Problem) => !holdsUp(problem);

export interface Warning {
  title: string;
  why: string;
  /** What the person can do. */
  what: string;
}

/** The agents that cannot work, those with the same reason in one. */
export function warnings(now: Now): Warning[] {
  const byReason = new Map<string, Unable[]>();
  for (const one of now.unable) {
    const needsOwn = one.code === "signed_out";
    const key = needsOwn ? `${one.code} ${one.who}` : one.code;
    byReason.set(key, [...(byReason.get(key) ?? []), one]);
  }
  const held = now.problems.filter(holdsUp).map((problem) => {
    const [title, what] = problemWords(problem);
    const why = t(
      "Until then nothing reaches you from outside and nothing goes out.",
      "答えるまで、外からは何も届かず、何も送れません。",
    );
    return { title, why, what };
  });
  const unable = [...byReason.values()].map((all) => {
    const [{ code, who }] = all as [Unable];
    const since = all.map((one) => one.since).sort()[0] as string;
    const names = all.map((one) => unableRoles[one.who]?.() ?? one.who);
    const [why, what] = reasons[code]?.(who) ?? [
      t(`It fails each time (${code}).`, `動かすたびに失敗します（${code}）。`),
      t(
        "It is tried again. The Journal tells of each run.",
        "自動でまたためします。「実行」に1回ごとの記録があります。",
      ),
    ];
    const isSecretary = all.some((one) => one.who === "secretary");
    const count = isSecretary ? now.unanswered : 0;
    const waiting =
      count > 0
        ? t(
            count === 1
              ? " 1 message waits for an answer."
              : ` ${count} messages wait for an answer.`,
            `返事を待っている発言が${count}件あります。`,
          )
        : "";
    // A new login is noticed without that.
    const again =
      isSecretary && reasons[code] && code !== "signed_out"
        ? t(
            " Then write to the secretary, and it starts at once.",
            "直ったあとに秘書へ話しかけると、すぐ動きだします。",
          )
        : "";
    return {
      title: t(
        `${names.join(", ")} cannot work since ${time(since)}`,
        `${names.join("と")}が動けません（${time(since)} から）`,
      ),
      why: `${why}${waiting}`,
      what: `${what}${again}`,
    };
  });
  return [...held, ...unable];
}

/** The page in one sentence. */
export function summary(now: Now): string {
  if (!now.serving)
    return t(
      "Akasha does not run, so nothing starts. Start it with `akasha serve`.",
      "Akasha が動いていないので、何も始まりません。`akasha serve` で始めてください。",
    );
  const crew = now.running.filter(isCrews).length;
  const own = now.running.length - crew;
  const busy = [
    own && t(`${own} of the secretary`, `秘書が${own}つ`),
    crew && t(`${crew} of the crew`, `作業係が${crew}つ`),
  ].filter(Boolean);
  if (busy.length)
    return t(
      `Running: ${busy.join(", ")}.`,
      `${busy.join("、")}動いています。`,
    );
  if (now.waiting.length)
    return t(
      "Nothing runs. What waits tells why below.",
      "動いているものはありません。待っている理由は下にあります。",
    );
  if (waits(now))
    return t(
      "Nothing runs. What waits for you is on the Desk.",
      "動いているものはありません。「待っている」に、あなたを待っているものがあります。",
    );
  return t(
    "Nothing runs and nothing waits.",
    "動いているものも、待っているものもありません。",
  );
}

export const roles: Record<string, () => string> = {
  secretary: () => t("Secretary", "秘書"),
  crew: () => t("Crew", "作業係"),
  triage: () => t("Sorting what arrives", "届いたものの仕分け"),
  gate: () => t("Checking what goes out", "送るものの確認"),
};

export const today = (now: Now): string[] =>
  Object.entries(now.today).map(([role, { used, limit }]) => {
    const name = roles[role]?.() ?? role;
    return limit === undefined
      ? t(`${name}: ${used}`, `${name} ${used}回`)
      : t(
          `${name}: ${used} of ${limit}`,
          `${name} ${used}回（上限 ${limit}回）`,
        );
  });

export const resets = (at: string | null) =>
  at ? t(`Starts again at ${time(at)}.`, `${time(at)} に戻る。`) : "";
