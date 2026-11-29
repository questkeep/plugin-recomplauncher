#!/usr/bin/env node
// Writes the body of the registry pull request: the registry's own PR template
// (.github/PULL_REQUEST_TEMPLATE.md of questkeep/plugins), filled in with what the release
// workflow checked. See fillRegistryPrTemplate in lib.mjs.
//
//   node scripts/release/registry-pr-body.mjs --template <registry>/.github/PULL_REQUEST_TEMPLATE.md \
//     --min-app 0.7.0 --new true|false --validated true|false --repo-ok true|false \
//     --release-url <url> [--run-url <url>] [--validate-log <file>] --out <file>
//
// Reads plugin.json and, when it exists, registry/permissions.md (why the plugin needs what it asks
// for; its text goes into the pull request) from this repository. Without a template it writes a
// one-line body.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { fillRegistryPrTemplate } from "./lib.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const args = process.argv.slice(2);
function option(name, fallback) {
  const i = args.indexOf(`--${name}`);
  const value = i < 0 ? undefined : args[i + 1];
  if (value === undefined || value.startsWith("--")) {
    if (fallback !== undefined) return fallback;
    console.error(`error: --${name} is required`);
    process.exit(1);
  }
  return value;
}
const flag = (name) => option(name) === "true";
const readIfExists = (file) => (file && fs.existsSync(file) ? fs.readFileSync(file, "utf8") : "");

const manifest = JSON.parse(fs.readFileSync(path.join(root, "plugin.json"), "utf8"));
const releaseUrl = option("release-url");
const template = readIfExists(option("template"));
const body = template
  ? fillRegistryPrTemplate(template, {
      isNew: flag("new"),
      manifest,
      minApp: option("min-app"),
      validated: flag("validated"),
      repoOk: flag("repo-ok"),
      permissionNotes: readIfExists(path.join(root, "registry", "permissions.md")),
      releaseUrl,
      runUrl: option("run-url", ""),
      validateLog: readIfExists(option("validate-log", "")),
    })
  : `Adds ${manifest.name} v${manifest.version} (release: ${releaseUrl}).\n`;
fs.writeFileSync(option("out"), body);
