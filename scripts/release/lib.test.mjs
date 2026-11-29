import assert from "node:assert/strict";
import { test } from "node:test";
import { buildRegistryEntry } from "./lib.mjs";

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
