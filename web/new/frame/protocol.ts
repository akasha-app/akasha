// What a page and the frames in it say to one another. A frame has an origin
// of its own, so this is all that passes between them.

export interface ReaderShows {
  show: "text";
  text: string;
}

export type FrameSays = { says: "ready" } | { says: "height"; height: number };
