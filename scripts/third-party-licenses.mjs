#!/usr/bin/env node
// Writes the licence texts that must ship with Exile Lens to stdout.
//
//   node scripts/third-party-licenses.mjs app [out file]
//     Exile Lens's LICENSE and THIRD-PARTY-NOTICES.md, then every Rust crate
//     compiled into the Windows exe (normal dependencies of src-tauri).
//   node scripts/third-party-licenses.mjs ui <renderer dir> [out file]
//     Every production npm package of that UI (its package-lock.json), read
//     from its node_modules: run it after `npm ci`.
// Without an out file the text goes to stdout.
//
// build.ps1 and release.yml put the results next to the app
// (THIRD-PARTY-LICENSES.txt) and into each UI build. Fails rather than
// writing an incomplete file.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const LICENSE_FILE = /^(licen[cs]e|copying|copyright|notice)([-._ ].*)?$/i;
const RULE = "=".repeat(78);

function licenceTexts(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((f) => LICENSE_FILE.test(f) && statSync(join(dir, f)).isFile())
    .sort()
    .map((f) => readFileSync(join(dir, f), "utf8").replace(/\r\n/g, "\n").trim());
}

function section(title, spdx, source, texts) {
  const body = texts.length
    ? texts.join("\n\n" + "-".repeat(40) + "\n\n")
    : `Licence: ${spdx || "see source"} (no licence file in the package; full text: ${source})`;
  return `${RULE}\n${title}\nLicence: ${spdx || "unknown"}\nSource: ${source}\n${RULE}\n\n${body}\n`;
}

function rustCrates() {
  const meta = JSON.parse(
    execFileSync(
      "cargo",
      ["metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"],
      { cwd: join(root, "src-tauri"), maxBuffer: 256 * 1024 * 1024, stdio: ["ignore", "pipe", "inherit"] },
    ),
  );
  const byId = new Map(meta.packages.map((p) => [p.id, p]));
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  // Walk normal (non-dev, non-build) dependencies from the app crate.
  const seen = new Set();
  const todo = [meta.resolve.root];
  while (todo.length) {
    const id = todo.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    for (const dep of nodes.get(id)?.deps ?? []) {
      if (dep.dep_kinds.some((k) => k.kind === null)) todo.push(dep.pkg);
    }
  }
  seen.delete(meta.resolve.root);
  return [...seen]
    .map((id) => byId.get(id))
    .sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version))
    .map((p) =>
      section(
        `${p.name} ${p.version}`,
        p.license,
        p.repository || `https://crates.io/crates/${p.name}/${p.version}`,
        licenceTexts(dirname(p.manifest_path)),
      ),
    );
}

function npmPackages(rendererDir) {
  const dir = resolve(rendererDir);
  const lock = JSON.parse(readFileSync(join(dir, "package-lock.json"), "utf8"));
  if (!existsSync(join(dir, "node_modules"))) throw new Error(`${dir}: run npm ci first`);
  return Object.entries(lock.packages)
    .filter(([path, p]) => path.startsWith("node_modules/") && !p.dev && !p.devOptional)
    .filter(([path]) => existsSync(join(dir, path))) // optional deps for other platforms
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([path, p]) => {
      const name = path.replace(/^.*node_modules\//, "");
      const lic = typeof p.license === "string" ? p.license : p.license?.type;
      return section(`${name} ${p.version}`, lic, `https://www.npmjs.com/package/${name}/v/${p.version}`, licenceTexts(join(dir, path)));
    });
}

const [mode, ...args] = process.argv.slice(2);
const arg = mode === "ui" ? args[0] : undefined;
const outFile = mode === "ui" ? args[1] : args[0];
let out;
if (mode === "app") {
  const own = ["LICENSE", "THIRD-PARTY-NOTICES.md"].map((f) => readFileSync(join(root, f), "utf8").replace(/\r\n/g, "\n").trim());
  const crates = rustCrates();
  out = [
    "Exile Lens - licences",
    "",
    "Part 1: Exile Lens (MIT) and the projects its UIs come from.",
    `Part 2: the ${crates.length} Rust crates compiled into Exile Lens.exe.`,
    "The npm packages of each UI are listed in frontends/poe1 and frontends/poe2",
    "(THIRD-PARTY-LICENSES.txt).",
    "",
    `${RULE}\nPart 1\n${RULE}\n`,
    ...own.map((t) => t + "\n"),
    `${RULE}\nPart 2: Rust crates\n${RULE}\n`,
    ...crates,
  ].join("\n");
} else if (mode === "ui" && arg) {
  const pkgs = npmPackages(arg);
  out = [
    `Licences of the ${pkgs.length} npm packages bundled into this Exile Lens UI.`,
    "Fonts bundled with it (Exo 2, SIL OFL 1.1) and the projects it comes from:",
    "see THIRD-PARTY-LICENSES.txt next to Exile Lens.exe.",
    "",
    ...pkgs,
  ].join("\n");
} else {
  console.error("usage: third-party-licenses.mjs app [out] | ui <renderer dir> [out]");
  process.exit(2);
}
if (outFile) {
  mkdirSync(dirname(resolve(outFile)), { recursive: true });
  writeFileSync(outFile, out);
} else {
  process.stdout.write(out);
}
