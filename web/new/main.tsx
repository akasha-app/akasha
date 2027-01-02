import "./app.css";
import { render } from "@solidjs/web";
import { spoken, t } from "../src/language.ts";
import { Frame } from "./frame.tsx";

document.documentElement.lang = spoken();
const place = document.getElementById("app");
if (place)
  render(
    () => (
      <main>
        <Frame
          title={t("The page", "ページ")}
          shows={{
            show: "text",
            text: t(
              "This page is not there yet.",
              "このページはまだありません。",
            ),
          }}
        />
      </main>
    ),
    place,
  );
