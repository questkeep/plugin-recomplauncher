// Pure helpers of the plugin's release scripts. No I/O here, so everything is unit-tested (see
// lib.test.mjs). The changeset tooling itself is the @questkeep/changeset package.
import { firstNote } from "@questkeep/changeset";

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
