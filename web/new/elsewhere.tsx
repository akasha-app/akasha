import { For, Show } from "solid-js";
import { t } from "../src/language.ts";
import type { Step } from "../src/offers.ts";
import { Icon, Warn, Words } from "./ui.tsx";

/** Gate takes a form at the address of the page alone. */
export const Elsewhere = (props: { site: string | null; path: string }) => (
  <Show when={props.site}>
    {(site) => (
      <Warn>
        {t(
          "Accounts are connected and changed at ",
          "サービスの設定は、こちらで開いたときだけ変えられます：",
        )}
        <a
          class="goes"
          href={`${site()}${props.path}`}
        >{`${site()}${props.path}`}</a>
      </Warn>
    )}
  </Show>
);

/** What the person has to do at the service. */
export const Steps = (props: { of: Step[] }) => (
  <ol class="how-to">
    <For each={props.of}>
      {(step) => (
        <li>
          <p>
            <Words of={step.words} />
          </p>
          <Show when={step.link}>
            {(link) => (
              <a
                class="out"
                href={link().to}
                target="_blank"
                rel="noopener noreferrer"
              >
                <Icon name="external" />
                {link().name}
              </a>
            )}
          </Show>
        </li>
      )}
    </For>
  </ol>
);
