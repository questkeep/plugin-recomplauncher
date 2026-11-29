import assert from "node:assert/strict";
import { test } from "node:test";
import fs from "node:fs";
import { buildRegistryEntry, describePermissions, fillRegistryPrTemplate } from "./lib.mjs";

// A copy of .github/PULL_REQUEST_TEMPLATE.md of questkeep/plugins.
const TEMPLATE = fs.readFileSync(new URL("./fixtures/registry-pr-template.md", import.meta.url), "utf8");

test("buildRegistryEntry matches the registry's versions.json format", () => {
  assert.deepEqual(
    buildRegistryEntry({
      version: "0.1.0",
      repo: "acme/example-plugin",
      file: "example-plugin-0.1.0.zip",
      sha256: "a".repeat(64),
      size: 1234,
      minApp: "0.7.0",
      released: "2026-11-20",
      notes: "### Minor changes\n\n- First release: list the sample games.\n",
    }),
    {
      version: "0.1.0",
      url: "https://github.com/acme/example-plugin/releases/download/v0.1.0/example-plugin-0.1.0.zip",
      sha256: "a".repeat(64),
      size: 1234,
      apiVersion: 1,
      minApp: "0.7.0",
      released: "2026-11-20",
      notes: "First release: list the sample games.",
    },
  );
});

const store = {
  name: "Prism",
  version: "0.2.0",
  permissions: {
    filesystem: "read",
    registry: "read",
    http: ["api.example.com"],
    launcher: { processNames: ["prismlauncher.exe"] },
  },
};
const facts = {
  isNew: false,
  manifest: store,
  minApp: "0.8.0",
  validated: true,
  repoOk: true,
  permissionNotes: "",
  releaseUrl: "https://github.com/acme/prism/releases/tag/v0.2.0",
  runUrl: "https://github.com/acme/prism/actions/runs/1",
  validateLog: "",
};
/** The checkbox lines of a filled template. */
const boxes = (body) => body.split("\n").filter((l) => /^\s*- \[[ x]\] /.test(l));

test("fillRegistryPrTemplate keeps the one kind of change and drops the template's hint", () => {
  const body = fillRegistryPrTemplate(TEMPLATE, facts);
  assert.ok(!body.includes("Delete the sections"));
  assert.ok(body.includes("- [x] Adds a new version of an existing plugin"));
  for (const gone of ["Adds a new plugin", "Yanks a version", "Other (registry"]) assert.ok(!body.includes(gone), gone);
  const fresh = fillRegistryPrTemplate(TEMPLATE, { ...facts, isNew: true, manifest: { ...store, id: "prism" } });
  assert.ok(fresh.startsWith("## What does this PR do?\n\n- [x] Adds a new plugin: `plugins/prism/`\n"));
  assert.ok(!fresh.includes("Adds a new version"));
});

test("fillRegistryPrTemplate ticks only what the workflow checked", () => {
  const ticked = (body, text) => boxes(body).find((l) => l.includes(text))?.startsWith("- [x]");
  const body = fillRegistryPrTemplate(TEMPLATE, facts);
  assert.equal(ticked(body, "validate.mjs"), true);
  assert.equal(ticked(body, "source repository is public"), true);
  assert.equal(ticked(body, "normal plugin zip"), true);
  assert.equal(ticked(body, "`sha256`"), true);
  assert.equal(ticked(body, "No obfuscated"), true);
  assert.equal(ticked(body, "`minApp` is at least"), true);
  // Only the author can confirm these.
  assert.equal(ticked(body, "`apiVersion` and `minApp` are correct"), false);
  assert.equal(ticked(body, "lists every web host"), false);
  assert.equal(ticked(body, "I listed the permissions"), false);

  const failed = fillRegistryPrTemplate(TEMPLATE, { ...facts, validated: false, repoOk: false, minApp: "0.6.0", validateLog: "plugins/prism: bad hash" });
  for (const text of ["validate.mjs", "source repository is public", "normal plugin zip", "`sha256`", "`minApp` is at least"]) {
    assert.equal(ticked(failed, text), false, text);
  }
  assert.match(failed, /<details><summary>scripts\/validate\.mjs --online<\/summary>\n\n```\nplugins\/prism: bad hash\n```/);
  assert.ok(!body.includes("<details>"));
});

test("fillRegistryPrTemplate drops the items about permissions the plugin does not use", () => {
  const theme = { name: "Theme", version: "0.1.0", permissions: { http: [] } };
  const body = fillRegistryPrTemplate(TEMPLATE, { ...facts, manifest: theme, minApp: "0.5.0" });
  assert.ok(!body.includes("declares `filesystem` or `registry`"));
  assert.ok(!body.includes("declares `filesystem`, `registry`, `launcher` or `login`"));
  assert.equal(boxes(body).length, 8);
});

test("fillRegistryPrTemplate lists the permissions and the author's reasons", () => {
  const body = fillRegistryPrTemplate(TEMPLATE, { ...facts, permissionNotes: "Reads Prism's instances folder.\n" });
  assert.ok(!body.includes("<!-- describe permissions"));
  assert.ok(body.includes("- `http`: `api.example.com`\n- `launcher`: `prismlauncher.exe`\n\nReads Prism's instances folder."));
  assert.ok(boxes(body).find((l) => l.includes("I listed the permissions")).startsWith("- [x]"));
  assert.ok(body.trimEnd().endsWith("Ticked items were checked by the workflow; unticked ones need the author's confirmation."));
  assert.ok(body.includes("## Notes for the reviewer\n\nOpened by the release workflow of https://github.com/acme/prism/releases/tag/v0.2.0 (run: https://github.com/acme/prism/actions/runs/1)."));
});

test("fillRegistryPrTemplate keeps lines it does not know", () => {
  const body = fillRegistryPrTemplate("## Checklist\n\n- [ ] Something new the registry asks\n- [x] Already ticked\r\n", facts);
  assert.ok(body.startsWith("## Checklist\n\n- [ ] Something new the registry asks\n- [x] Already ticked\n"));
});

test("describePermissions covers folders, broad access, hosts, launcher, login and extensions", () => {
  assert.equal(
    describePermissions({
      permissions: {
        folders: [{ key: "games", label: "Games folder" }],
        filesystem: "read",
        login: { domains: ["example.com"] },
      },
      extension: { main: "main.js" },
    }),
    [
      '- Folder "Games folder" (`games`), read-only',
      '- `filesystem`: "read"',
      "- `http`: none",
      "- `login`: `example.com`",
      "- An extension (JavaScript in the app's window, with the trust of the app)",
    ].join("\n"),
  );
  assert.equal(describePermissions({}), "- `http`: none");
});
