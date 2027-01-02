import { For, Show } from "solid-js";
import { t } from "../src/language.ts";
import { fieldName, serviceName } from "../src/offers.ts";
import { onPage } from "../src/server.ts";
import { Icon } from "./ui.tsx";

/** What the server told with this very page, and nowhere else. */
interface OnlyHere {
  /** Where the keys go, and which. */
  keys?: { post_to: string; fields: string[]; service: string; name: string };
  failed?: { status: number; error: string };
}

export const onlyHere: OnlyHere = JSON.parse(onPage("told") || "{}");

// Each way out of these pages loads the next one anew: what they were told
// holds for them alone, and so does the leave to lead to another site.

/** The keys go from here to Gate. Nothing else of Akasha is on the page, and
 * nothing of it reads what is typed. */
export const KeysPage = (props: { keys: NonNullable<OnlyHere["keys"]> }) => {
  const { post_to, fields, service, name } = props.keys;
  return (
    <main class="alone">
      <form class="sheet" method="post" action={post_to}>
        <p class="crumb">
          <span class="state off">
            <Icon name="lock" />
            {name}
          </span>
        </p>
        <Show
          when={fields.length}
          fallback={
            <>
              <h1>
                {t(
                  `Sign in at ${serviceName(service)}`,
                  `${serviceName(service)} にログインする`,
                )}
              </h1>
              <p>
                {t(
                  "You are led to the service. Allow it there, and you come back here.",
                  "サービスの画面に進みます。許可すると、ここに戻ります。",
                )}
              </p>
            </>
          }
        >
          <h1>
            {t(
              `The keys for ${serviceName(service)}`,
              `${serviceName(service)} の鍵を渡す`,
            )}
          </h1>
          <p>
            {t(
              "What you type goes to Gate alone. Nothing else in Akasha gets to see it.",
              "ここに貼ったものは、Gate にだけ届きます。Akasha のほかの部分にも、秘書にも見えません。",
            )}
          </p>
          <For each={fields}>
            {(field, at) => (
              <div class="field">
                <label for={`key-${at()}`}>{fieldName(field)}</label>
                <input
                  type="password"
                  id={`key-${at()}`}
                  name={field}
                  autocomplete="off"
                  required
                />
              </div>
            )}
          </For>
        </Show>
        <div class="modal-bar">
          <button type="submit" class="go">
            {fields.length
              ? t("Hand over", "Gate に渡す")
              : t("Go there", "進む")}
          </button>
          <a class="button" href="/accounts" target="_self">
            {t("Leave it", "やめる")}
          </a>
        </div>
        <p class="hint">
          {t(
            "This page holds once and for 15 minutes.",
            "この画面は1回だけ、15分の間使えます。",
          )}
        </p>
      </form>
    </main>
  );
};

export const FailedPage = (props: {
  failed: NonNullable<OnlyHere["failed"]>;
}) => (
  <main class="alone">
    <div class="sheet">
      <h1>
        {props.failed.status === 404
          ? t("There is no such page", "この画面はありません")
          : t("That did not work", "うまくいきませんでした")}
      </h1>
      <Show when={props.failed.status !== 404}>
        <p>
          {props.failed.status === 403
            ? t(
                props.failed.error,
                "本人だと確かめられなかったか、この画面が古くなっていました。もう一度やり直してください。",
              )
            : props.failed.error}
        </p>
      </Show>
      <a class="button" href="/" target="_self">
        {t("To the report", "「報告」へ")}
      </a>
    </div>
  </main>
);
