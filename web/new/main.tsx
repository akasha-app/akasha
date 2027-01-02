import "./app.css";
import { render } from "@solidjs/web";
import { Show } from "solid-js";
import { spoken, t } from "../src/language.ts";
import { look, wear } from "../src/look.ts";
import type { OneItem, OneRun, OneTask } from "../src/records.ts";
import { one, page } from "../src/route.ts";
import { createReading } from "../src/server.ts";
import { Prose } from "./prose.tsx";
import { Transcript } from "./transcript.tsx";

/** The one text of the address, where there is a page for none yet. */
function Text() {
  const reading = createReading<OneItem | OneTask>({
    path: () =>
      one() && ["inbox", "tasks"].includes(page())
        ? `/api/${page()}/${encodeURIComponent(one() ?? "")}`
        : undefined,
  });
  const text = () => {
    const told = reading.told();
    if (!told) return;
    return "report" in told ? told.report : "html" in told ? told : undefined;
  };
  return (
    <Show
      when={text()}
      fallback={
        <p>
          {t("This page is not there yet.", "このページはまだありません。")}
        </p>
      }
    >
      {(it) => <Prose text={it().text} html={it().html} />}
    </Show>
  );
}

/** The run of the address, as above. */
function Run() {
  const reading = createReading<OneRun>({
    path: () => `/api/journal/${encodeURIComponent(one() ?? "")}`,
  });
  return (
    <Show when={reading.told()}>
      {(of) => (
        <div ref={(box) => box.style.setProperty("height", "75vh")}>
          <Transcript run={of().run.run} entries={of().entries} foot="" />
        </div>
      )}
    </Show>
  );
}

document.documentElement.lang = spoken();
wear(look());
const place = document.getElementById("app");
if (place)
  render(
    () => (
      <main>
        <Show when={page() === "journal" && one()} fallback={<Text />}>
          <Run />
        </Show>
      </main>
    ),
    place,
  );
