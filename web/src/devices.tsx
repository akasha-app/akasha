import { createSignal, For, Match, Show, Switch } from "solid-js";
import { Confirm } from "./dialog.tsx";
import { t, time } from "./language.ts";
import { CodeForm } from "./login.tsx";
import { created, signed } from "./passkey.ts";
import {
  ask,
  createReading,
  lookAgain,
  Refusal,
  refused,
  send,
  submit,
} from "./server.ts";
import { Detail, Fold, Icon, Part, Told } from "./ui.tsx";

interface Passkey {
  id: string;
  /** The address it belongs to. */
  host: string;
  created: string;
}

interface Devices {
  /** The address the page was opened at. */
  here: string;
  /** Whether one of the passkeys belongs to it. */
  is_known: boolean;
  /** Whether a code was typed that lets one more in. */
  is_invited: boolean;
  passkeys: Passkey[];
}

interface Invited {
  code: string;
  minutes: number;
  /** Where the page is published, where that is not here. */
  link: string | null;
}

// To the minute, since several can be registered for one address.
const since = ({ created }: Passkey) =>
  t(`registered ${time(created)}`, `${time(created)} に登録`);

export function DevicesPage() {
  const reading = createReading<Devices>({ path: () => "/api/devices" });
  return (
    <section class="detail">
      <a class="back" href="/settings">
        <Icon name="back" />
        {t("Settings", "設定")}
      </a>
      <Told from={reading}>{(told) => <DevicesView told={told()} />}</Told>
    </section>
  );
}

function DevicesView(props: { told: Devices }) {
  const isReady = () => props.told.is_known;
  return (
    <Detail
      kind={t("Settings", "設定")}
      mark={isReady() ? "ok" : "off"}
      state={
        isReady()
          ? t("Registered here", "登録済み")
          : t("None registered here", "まだ登録がない")
      }
      title={t("Devices and passkeys", "端末とパスキー")}
    >
      <p class="lead">
        {t(
          "A passkey is how Akasha knows that it is you, by your finger, your face or a number. It is asked for where something may pass without a question from now on.",
          "パスキーは、あなた本人だと確かめるものです。指紋や顔、暗証番号を使います。聞かずに通す決めごとを作るときなどに使います。",
        )}
      </p>
      <Passkeys told={props.told} />
      <Add told={props.told} />
      <Part name={t("Log out", "ログアウト")}>
        <div class="inline">
          <button type="button" onClick={() => void leave("this")}>
            {t("This browser", "このブラウザーだけ")}
          </button>
          <button type="button" onClick={() => void leave("all")}>
            {t("Everywhere", "すべての端末")}
          </button>
        </div>
      </Part>
    </Detail>
  );
}

const leave = (what: "this" | "all") =>
  send("/leave", { do: what }, t("Logged out", "ログアウトしました"));

function Passkeys(props: { told: Devices }) {
  const [asked, setAsked] = createSignal<Passkey>();
  const remove = async (signal: AbortSignal) => {
    const key = asked();
    if (!key) return;
    const answer = await signed(`/passkey/remove ${key.id}`, signal);
    await send(
      "/passkey/remove",
      [["key", key.id], ...answer],
      t("Removed", "外しました"),
    );
    setAsked(undefined);
  };
  return (
    <Part name={t("Registered passkeys", "登録してあるパスキー")}>
      <Show
        when={props.told.passkeys.length}
        fallback={<p>{t("None yet.", "まだありません。")}</p>}
      >
        <ul class="lines">
          <For each={props.told.passkeys}>
            {(key) => (
              <li>
                <p>
                  <strong>{key.host}</strong>
                  <span class="hint">
                    {since(key)}
                    <Show when={key.host === props.told.here}>
                      {t(", this address", "。いま開いているアドレス")}
                    </Show>
                  </span>
                </p>
                <Show when={props.told.is_known}>
                  <button type="button" onClick={() => setAsked(key)}>
                    {t("Remove…", "外す…")}
                  </button>
                </Show>
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Confirm
        open={!!asked()}
        close={() => setAsked(undefined)}
        title={t("Remove this passkey", "このパスキーを外す")}
        passkey={props.told.is_known}
        go={t("Remove", "外す")}
        act={remove}
      >
        <ul class="made">
          <li>
            <strong>{asked()?.host}</strong>
            <span>{asked() && since(asked() as Passkey)}</span>
          </li>
        </ul>
        <p>
          {props.told.passkeys.length === 1
            ? t(
                "It is the last one. Without it you log in with a code from the computer.",
                "最後の1つです。外すと、次からはパソコンで出すコードで入ります。",
              )
            : t(
                "It can confirm nothing and open nothing any more.",
                "このパスキーでは、ログインも確認もできなくなります。",
              )}
        </p>
      </Confirm>
    </Part>
  );
}

function Add(props: { told: Devices }) {
  const [isBusy, setBusy] = createSignal(false);
  const [failed, setFailed] = createSignal("");
  const [wrong, setWrong] = createSignal("");
  const [isAsking, setAsking] = createSignal(false);
  const [invited, setInvited] = createSignal<Invited>();
  /** Nobody has to allow the first one, nor one a code was typed for. */
  const isFree = () => !props.told.passkeys.length || props.told.is_invited;

  const register = async () => {
    setBusy(true);
    setFailed("");
    try {
      // First, so that no passkey is made that cannot be registered.
      const by = isFree()
        ? []
        : await signed("/passkey/register", new AbortController().signal);
      const asked = await ask<{ challenge: string }>(
        "/passkey/challenge",
        new URLSearchParams(),
      );
      const made = await created(asked.challenge);
      if (made)
        await send(
          "/passkey/register",
          [
            ...made,
            ...by.map(([name, value]): [string, string] => [
              `by_${name}`,
              value,
            ]),
          ],
          t("Registered", "登録しました"),
        );
      else
        setFailed(
          t(
            "The browser made no passkey. Nothing was registered.",
            "ブラウザーがパスキーを作りませんでした。何も登録していません。",
          ),
        );
    } catch (error) {
      setFailed(error instanceof Error ? error.message : String(error));
    }
    setBusy(false);
  };
  const invite = async (signal: AbortSignal) => {
    const answer = await signed("/passkey/invite ", signal);
    setInvited(await submit<Invited>("/passkey/invite", answer));
    setAsking(false);
  };
  const claim = async (code: string) => {
    setBusy(true);
    setWrong("");
    try {
      await submit("/passkey/claim", { code });
      lookAgain();
    } catch (error) {
      const isWrong = error instanceof Refusal && error.status === 403;
      setWrong(
        isWrong
          ? t(
              "That code is wrong or over. Get a new one.",
              "コードが違うか、期限が切れています。もう一度出してください。",
            )
          : error instanceof Refusal
            ? refused(error)
            : t("Akasha does not answer.", "Akasha から返事がありません。"),
      );
    }
    setBusy(false);
  };

  const Register = (button: { words: string; first?: boolean }) => (
    <>
      <button
        type="button"
        class={{ go: !!button.first }}
        disabled={isBusy()}
        onClick={() => void register()}
      >
        <Icon name="key" />
        {button.words}
      </button>
      <Show when={failed()}>
        <p class="bad" role="alert">
          {failed()}
        </p>
      </Show>
    </>
  );
  const Claim = () => (
    <CodeForm
      label={t("Code from the other device", "別の端末で出したコード")}
      go={t("Go on", "入れる")}
      isBusy={isBusy()}
      failed={wrong() || undefined}
      enter={(code) => void claim(code)}
    />
  );
  return (
    <Part name={t("Add a device", "端末を足す")}>
      <Switch>
        <Match when={isFree()}>
          <Show when={props.told.is_invited}>
            <p>
              {t(
                "Your code lets one device in, for a few minutes.",
                "コードが通りました。数分のうちに、この端末を登録してください。",
              )}
            </p>
          </Show>
          <Register
            first
            words={t("Register this device", "この端末を登録する")}
          />
        </Match>
        <Match when={props.told.is_known}>
          <div class="inline">
            <button type="button" onClick={() => setAsking(true)}>
              {t("A code for another device…", "別の端末のためのコード…")}
            </button>
          </div>
          <Show when={invited()}>{(given) => <Given invited={given()} />}</Show>
          <Fold
            name={t(
              "This device is not registered yet",
              "いま見ている端末を、まだ登録していないとき",
            )}
          >
            <p class="hint">
              {t(
                "A registered passkey has to confirm it first. Where none is at hand, type a code from a device that has one.",
                "先に、登録済みのパスキーで確かめます。手元にないときは、登録済みの端末で出したコードを入れてください。",
              )}
            </p>
            <Register words={t("Register this device", "この端末を登録する")} />
            <Claim />
          </Fold>
        </Match>
        <Match when={true}>
          <p>
            {t(
              `The passkeys belong to ${props.told.passkeys[0]?.host}. To use one here as well, open this page there, get a code for another device, and type it here.`,
              `登録は ${props.told.passkeys[0]?.host} のものです。ここでも使うには、そちらでこのページを開いて「別の端末のためのコード」を出し、ここに入れてください。`,
            )}
          </p>
          <Claim />
        </Match>
      </Switch>
      <Confirm
        open={isAsking()}
        close={() => setAsking(false)}
        title={t("A code for another device", "別の端末のためのコード")}
        passkey={props.told.is_known}
        go={t("Get a code", "コードを出す")}
        act={invite}
      >
        <p>
          {t(
            "Whoever types the code gets in as you and can register one device.",
            "コードを入れた人は、あなたとしてここに入れて、端末を1つ登録できます。",
          )}
        </p>
      </Confirm>
    </Part>
  );
}

const Given = (props: { invited: Invited }) => (
  <div class="given" role="status">
    <strong class="code">{props.invited.code}</strong>
    <p>
      {t(
        `Open Akasha on the other device and type it there. It is good once, for ${props.invited.minutes} minutes.`,
        `別の端末で Akasha を開き、このコードを入れてください。${props.invited.minutes}分以内に、1回だけ使えます。`,
      )}
    </p>
    <Show when={props.invited.link}>
      {(link) => (
        <p class="hint">
          {t("The other device opens", "別の端末で開くアドレス：")}{" "}
          <code>{link()}</code>
        </p>
      )}
    </Show>
  </div>
);
