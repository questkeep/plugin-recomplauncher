# Changesets

Every user-visible change adds one small markdown file here. The release workflow turns the pending
files into the next version and the release notes, then deletes them. This README is ignored by the
tooling.

```md
---
bump: minor   # major | minor | patch
---
Added a title bar button that shows how many games you have.
```

- `bump` is required. The release uses the highest bump of all pending files (major > minor > patch).
  Below 1.0 this is plain semver too: `major` on 0.x goes to 1.0.0.
- The body is the release-note text (one bullet in the notes). Write it for players, not developers.
- The file name is `yyyyMMddHHmmss-<slug>.md` (UTC time, then a few lowercase words) and sets the
  order of the release notes. Create one with the command, which names it; `--slug` picks the
  words (default: the start of the summary):

  ```sh
  pnpm changeset add minor "Added a title bar button that shows how many games you have." --slug <words>
  pnpm changeset status
  ```

  `pnpm changeset check` (and so CI) fails on other names.

Docs-only, CI-only and refactoring changes need no changeset. See `docs/RELEASING.md`.
