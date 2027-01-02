import { createSignal, Show } from "solid-js";
import { type Account, type Accounts, standing } from "../src/accounts.ts";
import { Confirm } from "../src/dialog.tsx";
import { t } from "../src/language.ts";
import { serviceName, stepsAgain } from "../src/offers.ts";
import { signed } from "../src/passkey.ts";
import { leave, send } from "../src/server.ts";
import { Elsewhere, Steps } from "./elsewhere.tsx";
import { Facts, Single } from "./index.tsx";
import { go } from "./route.ts";
import { Targets, Tools } from "./tools.tsx";
import { Fold, Warn, Words } from "./ui.tsx";

type Act = "sign-in" | "rekey" | "disconnect";

export function AccountView(props: {
  account: Account;
  told: Accounts;
  isNew: boolean;
}) {
  const [act, setAct] = createSignal<Act>();
  const state = () => standing(props.account);
  const canChange = () => !props.told.elsewhere;
  const sign = async (path: string, signal: AbortSignal) => {
    const { id } = props.account;
    const answer = await signed(`${path} ${id}`, signal);
    return [["account", id], ...answer] as [string, string][];
  };
  /** The page for the keys takes the place of this one. */
  const toKeys = (path: string) => async (signal: AbortSignal) =>
    leave(path, await sign(path, signal));
  const disconnect = async (signal: AbortSignal) => {
    const path = "/accounts/disconnect";
    const isDone = await send(
      path,
      await sign(path, signal),
      t("Disconnected", "接続をやめました"),
    );
    setAct(undefined);
    if (isDone) go("/accounts");
  };
  const again = () => stepsAgain(props.account.service, props.told.site);
  return (
    <Single
      sign="services"
      kind={serviceName(props.account.service)}
      mark={state().mark}
      state={state().words}
      title={props.account.name}
      under={
        <>
          <Show when={props.account.signed_in.person}>
            {(person) => <span>{person()}</span>}
          </Show>
          <Show when={!props.account.tells_news}>
            <span>
              {t("Nothing arrives from it", "ここからは何も届かない")}
            </span>
          </Show>
        </>
      }
      bar={
        canChange() && (
          <>
            <Show
              when={
                !props.account.signed_out && props.account.can_sign_in_again
              }
            >
              <button type="button" onClick={() => setAct("sign-in")}>
                {t("Sign in again…", "もう一度ログイン…")}
              </button>
            </Show>
            <Show when={props.account.takes_keys}>
              <button type="button" onClick={() => setAct("rekey")}>
                {t("Give it new keys…", "鍵を入れ替える…")}
              </button>
            </Show>
            <button
              type="button"
              class="stop"
              onClick={() => setAct("disconnect")}
            >
              {t("Disconnect…", "接続をやめる…")}
            </button>
          </>
        )
      }
      record={
        <Fold name={t("Full record", "くわしい記録")}>
          <Facts
            of={[
              [
                t("Workspace", "ワークスペース"),
                props.account.signed_in.workspace,
              ],
              [t("App", "アプリ"), props.account.signed_in.app],
              [
                t("Address", "アドレス"),
                props.account.address && <code>{props.account.address}</code>,
              ],
              [
                t("Keys", "鍵"),
                t(
                  "Gate holds them, encrypted. The secretary never sees them.",
                  "Gate が暗号にして持っています。秘書には見えません。",
                ),
              ],
            ]}
          />
        </Fold>
      }
    >
      <Show when={props.isNew}>
        <p class="given" role="status">
          {t(
            "It is connected. Nothing has to be settled now: whatever you leave as it is asks you where it has to.",
            "つながりました。いま何も決めなくても使えます。必要なときに、あなたに聞きます。",
          )}
        </p>
      </Show>
      <Show when={state().more}>
        {(more) => (
          <Warn bad={state().mark === "bad"}>
            <Words of={more()} />
          </Warn>
        )}
      </Show>
      <Show when={canChange() && props.account.signed_out}>
        <p>
          <button type="button" class="go" onClick={() => setAct("sign-in")}>
            {t("Sign in again…", "もう一度ログイン…")}
          </button>
        </p>
      </Show>
      <Elsewhere
        site={props.told.elsewhere}
        path={`/accounts/${props.account.id}`}
      />
      <Show
        when={props.account.tools}
        fallback={
          <p class="hint">
            {t(
              "Its tools cannot be read at the moment.",
              "いまは道具を読めません。",
            )}
          </p>
        }
      >
        {(tools) => (
          <>
            <Tools account={props.account} tools={tools()} told={props.told} />
            <Show when={canChange()}>
              <Targets
                account={props.account}
                tools={tools()}
                told={props.told}
              />
            </Show>
          </>
        )}
      </Show>
      <Confirm
        open={act() === "sign-in"}
        close={() => setAct(undefined)}
        title={t(
          `Sign in to ${props.account.name} again`,
          `${props.account.name} にもう一度ログインする`,
        )}
        passkey={props.told.passkey}
        go={t("Go on", "次へ")}
        act={toKeys("/accounts/sign-in")}
      >
        <Steps of={again()} />
        <p>
          {t(
            "It stays the same account. The next page leads to the service.",
            "アカウントは同じままです。次の画面から、サービスへ進みます。",
          )}
        </p>
      </Confirm>
      <Confirm
        open={act() === "rekey"}
        close={() => setAct(undefined)}
        title={t("Give it new keys", "鍵を入れ替える")}
        passkey={props.told.passkey}
        go={t("Go on", "次へ")}
        act={toKeys("/accounts/rekey")}
      >
        <p>
          {t(
            "You type them on the next page. They go to Gate alone. This is for an account you connected with keys of your own.",
            "次の画面で貼ります。届くのは Gate だけです。自分の鍵でつないだアカウントで使います。",
          )}
        </p>
      </Confirm>
      <Confirm
        open={act() === "disconnect"}
        close={() => setAct(undefined)}
        title={t(
          `Disconnect ${props.account.name}`,
          `${props.account.name} の接続をやめる`,
        )}
        passkey={props.told.passkey}
        go={t("Disconnect", "接続をやめる")}
        act={disconnect}
      >
        <ul class="made">
          <li>
            <strong>{t("What goes", "なくなるもの")}</strong>
            <span>
              {t(
                "Its keys, and what still waits for your answer",
                "Gate が持つ鍵と、まだ返事を待っているもの",
              )}
            </span>
          </li>
          <li>
            <strong>{t("What stays", "残るもの")}</strong>
            <span>
              {t(
                "Your rules that name it. They hold for the next account you connect under this name",
                "このアカウントの決めごと。次に同じ名前でつないだものに効きます",
              )}
            </span>
          </li>
          <li>
            <strong>{t("At the service", "サービスの側")}</strong>
            <span>
              {t(
                "What you allowed there is taken back there",
                "そちらに残る許可は、そちらの設定で消してください",
              )}
            </span>
          </li>
        </ul>
      </Confirm>
    </Single>
  );
}
