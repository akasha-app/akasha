import type { JSX } from "@solidjs/web";
import { For, Show } from "solid-js";
import { t, time } from "../src/language.ts";
import { type Now, warnings } from "../src/now.ts";
import { clock } from "../src/server.ts";
import { Icon, Words } from "./ui.tsx";

const Trouble = (props: { title: string; children: JSX.Element }) => (
  <div>
    <Icon name="alert" />
    <p>
      <strong>{props.title}</strong>
      {props.children}
    </p>
  </div>
);

/** What does not work as it should, where the person comes to read. */
export const Problems = (props: {
  of: [what: string, more: string, to?: string][];
}) => (
  <Show when={props.of.length}>
    <div class="problems" role="alert">
      <For each={props.of} keyed={([what, more]) => what + more}>
        {(one) => (
          <Trouble title={one()[0]}>
            <Words of={one()[1]} />
            <Show when={one()[2]}>
              {(to) => (
                <>
                  {" "}
                  <a class="goes" href={to()}>
                    {t("See the rules", "決めごとを見る")}
                  </a>
                </>
              )}
            </Show>
          </Trouble>
        )}
      </For>
    </div>
  </Show>
);

/** That Akasha or a helper of it cannot work, above every page. */
export const Unable = (props: { now?: Now; lost: boolean }) => (
  <div class="problems" role="alert">
    <Show when={props.lost && props.now}>
      <Trouble
        title={t("Akasha does not answer", "Akasha から返事がありません")}
      >
        {t(
          `What you see is from ${time(clock().toISOString())}.`,
          `表示は ${time(clock().toISOString())} のものです。`,
        )}
      </Trouble>
    </Show>
    <Show when={!props.lost && props.now && !props.now.serving}>
      <Trouble title={t("Akasha does not run", "Akasha が動いていません")}>
        <Words
          of={t(
            "Nothing starts until `akasha serve` does.",
            "`akasha serve` で始めるまで、何も進みません。",
          )}
        />
      </Trouble>
    </Show>
    <For
      each={props.now?.serving && !props.lost ? warnings(props.now) : []}
      keyed={(one) => one.title}
    >
      {(one) => (
        <Trouble title={one().title}>
          <Words of={one().why + t(" ", "") + one().what} />
        </Trouble>
      )}
    </For>
  </div>
);
