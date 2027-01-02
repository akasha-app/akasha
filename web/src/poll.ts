/** How often what changes by itself is read again. */
const AGAIN = 3000;

interface Hears<T> {
  read: () => Promise<T>;
  heard: (said: T) => void;
  lost: (error: unknown) => void;
  /** Whether anybody looks at the page. Nothing is read again until then. */
  isSeen: () => boolean;
  /** How long what it tells may be out of date. */
  every?: number;
}

/** Reads again and again. Only the answer to the last question counts. */
export function poll<T>({
  read,
  heard,
  lost,
  isSeen,
  every = AGAIN,
}: Hears<T>) {
  let last = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const look = async () => {
    clearTimeout(timer);
    last += 1;
    const mine = last;
    const said = await read().then(
      (said) => () => heard(said),
      (error: unknown) => () => lost(error),
    );
    if (mine !== last) return;
    said();
    if (isSeen()) timer = setTimeout(look, every);
  };
  const stop = () => {
    last += 1;
    clearTimeout(timer);
  };
  return { look, stop };
}
