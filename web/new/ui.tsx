import * as Checkbox from "@kobalte/core/checkbox";
import type { JSX } from "@solidjs/web";
import {
  createContext,
  createSignal,
  For,
  Match,
  Show,
  Switch,
  useContext,
} from "solid-js";
import { t, time } from "../src/language.ts";
import type { Link } from "../src/records.ts";
import type { Refusal } from "../src/server.ts";
import { paths } from "./icons.ts";

export const Icon = (props: { name: string }) => (
  <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
    <For each={paths[props.name] ?? []}>{(d) => <path d={d} />}</For>
  </svg>
);

/** Tells the kind of a thing before its name is read. */
export const Sign = (props: { name?: string }) => (
  <Show when={props.name}>
    {(name) => (
      <span class="sign">
        <Icon name={name()} />
      </span>
    )}
  </Show>
);

/** Words in which `code` is set apart by backquotes. */
export const Words = (props: { of: string }) => (
  <For each={props.of.split("`")}>
    {(part, at) => (at() % 2 ? <code>{part}</code> : part)}
  </For>
);

export const Fold = (props: { name: string; children: JSX.Element }) => (
  <details class="folder">
    <summary class="folds">
      <Icon name="right" />
      <span>{props.name}</span>
    </summary>
    <div class="opened">{props.children}</div>
  </details>
);

const services: Record<string, string> = {
  slack: "slack",
  gmail: "mail",
  github: "github",
  google_calendar: "calendar",
};
/** The sign of who is at the other end. */
export const signOf = (service: string | null | undefined) =>
  service ? (services[service] ?? "services") : "arrived";

/** Words whose numbers a look may set apart. */
export const Figures = (props: { of: string }) => (
  <For each={props.of.split(/(\d[\d:]*)/)}>
    {(part, at) => (at() % 2 ? <b class="figure">{part}</b> : part)}
  </For>
);

export const Empty = (props: { children: JSX.Element }) => (
  <div class="empty">{props.children}</div>
);

/** What was read, or why there is nothing to see yet. */
export const Told = <T,>(props: {
  from: {
    told: () => T | undefined;
    lost: () => boolean;
    refusal: () => Refusal | undefined;
  };
  children: (told: () => T) => JSX.Element;
}) => (
  <Show
    when={props.from.told()}
    fallback={
      <Empty>
        <Switch fallback={t("Reading…", "読んでいます…")}>
          <Match when={props.from.refusal()?.status === 404}>
            {t("This is not there any more.", "これはもうありません。")}
          </Match>
          <Match when={props.from.refusal()}>
            {(refusal) => refusal().message}
          </Match>
          <Match when={props.from.lost()}>
            {t("Akasha does not answer.", "Akasha から返事がありません。")}
          </Match>
        </Switch>
      </Empty>
    }
  >
    {(told) => (
      <>
        <Show when={props.from.refusal() || props.from.lost()}>
          <p class="stale" role="alert">
            {t(
              "This could not be read again, so it may be out of date.",
              "新しい内容を読めていません。前に読んだものを出しています。",
            )}{" "}
            {props.from.refusal()?.message}
          </p>
        </Show>
        {props.children(told as () => T)}
      </>
    )}
  </Show>
);

// ---- A line of a report

/** Who speaks. What Akasha put together from its records names nobody. */
export type Voice = "secretary" | "crew" | "person" | "others" | "record";

export const voiceOf = (by: string | null): Voice =>
  by === "person"
    ? "person"
    : by === "秘書" || by === "secretary"
      ? "secretary"
      : by === "作業係" || by === "crew"
        ? "crew"
        : "others";

const voices: Record<Voice, () => string> = {
  secretary: () => t("Secretary", "秘書"),
  crew: () => t("Crew", "作業係"),
  person: () => t("You", "あなた"),
  others: () => "",
  record: () => "",
};

const signs: Record<Voice, string | undefined> = {
  secretary: "message",
  crew: "crew",
  person: "user",
  others: undefined,
  record: undefined,
};

/** The day a report is of, which its times need not name. */
export const DayOfReport = createContext<Date | null>(null);

/** One line, and beside it when it was and whose words it holds. */
export const Line = (props: {
  at?: string;
  voice?: Voice;
  /** In place of the name of the voice. */
  who?: string;
  /** In place of the sign of the voice. */
  sign?: string;
  now?: boolean;
  children: JSX.Element;
}) => {
  const day = useContext(DayOfReport);
  return (
    <div class={["line", props.voice ?? "record", { now: !!props.now }]}>
      <p class="margin">
        <Show when={props.at}>
          {(at) => <time>{time(at(), day ?? undefined)}</time>}
        </Show>
        <span>
          <Sign name={props.sign ?? signs[props.voice ?? "record"]} />
          {props.who ?? voices[props.voice ?? "record"]()}
        </span>
      </p>
      <div class="line-text">{props.children}</div>
    </div>
  );
};

/** Words of somebody, as they wrote them. */
export const Said = (props: { children: JSX.Element }) => (
  <p class="said as-typed">
    <Sign name="message" />
    {props.children}
  </p>
);

/** What is pressed to open something, wherever that is. */
export const FoldHead = (props: {
  name: string;
  /** How much there is in it. */
  count?: string;
  note?: string;
  sign?: string;
  isOpen: boolean;
  turn: () => void;
}) => (
  <button
    type="button"
    class="folds"
    aria-expanded={props.isOpen ? "true" : "false"}
    onClick={() => props.turn()}
  >
    <Icon name="right" />
    <Sign name={props.sign} />
    <span>{props.name}</span>
    <Show when={props.count}>
      <span class="count">{props.count}</span>
    </Show>
    <Show when={props.note}>
      <span class="folds-note">{props.note}</span>
    </Show>
    <Show when={props.isOpen}>
      <span class="folds-note closes" aria-hidden="true">
        {t("Close", "閉じる")}
      </span>
    </Show>
  </button>
);

/** Opens what a line rests on, in its place. It is read only then. */
export function Opens(props: {
  name: string;
  count?: string;
  note?: string;
  sign?: string;
  children: () => JSX.Element;
}) {
  const [isOpen, setOpen] = createSignal(false);
  return (
    <div class={["folder", { open: isOpen() }]}>
      <FoldHead
        name={props.name}
        count={props.count}
        note={props.note}
        sign={props.sign}
        isOpen={isOpen()}
        turn={() => setOpen(!isOpen())}
      />
      <Show when={isOpen()}>
        <div class="opened">{props.children()}</div>
      </Show>
    </div>
  );
}

/** A text exactly as it goes out or came in. */
export const Sheet = (props: {
  name: string;
  sign?: string;
  children: JSX.Element;
}) => (
  <figure class="sheet-of">
    <figcaption>
      <Sign name={props.sign} />
      {props.name}
    </figcaption>
    {props.children}
  </figure>
);

/** What is asked. It is the strongest thing on the sheet it stands on. */
export const Question = (props: {
  /** It is in the words of somebody else. */
  isSaid?: boolean;
  children: JSX.Element;
}) => <h4 class={["asked", { said: !!props.isSaid }]}>{props.children}</h4>;

// ---- What a thing is made of

const kinds: Record<string, () => [icon: string, name: string]> = {
  tasks: () => ["tasks", t("Task", "仕事")],
  inbox: () => ["arrived", t("Arrived", "届いたもの")],
  journal: () => ["runs", t("Run", "実行")],
  sent: () => ["sent", t("Sent", "送信")],
  report: () => ["tasks", t("Report", "報告")],
  diary: () => ["diary", t("Diary", "日記")],
  archive: () => ["archive", t("Document", "文書")],
};
/** Their names in an address say nothing to a person. */
const UNNUMBERED = ["report", "diary", "archive"];

/** The way from one thing to another. It looks the same wherever it stands. */
export const Ref = (props: {
  kind: string;
  of: string | number;
  name?: string;
}) => {
  const shown = () => kinds[props.kind]?.() ?? ["dots", props.kind];
  return (
    <a class="ref" href={`/${props.kind}/${encodeURIComponent(props.of)}`}>
      <Icon name={shown()[0]} />
      <span class="ref-kind">{shown()[1]}</span>{" "}
      {props.name && UNNUMBERED.includes(props.kind) ? "" : props.of}
      <Show when={props.name}>
        <span class="ref-name">{props.name}</span>
      </Show>
    </a>
  );
};

/** The way out of Akasha. Where it leads is there to be read. */
export const Out = (props: { link: Link }) => (
  <a
    class="out"
    href={props.link.to}
    target="_blank"
    rel="noopener noreferrer"
    title={props.link.to}
  >
    <Icon name="external" />
    {t(`Open at ${props.link.host}`, `${props.link.host} で開く`)}
  </a>
);

// ---- What is set

export const Check = (props: {
  on: boolean;
  set: (on: boolean) => void;
  children: JSX.Element;
}) => (
  <Checkbox.Root class="check" checked={props.on} onChange={props.set}>
    <Checkbox.Input class="check-input" />
    <Checkbox.Control class="check-box">
      <Checkbox.Indicator>
        <Icon name="ok" />
      </Checkbox.Indicator>
    </Checkbox.Control>
    <Checkbox.Label>{props.children}</Checkbox.Label>
  </Checkbox.Root>
);

// ---- What one has to know before one decides

export const Warn = (props: { bad?: boolean; children: JSX.Element }) => (
  <div class={["warn", { bad: !!props.bad }]}>
    <Icon name="alert" />
    <p>{props.children}</p>
  </div>
);

/** Warns of what the eye misses in a text the person decides by. */
export const Unseen = (props: { of: string[] }) => (
  <Show when={props.of.length}>
    <Warn bad>
      {t(
        `It holds characters that cannot be seen: ${props.of.join(", ")}`,
        `目に見えない文字が混ざっています（${props.of.join("、")}）。`,
      )}
    </Warn>
  </Show>
);
