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

/** Makes a passkey for this address, as the form that registers it carries
 * it. Nothing where the person or the device declined. */
export async function created(
  challenge: string,
): Promise<[name: string, value: string][] | undefined> {
  const passkey = await navigator.credentials
    .create({
      publicKey: {
        challenge: bytes(challenge),
        rp: { name: "Akasha" },
        user: {
          id: crypto.getRandomValues(new Uint8Array(16)),
          name: "akasha",
          displayName: "Akasha",
        },
        pubKeyCredParams: [{ type: "public-key", alg: -7 }],
        authenticatorSelection: {
          residentKey: "required",
          userVerification: "required",
        },
      },
    })
    .catch(() => null);
  if (
    !(passkey instanceof PublicKeyCredential) ||
    !(passkey.response instanceof AuthenticatorAttestationResponse)
  )
    return undefined;
  const { response } = passkey;
  const key = response.getPublicKey();
  return (
    (key && [
      ["challenge", challenge],
      ["id", hex(passkey.rawId)],
      ["key", hex(key)],
      ["client_data", hex(response.clientDataJSON)],
      ["authenticator_data", hex(response.getAuthenticatorData())],
    ]) ||
    undefined
  );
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
