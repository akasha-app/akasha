import {
  createMemo,
  createSignal,
  createStore,
  For,
  Match,
  Show,
  Switch,
} from "solid-js";
import { Modal } from "./dialog.tsx";
import { type Erased, type Found, groupIds, part } from "./erase.ts";
import { t } from "./language.ts";
import { lookAgain, submit, why } from "./server.ts";
import { Check, Detail, Part, Warn } from "./ui.tsx";

const reasons: Record<string, () => string> = {
  not_installed: () => t("It is not installed.", "入っていません。"),
  unsupported: () =>
    t("It is too old to erase anything.", "古い版なので、消せません。"),
};

/** What is left in spite of it, which the person has to see to. */
const Left = (props: { of: Omit<Found, "items"> }) => (
  <>
    <Show when={props.of.unreached}>
      {(unreached) => (
        <Warn bad>
          {t(
            "Not reached. What they hold stays there: ",
            "ここは調べられず、残っているかもしれません：",
          )}
          {Object.entries(unreached())
            .map(
              ([name, code]) =>
                `${name} (${reasons[code]?.() ?? code.replaceAll("_", " ")})`,
            )
            .join(t(", ", "、"))}
        </Warn>
      )}
    </Show>
    <Show when={props.of.still_in?.length}>
      <Part
        name={t("What still says it", "まだ書いてあるところ（手で直します）")}
      >
        <p class="hint">
          {t(
            "Change it there first, or it can arrive again.",
            "先にそちらを直してください。直さないと、また届くことがあります。",
          )}
        </p>
        <ul class="made">
          <For each={props.of.still_in}>{(where) => <li>{where}</li>}</For>
        </ul>
      </Part>
    </Show>
  </>
);

const Names = (props: { ids: string[] }) => (
  <ul class="made">
    <For each={groupIds(props.ids)}>
      {({ kind, ids }) => (
        <li>
          <strong>{kind}</strong>
          <span>{ids.map((id) => part(id).name).join(t(", ", "、"))}</span>
        </li>
      )}
    </For>
  </ul>
);

export function EraseView() {
  const [text, setText] = createSignal("");
  const [found, setFound] = createSignal<Found>();
  const [erased, setErased] = createSignal<Erased>();
  const [left, setLeft] = createStore<Record<string, boolean>>({});
  const [isBusy, setBusy] = createSignal(false);
  const [isSure, setSure] = createSignal(false);
  const [failed, setFailed] = createSignal("");
  const ids = createMemo(() => found()?.items.map(({ id }) => id) ?? []);
  const marked = () => ids().filter((id) => !left[id]);

  const act = async <T,>(
    fields: [string, string][],
    heard: (said: T) => void,
  ) => {
    setBusy(true);
    setFailed("");
    try {
      // Each memory and document is asked for apart. Given up on, the erasing
      // would go on and nobody would read what came of it.
      heard(await submit<T>("/erase", fields, null));
    } catch (error) {
      setFailed(why(error));
    }
    setSure(false);
    setBusy(false);
  };
  const find = () =>
    act<Found>(
      [
        ["do", "find"],
        ["text", text()],
      ],
      (said) => {
        setLeft((all) => {
          for (const id of Object.keys(all)) delete all[id];
        });
        setFound(said);
      },
    );
  const remove = () =>
    act<Erased>(
      [["do", "remove"], ...marked().map((id): [string, string] => ["id", id])],
      (said) => {
        setErased(said);
        lookAgain();
      },
    );
  const anew = () => {
    setErased(undefined);
    setFound(undefined);
  };
  return (
    <Detail
      kind={t("Settings", "設定")}
      mark={erased() ? "ok" : "off"}
      state={
        erased()
          ? t("Removed", "消した")
          : found()
            ? t(`${ids().length} found`, `${ids().length}件見つかった`)
            : t("Nothing removed yet", "まだ何も消していない")
      }
      title={t("Erase", "残った言葉を消す")}
      bar={
        <Switch>
          <Match when={erased()}>
            <button type="button" onClick={anew}>
              {t("Look for something else", "続けて探す")}
            </button>
          </Match>
          <Match when={found()}>
            <button
              type="button"
              class="danger"
              disabled={!marked().length || isBusy()}
              onClick={() => setSure(true)}
            >
              {t(
                `Remove ${marked().length} for good…`,
                `選んだ${marked().length}件を消す…`,
              )}
            </button>
            <button type="button" disabled={isBusy()} onClick={anew}>
              {t("Look again", "探し直す")}
            </button>
          </Match>
        </Switch>
      }
    >
      <Switch>
        <Match when={erased()}>
          {(said) => (
            <>
              <Show when={said().erased.length}>
                <Part name={t("Removed", "消したもの")}>
                  <Names ids={said().erased} />
                </Part>
              </Show>
              <Show when={said().under_way?.length}>
                <Part name={t("Still needed", "まだ消せないもの")}>
                  <p class="hint">
                    {t(
                      "A call under way needs them. Remove them once it is over.",
                      "送る途中のものが使っています。終わってから、もう一度消してください。",
                    )}
                  </p>
                  <Names ids={said().under_way ?? []} />
                </Part>
              </Show>
              <Show when={said().unknown.length}>
                <Part name={t("Not found", "見つからなかったもの")}>
                  <Names ids={said().unknown} />
                </Part>
              </Show>
              <Left of={said()} />
              <p class="hint">
                {t(
                  "It does not reach the place it came from, such as Slack, nor backups, nor what was handed to the company of a model.",
                  "もとの場所（Slack など）、バックアップ、AI の会社に渡った分は消えません。",
                )}
              </p>
            </>
          )}
        </Match>
        <Match when={found()}>
          {(said) => (
            <>
              <p class="lead">
                {ids().length
                  ? t(
                      "These hold it. What they say is not repeated here.",
                      "この言葉が残っているところです。中身はここには出しません。",
                    )
                  : t("Nothing holds it.", "どこにも残っていません。")}
              </p>
              <For each={groupIds(ids())}>
                {({ kind, ids }) => (
                  <Part name={kind}>
                    <ul class="lines">
                      <For each={ids}>
                        {(id) => (
                          <li>
                            <Check
                              on={!left[id]}
                              set={(on) =>
                                setLeft((all) => {
                                  all[id] = !on;
                                })
                              }
                            >
                              {kind} {part(id).name}
                            </Check>
                            <Show when={part(id).page}>
                              {(page) => (
                                <a
                                  class="link"
                                  target="_blank"
                                  rel="noopener"
                                  href={`/${page()}/${part(id).name}`}
                                >
                                  {t("See it", "中を見る")}
                                </a>
                              )}
                            </Show>
                          </li>
                        )}
                      </For>
                    </ul>
                  </Part>
                )}
              </For>
              <Left of={said()} />
            </>
          )}
        </Match>
        <Match when={true}>
          <p class="lead">
            {t(
              "This finds a text that must not be kept in all that Akasha, Cortex, Archive and Gate hold, and removes it for good.",
              "残しておきたくない言葉を、Akasha と Cortex、Archive、Gate の記録から探して、まとめて消します。",
            )}
          </p>
          <form
            class="field"
            onSubmit={(event) => {
              event.preventDefault();
              void find();
            }}
          >
            <label for="erase">{t("Text to find", "消したい言葉")}</label>
            <div class="inline">
              <input
                id="erase"
                type="text"
                autocomplete="off"
                value={text()}
                onInput={(event) => setText(event.currentTarget.value)}
              />
              <button type="submit" class="go" disabled={!text() || isBusy()}>
                {isBusy() ? t("Looking…", "探しています…") : t("Find", "探す")}
              </button>
            </div>
          </form>
        </Match>
      </Switch>
      <Show when={failed()}>
        <p class="bad" role="alert">
          {failed()}
        </p>
      </Show>
      <Modal
        open={isSure()}
        close={() => setSure(false)}
        title={t("Remove for good", "消す")}
      >
        <Names ids={marked()} />
        <p>
          {t(
            "It cannot be undone. An action that waits for you and holds it does not happen.",
            "元に戻せません。確認を待っている操作にこの言葉があると、その操作は行いません。",
          )}
        </p>
        <div class="modal-bar">
          <button
            type="button"
            class="danger"
            disabled={isBusy()}
            onClick={() => void remove()}
          >
            {isBusy() ? t("Removing…", "消しています…") : t("Remove", "消す")}
          </button>
          <button
            type="button"
            disabled={isBusy()}
            onClick={() => setSure(false)}
          >
            {t("Back", "戻る")}
          </button>
        </div>
      </Modal>
    </Detail>
  );
}
