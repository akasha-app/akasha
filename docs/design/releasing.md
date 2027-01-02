# Releasing

`akasha`, Cortex, Archive and Gate are released each on their own, from their
own repositories and in the same way. This page describes the way they share
and what concerns `akasha`. The `docs/release.md` of a component holds what
concerns that component.

## One release

1. Choose a commit of `main` with green CI. For `akasha`, run
   `just confinement` on macOS as well, since CI runs it on Linux alone.
2. Write the notes by hand and publish a GitHub Release with a new tag, such
   as `v0.5.0`. A tag alone starts nothing. The tag is the only record of the
   version: the manifests hold `0.0.0`, and the workflow stamps a copy.
3. `.github/workflows/release.yml` does the rest:

   ```mermaid
   flowchart LR
     release([Release published]) --> linux[Linux archives] & darwin[macOS archive, built on Linux] & nix[Nix package, cached]
     darwin --> macos[Signed and started on a Mac]
     linux & macos & nix --> attach[Attach archives and checksums]
     attach --> dispatch[Dispatch to the tap] --> formula[Formula moved]
   ```

The macOS archive is built on Linux, in `nix develop .#cross`, since runners
with macOS are scarce. What needs a Mac stays on one: the signature, starting
the program once before it is attached, and the Nix package.

A failed job can leave a published release without archives, or Homebrew on
the version before. Rerun the failed jobs; the notes stay as they are. Never
move a published tag.

When a change needs a new version of a component, release the component first,
then `akasha`, so that who upgrades meanwhile never has an `akasha` whose
components are missing something. Gate is a part of the program: a change in it
reaches the person with a release of `akasha` that takes the new revision.

## macOS signing

macOS keeps what the person allowed a program, such as a folder, only while
every build is signed by the same certificate. All four are signed by one
self-signed certificate, `akasha` as `app.akasha.akasha`. It gives a program a
lasting identity. It does not give Apple's notarization.

The keychain is the exception. For a certificate that is not Apple's it
remembers the one build, so macOS asks again after each update whether `akasha`
may use the key of Gate, also where the person chose "Always Allow".

`akasha` is signed with the hardened runtime and without an entitlement, as it
needs none.

The certificate and its password are the organization secrets
`MACOS_SIGNING_P12` and `MACOS_SIGNING_PASSWORD`. Only the signing step, which
runs after the build in the `release` environment, receives them.

## Homebrew

[akasha-app/homebrew-tap](https://github.com/akasha-app/homebrew-tap) holds a
formula for each. The formula of `akasha` installs Cortex and Archive with it
unless told otherwise (`--without-akasha-archive`), and bubblewrap on Linux. It
does not install `akasha-gate`, which is for those who use Gate without Akasha.
Homebrew loads the formulas it depends on only from a trusted tap, so
`brew trust akasha-app/tap` comes first.

- A formula installs the attached archives, so Homebrew delivers the signed
  program and nothing is built on the person's computer.
- Pre-releases move the formula too, as every version so far is one. A tag
  with a suffix, such as `v0.5.0-rc.1`, does not.
- The dispatch needs the organization secret `HOMEBREW_TAP_DISPATCH_TOKEN`, a
  fine-grained token that may write the contents of the tap and nothing else.
  A workflow's own token cannot reach another repository. Without the secret
  that job alone fails.
- Homebrew replaces a program in place, unlike a Nix profile, which leaves the
  version a running `akasha serve` began with. So start it again after an
  upgrade. What the system starts at login leads to the link of Homebrew and
  not to the folder of a version, so it survives one.
