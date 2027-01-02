import * as Popover from "@kobalte/core/popover";
import { createSignal, For } from "solid-js";
import { t } from "../src/language.ts";
import type { Heading } from "./archive.ts";
import { Icon } from "./ui.tsx";

/** The headings of a text, over it, so that it stays where it is. */
export const Headings = (props: {
  of: Heading[];
  choose: (one: Heading) => void;
}) => {
  const [isOpen, setOpen] = createSignal(false);
  let chosen: Heading | undefined;
  /** The list hands the focus back to its button last of all, which would take
   * it from the heading. */
  const closed = () => {
    const one = chosen;
    chosen = undefined;
    if (one) queueMicrotask(() => props.choose(one));
  };
  const highest = () => Math.min(...props.of.map(({ level }) => level));
  return (
    <Popover.Root
      open={isOpen()}
      onOpenChange={setOpen}
      placement="bottom-end"
      overflowPadding={16}
      // A press on the frame of the text is not heard out here, and would
      // leave the list open.
      modal
      preventScroll={false}
    >
      <Popover.Trigger class="to-headings">
        {t("Headings", "見出し")}
        <Icon name="right" />
      </Popover.Trigger>
      <Popover.Portal mount={document.getElementById("app") ?? undefined}>
        <Popover.Content
          class="headings"
          aria-label={t("Headings", "見出し")}
          onCloseAutoFocus={closed}
        >
          <ol>
            <For each={props.of} keyed={false}>
              {(one) => (
                <li class={{ deep: one().level > highest() }}>
                  <button
                    type="button"
                    onClick={() => {
                      chosen = one();
                      setOpen(false);
                    }}
                  >
                    {one().words}
                  </button>
                </li>
              )}
            </For>
          </ol>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
};
