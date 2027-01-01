# A node_modules made from a bun.lock alone: each package is fetched by the
# hash the lock file already holds, and only those this system can use.
{ pkgs, lock }:
let
  inherit (pkgs) lib;
  host = pkgs.stdenv.hostPlatform;

  # bun.lock is JSON with trailing commas.
  read =
    text:
    builtins.fromJSON (
      lib.concatMapStrings (part: if builtins.isList part then builtins.head part else part) (
        builtins.split ",([[:space:]]*[]}])" text
      )
    );

  entries = (read (builtins.readFile lock)).packages;

  allows = wanted: value: wanted == null || builtins.elem value (lib.toList wanted);
  fits =
    _: entry:
    let
      about = builtins.elemAt entry 2;
    in
    allows (about.os or null) host.node.platform
    && allows (about.cpu or null) host.node.arch
    && allows (about.libc or null) (if host.isMusl then "musl" else "glibc");

  # "vite/@x/y" is the package @x/y that only vite uses.
  place =
    key:
    "node_modules/"
    + lib.replaceStrings [ "\n" ] [ "/node_modules/" ] (
      lib.concatStrings (
        lib.imap0 (
          at: part:
          if at == 0 then
            part
          else if lib.hasPrefix "@" (builtins.elemAt (lib.splitString "/" key) (at - 1)) then
            "/${part}"
          else
            "\n${part}"
        ) (lib.splitString "/" key)
      )
    );

  fetch =
    entry:
    let
      named = builtins.match "(.+)@([^@]+)" (builtins.head entry);
      name = builtins.head named;
      file = "${baseNameOf name}-${builtins.elemAt named 1}.tgz";
    in
    assert lib.assertMsg (
      builtins.length entry == 4 && builtins.elemAt entry 1 == ""
    ) "${builtins.head entry} is not from the npm registry";
    pkgs.fetchurl {
      url = "https://registry.npmjs.org/${name}/-/${file}";
      hash = builtins.elemAt entry 3;
    };
in
pkgs.runCommand "bun-modules" { } (
  lib.concatStrings (
    lib.mapAttrsToList (key: entry: ''
      mkdir -p "$out/${place key}"
      tar -xzf ${fetch entry} -C "$out/${place key}" --strip-components=1
    '') (lib.filterAttrs fits entries)
  )
)
