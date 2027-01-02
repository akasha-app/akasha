import "./reader.css";
import { begin, listen, say } from "./outside.ts";
import type { ReaderShows } from "./protocol.ts";

const place = document.getElementById("text") as HTMLElement;

const measure = () =>
  say({
    says: "height",
    height: Math.ceil(place.getBoundingClientRect().height),
  });

new ResizeObserver(measure).observe(place);
begin();
listen<ReaderShows>(({ text }) => {
  place.textContent = text;
});
