import { t } from "./language.ts";
import { ask } from "./server.ts";

const hex = (buffer: ArrayBuffer) =>
  Array.from(new Uint8Array(buffer), (b) =>
    b.toString(16).padStart(2, "0"),
  ).join("");

const bytes = (text: string) =>
  Uint8Array.from(text.match(/../g) ?? [], (two) => Number.parseInt(two, 16));

interface Challenge {
  challenge?: string;
  /** An earlier answer holds for it. */
  holds?: boolean;
}

/** The answer of a passkey as a form carries it. What it is good for stands in
 * the question, so that it can be used for nothing else. */
export async function signed(
  purpose: string,
  signal: AbortSignal,
): Promise<[name: string, value: string][]> {
  const form = new URLSearchParams({ purpose });
  const asked = await ask<Challenge>("/passkey/challenge", form);
  signal.throwIfAborted();
  if (asked.holds || !asked.challenge) return [];
  const passkey = await navigator.credentials
    .get({
      signal,
      publicKey: {
        challenge: bytes(asked.challenge),
        userVerification: "required",
      },
    })
    .catch(() => null);
  signal.throwIfAborted();
  if (
    !(passkey instanceof PublicKeyCredential) ||
    !(passkey.response instanceof AuthenticatorAssertionResponse)
  )
    throw new Error(
      t("No passkey answered.", "パスキーで確かめられませんでした。"),
    );
  const { response } = passkey;
  return [
    ["challenge", asked.challenge],
    ["id", hex(passkey.rawId)],
    ["client_data", hex(response.clientDataJSON)],
    ["authenticator_data", hex(response.authenticatorData)],
    ["signature", hex(response.signature)],
  ];
}
