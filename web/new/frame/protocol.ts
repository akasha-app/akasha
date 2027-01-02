import type { Look } from "../../src/look.ts";
import type { Entry } from "../../src/records.ts";
import type { Lead } from "../archive.ts";

// What a page and the frames in it say to one another. A frame has an origin
// of its own, so this is all that passes between them.

export interface ReaderShows {
  show: "text";
  look: Look;
  text: string;
  html: string;
  /** What the page found the text to lead to. */
  leads?: Lead[];
  /** Whether it is what one reads first. */
  isLead?: boolean;
  /** Whether the person wrote it. */
  isOwn?: boolean;
  /** Whether each line stays one, as in what is typed to be sent. */
  keepsLines?: boolean;
  /** Whether it is about to leave, so that nothing of it may go unseen. */
  goesOut?: boolean;
  /** The one figure to show, and nothing else of the text. */
  only?: number;
}

/** Asks where a heading of the text came to stand. */
export interface ReaderSeeks {
  show: "heading";
  /** Which of all the headings of the text. */
  heading: number;
  /** What the answer is to name. */
  asked: number;
  /** When, by `Date.now()`, the person is no longer waiting for it. */
  until: number;
}

export interface ChatShows {
  show: "run";
  look: Look;
  run: number;
  entries: Entry[];
  /** Whether what was written is shown as it was. */
  isRaw: boolean;
  /** How often one asked to be led to the entry that is `sought`. */
  seeks: number;
  sought?: number;
  /** What stands where a prompt would be written. */
  foot: string;
}

export type FrameSays =
  | { says: "ready" }
  | { says: "height"; height: number }
  | { says: "open"; to: string }
  /** One of its figures is to be seen on a sheet of its own. */
  | { says: "enlarge"; figure: number }
  | { says: "close" }
  /** How far down the text the heading stands that was asked for. */
  | { says: "heading"; asked: number; top: number };
