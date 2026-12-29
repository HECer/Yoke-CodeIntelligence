# Yoke comparison goal

Outperform Graphify and Serena on real navigation, impact analysis and change
workloads while preserving source evidence, permissions and immutable snapshots.
Report ties as ties. A speed improvement cannot compensate for missing results.

## Acceptance criteria

* Compare identical, hash-checked inputs and pin all tool versions. Separate
  setup, cold requests, warm median and p95, refresh time, peak memory, disk
  footprint and response bytes. Distinguish CLI, persistent MCP and LSP costs.
* Score definition location, caller file and exact call site separately. Count
  false positives, missed calls, unsupported results and timeouts. Break out
  application and test code. Check overloads, shadowing, aliases, cycles,
  re-exports, edits, renames, deleted files and historical reads.
* Check the compiler oracle independently. Require repeatable results across
  projects and platforms before claiming a general lead. Keep external
  providers opt-in and disclose differences in capabilities and setup.
* The first Windows sample covers 754 TS/TSX files and one tsconfig.json.
  Require all six definitions and all 36 call sites (file and line) with
  zero extra sites, including 20 application calls and 16 test calls.
  Keep private inputs, symbol names and raw responses outside Git.

## Native TypeScript path coverage

Run the `ts_alias_trace` integration target and the `alias_trace::` library
tests with the controlled native test runner. For the project check, derive
call sites from TypeScript's `getResolvedSignature` on call expressions
with plugins disabled. Query each definition with `ci_find`, then use its ID
in a depth-one incoming `ci_trace`. Match only call observations targeting
that ID, joining their evidence IDs to source locations. Compare Serena
reference locations and Graphify call locations separately. A reference at
a call site does not establish that the tool classified it as a call.

`yoke-ts-paths-1` adds heuristic candidates to native traces for named
imports of directly exported functions. It uses strict JSON from a captured
root tsconfig.json (up to 256 KiB), at most 128 rules, 16 substitutions
per rule and 16 MB of candidate sources. It skips nested project scopes,
inherited configs, re-exports and ambiguous patterns. Source bytes and
persisted graphs remain unchanged. Other graph consumers do not gain
these edges. Check `pathResolution.status` for unsupported configuration
or budget limits. Trace coverage remains partial.

## Remaining comparisons

* Repeat with another project, a second language and each supported desktop OS.
* Measure changes to imports and exports, stale reads, recovery after failure,
  rename safety and consistency between trace and graph views.
* Compare visual navigation with the same tasks, including keyboard use,
  readable dense graphs and the steps needed to inspect source evidence.
* Track correctness, latency and resource usage separately for every version.
  Record tool versions, project revision, settings and raw evidence locally.
## Latency gate for the first sample

The Windows release comparison found 36/36 sites with no extras across eight
repetitions per function. Trace latency increased. With 36 warm requests per
build, median and p95 rose from 504/587 ms to 578/779 ms. The two builds
also differ in returned evidence volume. Treat these numbers as end-to-end
measurements on one machine. Re-run both binaries under the same conditions.

Next, profile source extraction and graph loading separately. Restore the
baseline median and p95 while retaining all call sites. Before reusing syntax
facts, test invalidation on source, config, epoch and access-policy changes.
Never reuse permission decisions across queries.
