import type { JSX } from "@solidjs/web";
import { For, Show } from "solid-js";
import { paths } from "./icons.ts";
import { t } from "./language.ts";

export const Icon = (props: { name: string }) => (
  <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
    <For each={paths[props.name] ?? []}>{(d) => <path d={d} />}</For>
  </svg>
);

export type Mark = "you" | "run" | "ok" | "bad" | "later";

const marks: Record<Mark, () => [icon: string, words: string]> = {
  you: () => ["ask", t("Waits for you", "あなたを待っている")],
  run: () => ["play", t("Running", "動いている")],
  ok: () => ["ok", t("Done", "済み")],
  bad: () => ["alert", t("Went wrong", "うまくいかなかった")],
  later: () => ["clock", t("Waits", "待っている")],
};

/** The one way a state looks, in every list and on every page. */
export const State = (props: { mark: Mark }) => (
  <span class={["state", props.mark]}>
    <Icon name={marks[props.mark]()[0]} />
    <span class="hush">{marks[props.mark]()[1]}</span>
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
}) => (
  <li class="row">
    <a href={props.to}>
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

export const Facts = (props: { of: [name: string, what: string][] }) => (
  <dl class="facts">
    <For each={props.of.filter(([, what]) => what)}>
      {([name, what]) => (
        <>
          <dt>{name}</dt>
          <dd>
            <Words of={what} />
          </dd>
        </>
      )}
    </For>
  </dl>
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
