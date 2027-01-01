import { createSignal, createStore, onCleanup, reconcile } from "solid-js";
import { poll } from "./poll.ts";

/** How long an answer may take before the person is told. */
const PATIENCE = 15_000;

const meta = (name: string) =>
  document.querySelector<HTMLMetaElement>(`meta[name=akasha-${name}]`)?.content;

async function read<T>(path: string): Promise<T> {
  const answer = await fetch(path, { signal: AbortSignal.timeout(PATIENCE) });
  // The login is over.
  if (answer.status === 401) location.assign("/login");
  const said = await answer.json();
  if (!answer.ok) throw new Error(said.error);
  return said;
}

/** When something was read last. What is told in "minutes ago" follows it. */
export const [clock, setClock] = createSignal(new Date());

/** What an address of the server tells, kept as it is there. */
export function createReading<T extends object>(path: string) {
  const [told, setTold] = createStore<{ here?: T }>({});
  const [lost, setLost] = createSignal(false);

  const heard = (here: T & { page?: string }) => {
    // Another Akasha answers than the one this page came from.
    if (here.page && here.page !== meta("page")) return location.reload();
    setTold((all) => {
      if (all.here) reconcile(here as T, null)(all.here);
      else all.here = here;
    });
    setClock(new Date());
    setLost(false);
  };
  const reading = poll<T & { page?: string }>({
    read: () => read(path),
    heard,
    lost: () => setLost(true),
    isSeen: () => !document.hidden,
  });
  const seen = () => {
    if (!document.hidden) void reading.look();
  };
  document.addEventListener("visibilitychange", seen);
  onCleanup(() => {
    reading.stop();
    document.removeEventListener("visibilitychange", seen);
  });
  void reading.look();
  return { told: () => told.here, lost };
}
