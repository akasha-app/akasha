import * as Checkbox from "@kobalte/core/checkbox";
import type { JSX } from "@solidjs/web";
import { createEffect, createMemo, For, Match, Show, Switch } from "solid-js";
import { paths } from "./icons.ts";
import { t } from "./language.ts";
import { draw } from "./prose.ts";
import type { Link } from "./records.ts";
import type { Refusal } from "./server.ts";

export const Icon = (props: { name: string }) => (
  <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
    <For each={paths[props.name] ?? []}>{(d) => <path d={d} />}</For>
  </svg>
);

export type Mark = "you" | "run" | "ok" | "bad" | "later" | "off" | "news";

const marks: Record<Mark, () => [icon: string, words: string]> = {
  you: () => ["ask", t("Waits for you", "あなたを待っている")],
  run: () => ["play", t("Running", "動いている")],
  ok: () => ["ok", t("Done", "済み")],
  bad: () => ["alert", t("Went wrong", "うまくいかなかった")],
  later: () => ["clock", t("Waits", "待っている")],
  off: () => ["dash", t("Left alone", "そのまま")],
  news: () => ["dots", t("New", "新しい")],
};

/** The one way a state looks, in every list and on every page. */
export const State = (props: { mark: Mark; words?: string }) => (
  <span class={["state", props.mark]}>
    <Icon name={marks[props.mark]()[0]} />
    <Show
      when={props.words}
      fallback={<span class="hush">{marks[props.mark]()[1]}</span>}
    >
      <span>{props.words}</span>
    </Show>
  </span>
);

/** Words in which `code` is set apart by backquotes. */
export const Words = (props: { of: string }) => (
  <For each={props.of.split("`")}>
    {(part, at) => (at() % 2 ? <code>{part}</code> : part)}
  </For>
);

export const Group = (props: {
  name: string;
  count?: number;
  children: JSX.Element;
}) => (
  <div class="group">
    <h2>
      {props.name}
      <span>{props.count}</span>
    </h2>
    <ul>{props.children}</ul>
  </div>
);

export const Row = (props: {
  to: string;
  mark: Mark;
  title: string;
  line: string;
  at: string;
  on?: boolean;
  quiet?: boolean;
}) => (
  <li class={["row", { on: !!props.on, quiet: !!props.quiet }]}>
    <a href={props.to} aria-current={props.on ? "true" : undefined}>
      <State mark={props.mark} />
      <span class="row-title">{props.title}</span>
      <span class="row-at">{props.at}</span>
      <span class="row-line">
        <Words of={props.line} />
      </span>
    </a>
  </li>
);

export const Part = (props: { name: string; children: JSX.Element }) => (
  <section class="part">
    <h3>{props.name}</h3>
    {props.children}
  </section>
);

export const Facts = (props: { of: [name: string, what: JSX.Element][] }) => (
  <dl class="facts">
    <For each={props.of.filter(([, what]) => what)}>
      {([name, what]) => (
        <>
          <dt>{name}</dt>
          <dd>{typeof what === "string" ? <Words of={what} /> : what}</dd>
        </>
      )}
    </For>
  </dl>
);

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

export const Problems = (props: { of: [what: string, more: string][] }) => (
  <Show when={props.of.length}>
    <div class="problems" role="alert">
      <For each={props.of}>
        {([what, more]) => (
          <div>
            <Icon name="alert" />
            <p>
              <strong>{what}</strong>
              <Words of={more} />
            </p>
          </div>
        )}
      </For>
    </div>
  </Show>
);

// ---- A list, and the one thing of it that is open

export const Split = (props: {
  title: string;
  /** Where the list stands alone. */
  to: string;
  isOpen: boolean;
  tools?: JSX.Element;
  list: JSX.Element;
  children: JSX.Element;
}) => (
  <div class={["split", { open: props.isOpen }]}>
    <section class="list" aria-label={props.title}>
      <header class="list-head">
        <h1>{props.title}</h1>
        {props.tools}
      </header>
      <div class="list-scroll">{props.list}</div>
    </section>
    <section class="detail">
      <a class="back" href={props.to}>
        <Icon name="back" />
        {props.title}
      </a>
      {props.children}
    </section>
  </div>
);

export const Filter = (props: {
  label: string;
  options: [id: string, name: string][];
  value: string;
  set: (id: string) => void;
}) => (
  <fieldset class="filter" aria-label={props.label}>
    <For each={props.options} keyed={([id]) => id}>
      {(option) => (
        <button
          type="button"
          aria-pressed={props.value === option()[0] ? "true" : "false"}
          onClick={() => props.set(option()[0])}
        >
          {option()[1]}
        </button>
      )}
    </For>
  </fieldset>
);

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

export const More = (props: { when: boolean; more: () => void }) => (
  <Show when={props.when}>
    <button type="button" class="older" onClick={() => props.more()}>
      {t("Show earlier ones", "もっと前を出す")}
    </button>
  </Show>
);

/** Near enough to the end to be taken along with it. */
const NEAR = 40;

export function Detail(props: {
  kind: string;
  mark: Mark;
  state: string;
  title: string;
  /** Whether more is added at the end, which then stays in sight. */
  grows?: boolean;
  bar?: JSX.Element;
  children: JSX.Element;
}) {
  let scroller: HTMLDivElement | undefined;
  let article: HTMLElement | undefined;
  createEffect(
    () => !!props.grows,
    (grows) => {
      if (!grows || !scroller || !article) return;
      const box = scroller;
      let isAtEnd = true;
      let last = box.scrollTop;
      // Being away from the end is not enough: the box can have shrunk since
      // it was taken there, and only the person moves it up.
      const moved = () => {
        const isNear =
          box.scrollHeight - box.scrollTop - box.clientHeight < NEAR;
        if (isNear) isAtEnd = true;
        else if (box.scrollTop < last) isAtEnd = false;
        last = box.scrollTop;
      };
      const follow = new ResizeObserver(() => {
        if (!isAtEnd) return;
        box.scrollTop = box.scrollHeight;
        last = box.scrollTop;
      });
      follow.observe(article);
      follow.observe(box);
      box.addEventListener("scroll", moved, { passive: true });
      return () => {
        // The last words can come together with the end.
        if (isAtEnd)
          requestAnimationFrame(() => {
            box.scrollTop = box.scrollHeight;
          });
        follow.disconnect();
        box.removeEventListener("scroll", moved);
      };
    },
  );
  return (
    <>
      <div class="detail-scroll" ref={scroller}>
        <article ref={article}>
          <p class="crumb">
            <span>{props.kind}</span>
            <State mark={props.mark} words={props.state} />
          </p>
          <h2 class="title">{props.title}</h2>
          {props.children}
        </article>
      </div>
      <Show when={props.bar}>
        <div class="bar">{props.bar}</div>
      </Show>
    </>
  );
}

// ---- What a thing is made of

const kinds: Record<string, () => [icon: string, name: string]> = {
  tasks: () => ["tasks", t("Task", "仕事")],
  inbox: () => ["arrived", t("Arrived", "届いたもの")],
  journal: () => ["runs", t("Run", "実行")],
  sent: () => ["sent", t("Sent", "送信")],
};

/** The way from one thing to another. It looks the same wherever it stands. */
export const Ref = (props: { kind: string; of: string | number }) => {
  const shown = () => kinds[props.kind]?.() ?? ["dots", props.kind];
  return (
    <a class="ref" href={`/${props.kind}/${props.of}`}>
      <Icon name={shown()[0]} />
      {shown()[1]} {props.of}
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

export const Fold = (props: { name: string; children: JSX.Element }) => (
  <details class="fold">
    <summary>
      <Icon name="right" />
      {props.name}
    </summary>
    {props.children}
  </details>
);

/** A text of somebody else, or of the AI. */
export function Prose(props: { text: string; html?: string | null }) {
  const drawn = createMemo(() =>
    props.html ? draw(props.text, props.html) : undefined,
  );
  return (
    <Show
      when={drawn()}
      fallback={
        <>
          <Show when={props.html}>
            <p class="hides">
              {t(
                "Shown as it was typed, since drawn it would hide a part.",
                "整えると見えなくなる部分があるので、書かれたまま出しています。",
              )}
            </p>
          </Show>
          <p class="as-typed">{props.text}</p>
        </>
      }
    >
      {drawn()}
    </Show>
  );
}
