import { createMemo, createSignal, Show } from "solid-js";
import { Modal } from "../src/dialog.tsx";
import { t } from "../src/language.ts";
import { look } from "../src/look.ts";
import type { Entry } from "../src/records.ts";
import { Caution } from "./caution.tsx";
import type { ChatShows } from "./frame/protocol.ts";
import { Frame } from "./frame.tsx";
import { type Found, inspect } from "./hidden.ts";
import { openOut, Views } from "./prose.tsx";

/** What is out of sight in all a run says, and the first entry to lead to. */
function inspectRun(entries: Entry[]): Found & { entry?: number } {
  const all = entries.flatMap(({ n, body, html }) => {
    // All but what was said is shown as it is, and keeps only letters back.
    const text =
      typeof body.text === "string" ? body.text : JSON.stringify(body);
    return inspect(text, html, true).hidden.map((one) => ({ ...one, n }));
  });
  const first = all.find(({ doubt }) => doubt) ?? all[0];
  return {
    hidden: all,
    level: first && (first.doubt ? "strong" : "quiet"),
    entry: first?.n,
  };
}

/** What an agent was given, did and said. */
export function Transcript(props: {
  run: number;
  entries: Entry[];
  foot: string;
  height?: (height: number) => void;
  /** Whether it is only glanced at, and read elsewhere. */
  isGlance?: boolean;
}) {
  const [to, setTo] = createSignal("");
  const [isRaw, setRaw] = createSignal(false);
  const [seeks, setSeeks] = createSignal(0);
  const found = createMemo(() => inspectRun(props.entries));
  const shows = createMemo(
    (): ChatShows => ({
      show: "run",
      look: look(),
      run: props.run,
      entries: props.entries,
      isRaw: isRaw(),
      seeks: seeks(),
      sought: found().entry,
      foot: props.foot,
    }),
  );
  return (
    <>
      <Show when={!props.isGlance}>
        <Views raw={isRaw()} turn={setRaw} />
      </Show>
      <Show when={!props.isGlance || found().level === "strong"}>
        <Caution
          of={found()}
          isRaw={false}
          look={() => {
            setRaw(true);
            setSeeks((many) => many + 1);
          }}
        />
      </Show>
      <Frame
        name="chat"
        title={t("What the run did", "実行の中身")}
        shows={shows()}
        height={props.height}
        open={setTo}
      />
      <Modal
        open={!!to()}
        close={() => setTo("")}
        title={t("Open this address?", "このアドレスを開きますか")}
      >
        <p class="whole-address">
          <code>{to()}</code>
        </p>
        <p class="hint">
          {t(
            "It was written in the run, by the AI or by somebody it read.",
            "実行の中に書かれていたものです。AI か、AI が読んだ相手が書きました。",
          )}
        </p>
        <div class="modal-bar">
          <button
            type="button"
            class="go"
            onClick={() => {
              openOut(to());
              setTo("");
            }}
          >
            {t("Open", "開く")}
          </button>
          <button type="button" onClick={() => setTo("")}>
            {t("Back", "戻る")}
          </button>
        </div>
      </Modal>
    </>
  );
}
