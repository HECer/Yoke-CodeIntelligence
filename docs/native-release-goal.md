# Native 0.5.0 release goal

Ship a verified native CLI and VS Code extension for Windows x64, Linux x64
and Apple Silicon. The independently versioned TypeScript package remains at
0.3.0. Do not retag an existing version or publish the npm package as part of
this release.

## Acceptance checklist

1. Reproduce the [navigation benchmark](competitive-goal.md) against the
   previous build. Preserve all 36 exact sites and all six definitions.
   Target warm trace median at most 504 ms and p95 at most 587 ms.
2. Run core, query parity, TypeScript alias, UI, typecheck, lint and package
   tests. Check a changed database row, malformed data, historical reads,
   exclusions, unsupported configs and request-local filters.
3. Review Explorer and Dashboard at mobile and desktop widths. Verify
   keyboard navigation, legible labels, error handling and source links.
4. Check the CI and Rust workflows on the exact candidate revision. Run
   release-candidates.yml for all three targets. Verify each SOURCE_COMMIT,
   SHA256SUMS, archive and VSIX. Test CLI, bundled MCP and editor workflows.
5. Publish the verified archives, VSIX packages, checksums and scoped notes
   to the matching GitHub release. Check the remote tag, download artifacts
   again and verify hashes before recording completion.

## Performance and reliability

Saved searches and traces can reuse one decoded graph per Engine for rows
up to 96 MiB of serialized JSON. Decoded memory can exceed that size. The
current snapshot and graph bytes are read together each time. The cache
stores neither authorization decisions nor query results. Alias candidates
are private to each trace. Larger rows are still supported without retention.

Keep broader competitive claims separate from release status. Validate the
other projects, languages, memory, edits and visual tasks in the comparison
plan before claiming a lead over Graphify or Serena.
