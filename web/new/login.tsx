import { createSignal, Show } from "solid-js";
import { t } from "../src/language.ts";
import { signed } from "../src/passkey.ts";
import { ask, createReading, Refusal } from "../src/server.ts";
import { forgetSeen } from "./finder.tsx";
import { Fold, Icon, Words } from "./ui.tsx";

interface Login {
  /** Whether a passkey is registered for this address. */
  passkey: boolean;
  /** Where the person wanted to go. */
  then: string;
}

const noAnswer = () =>
  t("Akasha does not answer.", "Akasha から返事がありません。");

/** What an `akasha web login` or a passkey opens. */
export function LoginPage() {
  forgetSeen();
  // A question of another AI the person was on the way to.
  const asks = new URLSearchParams(location.search).get("asks") ?? "";
  const { told, lost } = createReading<Login>({
    path: () => `/api/login?${new URLSearchParams({ asks })}`,
  });
  const [failed, setFailed] = createSignal<["key" | "code", string]>();
  const why = (at: "key" | "code") =>
    failed()?.[0] === at ? failed()?.[1] : undefined;
  const [isBusy, setBusy] = createSignal(false);

  const enter = async (at: "key" | "code", open: () => Promise<string>) => {
    setBusy(true);
    setFailed(undefined);
    try {
      // Read anew, since the page carries the proof of its login.
      location.assign(await open());
    } catch (error) {
      const words = error instanceof Error ? error.message : noAnswer();
      const isWrong = error instanceof Refusal && error.status === 403;
      setFailed([
        at,
        !isWrong
          ? words
          : at === "key"
            ? t("The passkey was not accepted.", "このパスキーでは入れません。")
            : t(
                "That code is wrong or over. Get a new one.",
                "コードが違うか、期限が切れています。もう一度出してください。",
              ),
      ]);
      setBusy(false);
    }
  };
  const byKey = () =>
    enter("key", async () => {
      const answer = await signed("", new AbortController().signal);
      await ask("/passkey/login", new URLSearchParams(answer));
      return told()?.then ?? "/";
    });
  const byCode = (code: string) =>
    enter("code", async () => {
      const form = new URLSearchParams({ code, asks });
      return (await ask<{ go: string }>("/login", form)).go;
    });

  return (
    <main class="alone">
      <div class="sheet">
        <h1>Akasha</h1>
        <Show when={told() && told()?.then !== "/"}>
          <p>
            {t(
              "Another AI asks to be let in. Log in to answer it.",
              "ほかの AI が、使わせてほしいと言っています。ログインすると答えられます。",
            )}
          </p>
        </Show>
        <Show when={lost()}>
          <p class="bad" role="alert">
            {noAnswer()}
          </p>
        </Show>
        <Show when={told()?.passkey}>
          <button
            type="button"
            class="go wide"
            disabled={isBusy()}
            onClick={() => void byKey()}
          >
            <Icon name="key" />
            {t("Open with a passkey", "パスキーで入る")}
          </button>
          <Show when={why("key")}>
            <p class="bad" role="alert">
              {why("key")}
            </p>
          </Show>
        </Show>
        <CodeForm
          label={t("Open with a code", "コードで入る")}
          go={t("Open", "入る")}
          isBusy={isBusy()}
          failed={why("code")}
          enter={(code) => void byCode(code)}
        />
        <p class="hint">
          <Words
            of={t(
              "`akasha web login` on the computer Akasha runs on prints a code. A device that is registered can give you one as well.",
              "コードは、Akasha が動いているパソコンで `akasha web login` と打つと出ます。登録済みの端末からも出せます。",
            )}
          />
        </p>
        <Fold name={t("Every passkey is lost", "パスキーをすべてなくしたとき")}>
          <p class="hint">
            <Words
              of={t(
                "`akasha web login --forget-passkeys` removes them all and prints a code. The report then tells that it happened.",
                "`akasha web login --forget-passkeys` と打つと、登録をすべて消してコードを出します。消したことは「報告」に出ます。",
              )}
            />
          </p>
        </Fold>
      </div>
    </main>
  );
}

export function CodeForm(props: {
  label: string;
  go: string;
  isBusy: boolean;
  failed: string | undefined;
  enter: (code: string) => void;
}) {
  const [code, setCode] = createSignal("");
  return (
    <form
      class="field"
      onSubmit={(event) => {
        event.preventDefault();
        if (code().trim()) props.enter(code());
      }}
    >
      <label for="code">{props.label}</label>
      <div class="inline">
        <input
          type="text"
          id="code"
          class="mono"
          autocomplete="one-time-code"
          autocapitalize="characters"
          spellcheck={false}
          aria-invalid={props.failed ? "true" : undefined}
          onInput={(event) => setCode(event.currentTarget.value)}
        />
        <button type="submit" disabled={props.isBusy}>
          {props.go}
        </button>
      </div>
      <Show when={props.failed}>
        <p class="bad" role="alert">
          {props.failed}
        </p>
      </Show>
    </form>
  );
}
