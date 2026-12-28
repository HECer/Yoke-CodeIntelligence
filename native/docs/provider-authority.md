# Provider authority and measured passive profiles

The 77 entries in `server_catalog` describe selectable public provider families.
They do not install software, select executables, grant source execution, or
certify every implementation or version. An unprofiled production provider is
unavailable at runtime by default. Metadata-only registration remains readable.

`HostConfiguration.passiveProfile` is selected by the host and is never derived
from a repository language, backend ID, executable filename, or MCP argument.
The measured Windows strategies are `rust_analyzer`,
`typescript_language_server`, and `jedi_language_server`. Protocol tests use the
explicit `contract_fixture` profile, whose output identifies the fixture boundary.
Backend launch trust and `allowSourceExecution` are separate host permissions.
The latter defaults to false and is omitted when false, preserving historical
configuration serialization. Historical absent permission is not an execution
grant or evidence that a provider did not execute source.

The one-shot `yoke lsp` command requires both `--trust-server` and an explicit
`--passive-profile`. Choose `rust_analyzer` for Rust, `jedi_language_server`
for Python, or `typescript_language_server` for TypeScript, JavaScript, TSX
and JSX. Pass each server argument separately, for example
`--server-arg=--stdio`. The caller must verify the executable and its arguments.
The CLI rejects `contract_fixture` and cannot grant source execution.

Rust's private provider tree omits captured `.cargo/config[.toml]`,
`rust-toolchain[.toml]`, Rust Analyzer execution configuration selectors, and
`rust-project.json` at every captured directory depth (case-insensitive matching).
JSON project descriptions can select source roots, sysroots and other build
metadata; passive mode does not interpret or authorize their contents. They
remain in immutable capture and are reported with original hashes in
`providerSourceOmissions`. Similarly named ordinary data such as
`rust-project.json.backup` stays available. Explicit host `allowSourceExecution`
retains original selectors; it is a separate authority, never granted by source.
See the [upstream JSON project format](https://rust-analyzer.github.io/book/non_cargo_based_projects.html).
Captured JSON selectors select a versioned passive source-policy string. Archived
original policy strings retain their original omission interpretation; loading
old overlays neither rewrites them nor claims they excluded JSON selectors.
Captures without JSON selectors keep preceding policy strings and identities.
Original source, source hashes, snapshots, and structural graphs remain intact.
The owned process uses a private Cargo home, offline Cargo, and empty compiler
wrappers. Build-script execution, procedural macros, and check-on-save are disabled.
Cargo manifest workspace/member/dependency/source paths must remain within the
captured private tree; exact paths require captured membership. Host project,
compiler, wrapper, environment, extra-argument, or command overrides that lack a
measured private mapping require explicit source execution permission.

The TypeScript strategy disables automatic typing acquisition and refuses
additional host plugins, local-plugin loading, and redirected tsserver paths
without source execution permission. The measured TypeScript implementation does
not enable local project plugin loading by default. The Jedi strategy refuses
additional auto-import, interpreter, or import-path redirects. Its measured
implementation restricts compiled imports to base interpreter paths while unsafe
extensions are disabled; a captured `gi.py` did not execute in the negative gate.

These strategies configure explicitly trusted provider code. They are not an OS
sandbox, a binary supply-chain certification, or an attestation of transitive
provider effects. Reports distinguish the declared profile, selected executable
hash, original omitted path/hash/reason, and host permission. TCP peer code and
transitive plugins remain unattested. Other production families need a measured
strategy or an explicit host `allowSourceExecution: true` selection.

A host registration can set `configuration.maxConfigurationCallbackItems`
to an integer from 1 through 128. The default is 64. The existing reply byte
and per-section limits also apply. Microsoft Roslyn 5.13 requested a batch
of 77 items during initial project load. A registration for this server can
also select `configuration.awaitRoslynProjectInitialization` to wait for its
`workspace/projectInitializationComplete` notification within the original
request deadline. These options grant no additional provider permissions.

For the Microsoft server's C# auto-load workflow, select `--stdio` and
`--autoLoadProjects` and configure the captured workspace folder `.`. Build
outputs such as `bin/` and `obj/` belong outside the captured source set, for
example through the project's Git ignore rules. If the server rewrites a file
that was captured, Yoke refuses the result.

For a Roslyn server that requires an explicit workspace selection, set
`configuration.roslynWorkspace` to one of these forms.

- `{"kind":"projects","paths":["src/Owned.vbproj"]}`
- `{"kind":"solution","path":"Owned.sln"}`

The host must also select `allowSourceExecution`. The selection is limited to
exact paths in the captured snapshot and the corresponding private workspace
copy. Project selection allows up to 64 distinct C# or Visual Basic project
files. Solution selection accepts a single SLN or SLNX file. Yoke sends the
corresponding open notification and waits for project initialization within
the existing request deadline.

Semantic overlay schema 2 binds `providerContext` and its hash into immutable
node, evidence, and observation identities. The context contains only exact host
permission, a strict known policy string, and bounded ordered omission records.
Current and archived readers validate exact original manifest membership. Schema
1 remains readable with unchanged bytes and unknown historical authority; future
schemas and ambiguous v1/v2 registrations are rejected.

`restart_language_server` performs genuine fresh initialization, negotiated health,
and shutdown for each applicable registered provider. Operational generation
advances only after every check succeeds. Providers currently use request-scoped
processes, so status reports `persistentProcessesRestarted: 0`. An existing TCP
peer is never terminated or claimed to have been restarted. Immutable overlays
and source artifacts are preserved.

Actual Windows gates cover Rust Analyzer 1.94.1, TypeScript Language Server 5.1.3
with TypeScript 5.8.3, and Jedi Language Server 0.47.0. A harmless independently
compiled rustc probe reproduced source-config execution before the Rust policy;
the passive gate produced zero probe invocations, while explicit source execution
permission enabled the original source-selected command. Fixture and actual
provider results are recorded separately. Linux and macOS certification is deferred.
