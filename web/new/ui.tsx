import { For } from "solid-js";
import { paths } from "./icons.ts";

export const Icon = (props: { name: string }) => (
  <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">
    <For each={paths[props.name] ?? []}>{(d) => <path d={d} />}</For>
  </svg>
);
