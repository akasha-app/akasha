import type { JSX } from "@solidjs/web";
import { createEffect, createSignal, For, Show } from "solid-js";
import { t } from "../src/language.ts";
import type { Mark } from "../src/ui.tsx";
import { Icon, Sign, Words } from "./ui.tsx";

// A list is a page of its own, and so is each thing in it.

/** What the thing that is open is called, for the title of the window. */
export const [opened, setOpened] = createSignal("");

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

export const Index = (props: {
  title: string;
  sign: string;
  /** Where the list stands. */
  to: string;
  isOpen: boolean;
  /** The page it is a part of, and what leads to the other parts of that. */
  within?: {
    title: string;
    sign: string;
    to: string;
    Parts: () => JSX.Element;
  };
  tools?: JSX.Element;
  list: JSX.Element;
  /** The one that is open. */
  children?: JSX.Element;
}) => (
  <>
    <nav class="crumbs" aria-label={t("Where you are", "いまの場所")}>
      <a href="/">{t("Report", "報告")}</a>
      <Show when={props.isOpen && props.within}>
        {(within) => <a href={within().to}>{within().title}</a>}
      </Show>
      <Show when={props.isOpen}>
        <a href={props.to}>{props.title}</a>
      </Show>
    </nav>
    <Show
      when={props.isOpen}
      fallback={
        <section class="index" aria-label={props.title}>
          <h1 class="title">
            <Sign name={props.within?.sign ?? props.sign} />
            {props.within?.title ?? props.title}
          </h1>
          {props.within?.Parts()}
          {props.tools}
          {props.list}
        </section>
      }
    >
      {props.children}
    </Show>
  </>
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

export const Group = (props: {
  name: string;
  count?: number;
  children: JSX.Element;
}) => (
  <div class="group">
    <h2>
      {props.name}
      <Show when={props.count}>
        <span>{props.count}</span>
      </Show>
    </h2>
    <ul>{props.children}</ul>
  </div>
);

export const Row = (props: {
  to: string;
  mark?: Mark;
  title: string;
  line: string;
  at: string;
  quiet?: boolean;
  /** Stands beside its title. */
  beside?: JSX.Element;
}) => (
  <li class={["row", { quiet: !!props.quiet }]}>
    <a href={props.to} data-step>
      <Show when={props.mark}>{(mark) => <State mark={mark()} />}</Show>
      <span class="row-title">
        {props.title}
        {props.beside}
      </span>
      <span class="row-at">{props.at}</span>
      <span class="row-line">
        <Words of={props.line} />
      </span>
    </a>
  </li>
);

export const More = (props: { when: boolean; more: () => void }) => (
  <Show when={props.when}>
    <button type="button" class="acts" onClick={() => props.more()}>
      {t("Show earlier ones", "もっと前を出す")}
    </button>
  </Show>
);

// ---- One thing

export const Single = (props: {
  kind: string;
  sign: string;
  mark?: Mark;
  state?: string;
  title: string;
  /** What one wants to know first, in the line below its name. */
  under?: JSX.Element;
  bar?: JSX.Element;
  /** What nobody needs to read to understand it or to act. It comes last. */
  record?: JSX.Element;
  children: JSX.Element;
}) => {
  createEffect(
    () => props.title,
    (title) => {
      setOpened(title);
      return () => setOpened("");
    },
  );
  return (
    <article class="single">
      <header>
        <p class="kind">
          <Sign name={props.sign} />
          <span>{props.kind}</span>
        </p>
        <h1 class="title">{props.title}</h1>
        <p class="under">
          <Show when={props.mark}>
            {(mark) => <State mark={mark()} words={props.state} />}
          </Show>
          {props.under}
        </p>
      </header>
      <div class="single-body">{props.children}</div>
      <div class="bar">{props.bar}</div>
      <div class="single-body full-record">{props.record}</div>
    </article>
  );
};

export const Part = (props: { name: string; children: JSX.Element }) => (
  <section class="part">
    <h3>{props.name}</h3>
    {props.children}
  </section>
);

export const Facts = (props: { of: [name: string, what: JSX.Element][] }) => {
  const said = () => props.of.filter(([, what]) => what);
  return (
    <Show when={said().length}>
      <dl class="facts">
        <For each={said()}>
          {([name, what]) => (
            <>
              <dt>{name}</dt>
              <dd>{typeof what === "string" ? <Words of={what} /> : what}</dd>
            </>
          )}
        </For>
      </dl>
    </Show>
  );
};
