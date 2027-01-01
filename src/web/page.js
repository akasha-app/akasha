"use strict";

const hex = (buffer) =>
  Array.from(new Uint8Array(buffer), (b) => b.toString(16).padStart(2, "0")).join("");
const bytes = (text) => Uint8Array.from(text.match(/../g) ?? [], (two) => parseInt(two, 16));

// Pages that change by themselves are read again, unless the person is in
// the middle of something on them.
const main = document.querySelector("main");
let touched = false;
main.addEventListener("input", (event) => {
  touched = true;
  // A text that was changed is not sent together with others.
  const action = event.target.closest("form.action");
  const mark = action?.querySelector("input[name=ref][type=checkbox]");
  if (event.target.name === "text" && mark) {
    mark.checked = false;
    mark.disabled = true;
  }
});

const refresh = async () => {
  if (document.hidden || touched || main.contains(document.activeElement)) return;
  if (String(getSelection()) !== "") return;
  const answer = await fetch(location.href, { redirect: "manual" });
  if (answer.type === "opaqueredirect") return location.reload();
  if (!answer.ok) return;
  const fresh = new DOMParser()
    .parseFromString(await answer.text(), "text/html")
    .querySelector("main");
  if (!fresh || touched || fresh.dataset.version === main.dataset.version) return;
  const room = document.documentElement;
  const atEnd = room.scrollHeight - room.scrollTop - room.clientHeight < 40;
  const open = new Set(Array.from(main.querySelectorAll("details[open]"), (d) => d.id));
  main.replaceChildren(...fresh.childNodes);
  main.dataset.version = fresh.dataset.version;
  for (const id of open) document.getElementById(id)?.setAttribute("open", "");
  if (main.dataset.follow !== undefined && atEnd) room.scrollTop = room.scrollHeight;
};
if (main.dataset.live !== undefined) {
  const again = () => setTimeout(() => refresh().catch(() => {}).finally(again), 3000);
  again();
}

const send = async (path, fields) => {
  const answer = await fetch(path, {
    method: "POST",
    body: new URLSearchParams(fields),
    redirect: path === "/passkey/challenge" ? "follow" : "manual",
  });
  if (answer.type === "opaqueredirect") return null;
  if (!answer.ok) throw new Error(await answer.text());
  return answer.json();
};

const say = (words) => {
  document.querySelector("#passkey-says").textContent = words;
};

// What the answer is good for stands in the question, so that no answer can be
// used for anything else. Nothing is asked while an earlier answer holds for it.
const signed = async (purpose) => {
  const { challenge, holds } = await send("/passkey/challenge", { purpose });
  if (holds) return {};
  const passkey = await navigator.credentials.get({
    publicKey: { challenge: bytes(challenge), userVerification: "required" },
  });
  return {
    challenge,
    id: hex(passkey.rawId),
    client_data: hex(passkey.response.clientDataJSON),
    authenticator_data: hex(passkey.response.authenticatorData),
    signature: hex(passkey.response.signature),
  };
};

main.addEventListener("submit", async (event) => {
  const form = event.target;
  const what = form.dataset.signs;
  const choice = event.submitter?.value;
  const again = form.querySelector("[name=again]:checked") && choice !== "drop";
  if (what === undefined || !(again || form.dataset.always !== undefined)) return;
  event.preventDefault();
  try {
    const fields = new FormData(form);
    const typed = (form.dataset.with?.split(" ") ?? []).map((name) => fields.getAll(name).join(" "));
    const answer = await signed([form.getAttribute("action"), what, ...typed].join(" "));
    if (choice) answer.do = choice;
    // Those of an earlier try stay when the person goes back to the page.
    for (const old of form.querySelectorAll("[data-answer]")) old.remove();
    for (const [name, value] of Object.entries(answer)) {
      const field = document.createElement("input");
      field.dataset.answer = "";
      Object.assign(field, { type: "hidden", name, value });
      form.append(field);
    }
    form.submit();
  } catch (error) {
    form.querySelector(".says").textContent = error.message;
  }
});

document.querySelector("#passkey-login")?.addEventListener("click", async (event) => {
  const { then } = event.target.dataset;
  try {
    await send("/passkey/login", await signed(""));
    location.href = then;
  } catch (error) {
    say(error.message);
  }
});

document.querySelector("#passkey-register")?.addEventListener("click", async (event) => {
  try {
    const { proof, further } = event.target.dataset;
    // First, so that no passkey is made that cannot be registered.
    const by = further === undefined ? {} : await signed("/passkey/register");
    const { challenge } = await send("/passkey/challenge", {});
    const user = crypto.getRandomValues(new Uint8Array(16));
    const passkey = await navigator.credentials.create({
      publicKey: {
        challenge: bytes(challenge),
        rp: { name: "Akasha" },
        user: { id: user, name: "akasha", displayName: "Akasha" },
        pubKeyCredParams: [{ type: "public-key", alg: -7 }],
        authenticatorSelection: { residentKey: "required", userVerification: "required" },
      },
    });
    await send("/passkey/register", {
      ...Object.fromEntries(Object.entries(by).map(([name, value]) => [`by_${name}`, value])),
      proof,
      challenge,
      id: hex(passkey.rawId),
      key: hex(passkey.response.getPublicKey()),
      client_data: hex(passkey.response.clientDataJSON),
      authenticator_data: hex(passkey.response.getAuthenticatorData()),
    });
    location.reload();
  } catch (error) {
    say(error.message);
  }
});
