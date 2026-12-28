# Native search latency

Run the same **trusted release binary** through a new CLI process per search
and a single local MCP connection. Use Node.js 22.16 or later. No npm install,
language server, project checkout or model service is required.

```sh
node benchmarks/native-search.mjs --binary /absolute/path/to/yoke --files 500 --rounds 40
node --test test/native-search-benchmark.test.mjs
```

The command emits one JSON object. Use a separate output file per run. Record
the machine, filesystem and background load alongside the output. The report
includes the binary SHA-256, Node version, platform and architecture.

## What is timed

- Each run creates a private temporary directory with 10 to 10,000 Rust files.
  The input has CRLF lines and multibyte characters before each declaration.
  File generation is outside the timings.
- `indexMs` measures three CLI calls including process startup and JSON parsing.
  A fresh index must parse every file, an unchanged capture must reuse them
  all, and a one-file edit must reparse just that file. The index command
  requests up to 4,000,000 output bytes so coverage is directly verifiable.
  Cold means a new workspace without saved state. OS caches are not flushed.
- `startupMs` measures launching the MCP process and initializing the protocol.
  `firstQueryMs` checks the original declaration of the edited file through
  both transports. These costs are reported outside the steady-state samples.
- For each of 2 to 500 rounds, both clients request the same symbol from
  the original snapshot with a limit of five hits. The order alternates.
  Targets are evenly spaced by file number and repeat if rounds exceed files.
  Each measurement includes the request, response and JSON decoding. CLI
  timings also include starting and exiting the process. Validation runs
  outside the timer. A final control query for the replacement declaration
  uses the new snapshot and is reported separately in `changedQueryMs`.
- `cliMs` and `mcpMs` contain chronological millisecond samples and nearest-rank
  p50 and p95 values. For repeated runs of one configuration, pool equal-sized
  sample sets and recompute percentiles. Keep the two transports separate.

No sample is reported unless both paths agree on entity identity and return
the requested snapshot, exact name, path, source hash and UTF-8 byte interval.
A partial status or missing hit fails the run. The server must exit normally.
The benchmark does not require the entire search result set to be exhaustive.

This synthetic workload measures serial local requests. It does not measure
concurrent throughput, arbitrary project indexing, whole-agent cost or
improvement relative to another build. Compare builds on the same host and
filesystem with the same workload and alternate their execution order.
