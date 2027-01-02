import type { JSX } from "@solidjs/web";
import { For } from "solid-js";
import { paths } from "./icons.ts";

export const Icon = (props: { name: string }) => (
  <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
    <For each={paths[props.name] ?? []}>{(d) => <path d={d} />}</For>
  </svg>
);

/** Tells the kind of a thing before its name is read. */
export const Sign = (props: { name: string }) => (
  <span class="sign">
    <Icon name={props.name} />
  </span>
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
