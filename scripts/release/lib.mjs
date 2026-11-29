// Pure helpers of the plugin's release scripts. No I/O here, so everything is unit-tested (see
// lib.test.mjs). The changeset tooling itself is the @questkeep/changeset package.
import { compareSemver, firstNote, parseSemver } from "@questkeep/changeset";

/**
 * The `versions.json` entry of the plugin registry (docs/PLUGIN_REGISTRY.md in the Questkeep
 * repository) for a released zip.
 */
export function buildRegistryEntry({ version, repo, file, sha256, size, minApp, released, notes }) {
  return {
    version,
    url: `https://github.com/${repo}/releases/download/v${version}/${file}`,
    sha256,
    size,
    apiVersion: 1,
    minApp,
    released,
    notes: firstNote(notes),
  };
}

// The first Questkeep version with the permissions `filesystem`, `registry`, `launcher` and `login`
// (MIN_APP_BROAD in the registry's scripts/validate.mjs).
const MIN_APP_BROAD = "0.7.0";

/** A short list of what the plugin asks for, from its `plugin.json`, as markdown bullets. */
export function describePermissions(manifest) {
  const perms = manifest?.permissions ?? {};
  const lines = [];
  for (const f of perms.folders ?? []) lines.push(`- Folder "${f.label ?? f.key}" (\`${f.key}\`), read-only`);
  if (perms.filesystem !== undefined) lines.push(`- \`filesystem\`: ${JSON.stringify(perms.filesystem)}`);
  if (perms.registry !== undefined) lines.push(`- \`registry\`: ${JSON.stringify(perms.registry)}`);
  const http = perms.http ?? [];
  lines.push(http.length > 0 ? `- \`http\`: ${http.map((h) => `\`${h}\``).join(", ")}` : "- `http`: none");
  const processes = perms.launcher?.processNames ?? [];
  if (perms.launcher !== undefined) {
    lines.push(`- \`launcher\`${processes.length > 0 ? `: ${processes.map((p) => `\`${p}\``).join(", ")}` : ""}`);
  }
  const domains = perms.login?.domains ?? [];
  if (perms.login !== undefined) {
    lines.push(`- \`login\`${domains.length > 0 ? `: ${domains.map((d) => `\`${d}\``).join(", ")}` : ""}`);
  }
  if (manifest?.extension) lines.push("- An extension (JavaScript in the app's window, with the trust of the app)");
  return lines.join("\n");
}

/**
 * Fills the registry's pull request template (`.github/PULL_REQUEST_TEMPLATE.md` of
 * questkeep/plugins) for a release. Boxes are ticked only for what the release workflow checked;
 * items that do not apply are removed, as the template asks; the rest stay for the author. Lines
 * the function does not know stay as they are, so a changed template still works.
 *
 * `facts`: `{ isNew, manifest, minApp, validated, repoOk, permissionNotes, releaseUrl, runUrl,
 * validateLog }`. `validated` is true when `scripts/validate.mjs --online` passed with the new
 * entry; `repoOk` when the source repository is public, has a license and matches `meta.json`.
 */
export function fillRegistryPrTemplate(template, facts) {
  const perms = facts.manifest?.permissions ?? {};
  const broadRead = perms.filesystem !== undefined || perms.registry !== undefined;
  const usesNew = broadRead || perms.launcher !== undefined || perms.login !== undefined;
  const min = parseSemver(facts.minApp ?? "");
  const minAppOk = Boolean(min && compareSemver(min, parseSemver(MIN_APP_BROAD)) >= 0);
  const notes = facts.permissionNotes?.trim() ?? "";

  /** `true`/`false` ticks or clears the box, `null` drops the line, `undefined` keeps it as is. */
  const decide = (text) => {
    if (text.includes("Adds a new plugin")) return facts.isNew ? true : null;
    if (text.includes("Adds a new version")) return facts.isNew ? null : true;
    if (text.includes("Yanks a version") || text.startsWith("Other (")) return null;
    if (text.includes("validate.mjs")) return facts.validated;
    if (text.includes("source repository is public")) return facts.repoOk;
    if (text.includes("release zip is a normal plugin zip")) return facts.validated;
    if (text.includes("`sha256` is of the exact file")) return facts.validated;
    // The release workflow built the zip from the tagged public source.
    if (text.includes("No obfuscated")) return true;
    if (text.includes("declares `filesystem` or `registry`:")) return broadRead ? false : null;
    if (text.includes("declares `filesystem`, `registry`, `launcher` or `login`")) return usesNew ? minAppOk : null;
    if (text.includes("I listed the permissions")) return notes !== "";
    return undefined;
  };

  const out = [];
  for (const line of template.replace(/\r\n/g, "\n").split("\n")) {
    if (/^<!--\s*Delete the sections/i.test(line.trim())) continue;
    if (/^<!--\s*describe permissions/i.test(line.trim())) {
      out.push(describePermissions(facts.manifest));
      if (notes) out.push("", notes);
      continue;
    }
    const box = /^(\s*- \[)[ xX](\] )(.*)$/.exec(line);
    if (!box) {
      out.push(line);
      continue;
    }
    const verdict = decide(box[3]);
    if (verdict === null) continue;
    const text = facts.manifest?.id ? box[3].replace("plugins/<id>/", `plugins/${facts.manifest.id}/`) : box[3];
    if (verdict === undefined) out.push(line);
    else out.push(`${box[1]}${verdict ? "x" : " "}${box[2]}${text}`);
  }

  const review = [
    "",
    `Opened by the release workflow of ${facts.releaseUrl}${facts.runUrl ? ` (run: ${facts.runUrl})` : ""}.`,
    "Ticked items were checked by the workflow; unticked ones need the author's confirmation.",
  ];
  if (!facts.validated && facts.validateLog?.trim()) {
    review.push("", "<details><summary>scripts/validate.mjs --online</summary>", "", "```", facts.validateLog.trim(), "```", "", "</details>");
  }
  return `${out.join("\n").trim()}\n${review.join("\n")}\n`;
}
