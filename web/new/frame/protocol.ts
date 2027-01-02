import type { Look } from "../../src/look.ts";
import type { Entry } from "../../src/records.ts";

// What a page and the frames in it say to one another. A frame has an origin
// of its own, so this is all that passes between them.

export interface ReaderShows {
  show: "text";
  look: Look;
  text: string;
  html: string;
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
  | { says: "close" };
