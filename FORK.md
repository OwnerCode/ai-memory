# Fork customizations

This fork (`OwnerCode/ai-memory`) tracks `akitaonrails/ai-memory` and adds
the customizations below. Upstream's `CHANGELOG.md` stays untouched so every
upstream merge applies cleanly; fork changes are listed here instead.

## Branch model

- `main` is upstream plus every customization, and every installed build comes
  from it.
- Upstream updates arrive by merge, never rebase: `git fetch upstream`, then
  `git merge upstream/main` (or a release tag) on `main`, resolving conflicts
  in the merge commit. Published history is never rewritten.
- Each customization is developed on a `custom/<name>` branch cut from `main`
  and merged back with `git merge --no-ff`.
- Nothing goes back upstream: the `upstream` remote has no push URL.

## Customizations

### `custom/ai-dir-marker`

After the normal walk up from the working directory, the marker is also looked
for as `.ai/.ai-memory.toml` at the checkout root and, in a linked worktree, at
the main checkout found through the common git directory. Resolution order, at
the checkout-root step: nested marker > root marker > the checkout's own
`.ai/` marker > the main checkout's `.ai/` marker. An `.ai/` marker's
`[capture] ignore_paths` are anchored at the current checkout root. Only the
native `ai-memory hook` honours it; the shell and PowerShell bundles and the
generated TypeScript plugins do not.

### `custom/hook-inject-env`

Environment an orchestrator sets on its workers, read by the native
`ai-memory hook` only (see "Orchestrator workers" in `docs/usage.md` and row
4y of `docs/security-boundaries.md`):

- `AI_MEMORY_HOOK_INJECT` = `all` (default) | `no-handoff` | `none`.
  `no-handoff` keeps recovery, anchors, recaps, briefs and the profile digest,
  withholds the operator's handoff and inbox notice (`handoff=0&inbox=0`), and
  never closes the interrupted session a recovery names. `none` sends no
  context request. An unknown value counts as `none`. Capture never changes.
- `AI_MEMORY_SESSION_ROLE` = `automation` | `builder` | `reviewer` | `qa`,
  stored as the session origin; every origin counts as automation for
  `[profile] harvest_prompts = "interactive"`.
- `AI_MEMORY_SESSION_LABEL`: free text, sent as the session's display name in
  place of the harness's own.

The server accepts `inbox=0` on `GET /handoff` and logs each worker start
(`orchestrated session start`). `ai-memory capabilities --json` reports the
supported values, since the fork keeps upstream's version number. No schema
migration is added, so upstream migrations keep applying in order.

### `custom/capabilities-build`

`ai-memory capabilities` also reports `"build": "ownercode"` and
`"repository": "https://github.com/OwnerCode/ai-memory"`, so a launcher can
tell this build from upstream's without inferring it from the worker fields.

### `custom/service-control`

`ai-memory service start|stop|status [--json]` controls the Windows logon host
(`service-host`) without waiting for the next logon or killing it by pid:

- `stop` is the host's cooperative stop (`service-host.stop`, `taskkill` only
  after 10 s without an answer); the `Run` entry stays.
- `start` leaves a running host alone, refuses when another server already
  answers on the configured URL, and otherwise starts the host and waits up
  to 30 s for its server to answer.
- `status --json` prints `running`, `supervisor_pid`, `server_pid`,
  `responding` and `server_url`.

When the caller's job forbids breakaway (the terminal of an IDE or an agent
app), `service-host` now starts the supervisor through WMI
(`Win32_Process.Create`, window hidden), which places it outside that job.
Before, the supervisor stayed in the job and the app closing killed the
server with no log line. It still falls back to starting inside the job,
with a warning, when WMI fails. `capabilities` reports `"service_control"`
(true on Windows).

### `custom/idle-end-interval`

The idle-session auto-end tick (`[sessions] idle_end_after_hours`) scans once
an hour instead of every 15 minutes (`IDLE_END_INTERVAL_SECS`). A session
idle past the cutoff now ends up to an hour after it, not up to 15 minutes;
the cutoff itself is still the config value.

### `custom/skills-profile`

A `skills_profile` config key (`AI_MEMORY_SKILLS_PROFILE`) picks the set of
Agent Skill variants that `install-skills` and `setup` write. Unset keeps the
upstream behaviour. `"ownercode"` installs the variants in
`crates/ai-memory-core/src/routing_skills_ownercode/` (module
`routing_skills_ownercode`): all six skills for a Claude Code root, and only
`ai-memory-retrieval` and `ai-memory-durable-pages` for a Codex/AGENTS root
(`--agent agents`, also with `--target-dir`). Other agents are refused.

- The upstream `routing_skills/` files and `MANAGED_SKILLS` stay untouched.
  `ai-memory-handoff` is the upstream file with a fork block appended; the
  other variants are full files.
- Every variant carries the upstream managed marker and
  `<!-- ai-memory-skill-profile: ownercode -->`. Any install, with or without
  a profile (including `install-instructions`), refuses to replace a copy
  whose profile marker differs from the active profile, unless `--force`.
- A profile install backs up each copy it replaces under
  `<data_dir>/skill-backups/<root>/<skill>-<unix-ts>.md`, never next to the
  live skill. An unmanaged same-name copy still blocks the install, as
  upstream.
- The repository is public: variant text names policies and skills, never
  local paths or client files (a test enforces it).

**On every upstream merge:** the test
`upstream_sources_have_not_moved_since_the_variants_were_reviewed` pins a
fingerprint of each upstream `SKILL.md`. When it fails, review the upstream
diff of `crates/ai-memory-core/src/routing_skills/`, carry what applies into
the variants, then update the pin.

### `custom/setup-profile`

With `skills_profile = "ownercode"` the installers reproduce the hand-tuned
wiring instead of the upstream defaults (module
`crates/ai-memory-cli/src/commands/ownercode_profile.rs`). Unset keeps the
upstream behaviour everywhere.

- **Agents.** Only Claude Code, Codex and Cursor. `install-mcp --apply`,
  `install-hooks --apply` and `setup --agent` refuse any other agent. `setup`
  without `--agent` leaves out detected agents outside the profile, adds
  Cursor when `~/.cursor` exists, and refuses `--web`. It skips
  `install-skills` for Codex and Cursor: the Codex skills go to the root Codex
  reads, by hand (`install-skills --agent agents --target-dir <root>`).
- **Codex MCP.** The session-less stdio bridge with `--data-dir` (no token in
  the config), `default_tools_approval_mode = "approve"`, and the write tools
  in `disabled_tools` (`CODEX_DISABLED_TOOLS`). The entry is edited in place:
  keys already right are not rewritten, `disabled_tools` only gains entries,
  unmanaged keys stay, and the HTTP keys are dropped. Claude Code gets the same
  session-less bridge (`custom/hook-session-argument`); Cursor already gets the
  entry the profile wants from the upstream code.
- **Claude Code.** After the hooks, `install-hooks` keeps the three
  `permissions.deny` entries of `CLAUDE_DENY`, adding only the missing ones.
- **Capture.** A fresh install (no `<data_dir>/capture-mode`) captures in
  `allowlist` mode; an existing mode is kept.
- **Refusals.** `install-instructions` writes nothing (`--print` still
  works). The server refuses `memory_install_self_routing`. `upgrade` refuses
  without an explicit `release_base_url` / `AI_MEMORY_RELEASE_BASE_URL`,
  because the default source is the upstream release.

**On every upstream merge:** re-read `codex_upsert_mcp_server`,
`route_file_token`, `setup::wire_agent` and the Claude Code settings writer in
`install_hooks.rs`; the profile tests (`profile_tests` in `install_mcp.rs`,
`install_hooks.rs` and `setup.rs`) fail when the upstream shapes they rely on
move.

### `custom/codex-mcp-session`

Codex (0.177+) names its session on every `tools/call`: `_meta` carries
`sessionId` (the root thread, the `session_id` its hooks report) together with
`threadId`. The module `crates/ai-memory-mcp/src/native_session.rs` reads that
pair next to OpenCode 2's `ai.opencode/sessionID`:

- **Server.** `attach_native_session` uses it as the routing-only native
  session, so `session_id: "current"` and the per-session active-project
  pointer work for Codex. A bare `sessionId` without `threadId` is ignored.
- **Bridge.** rmcp moves a received `_meta` out of the request, so the bridge
  dropped it. `call_tool` now forwards only the native-session keys
  (`native_session::forwardable`), in either mode; the session-aware header
  still outranks them. No new flag: the Codex entry keeps `--no-session-id`.

Rows 4l2 and 6b of `docs/security-boundaries.md` list the adversarial tests.
Candidate for upstream. **On every upstream merge:** re-check
`attach_native_session` and the bridge's `call_tool`.

### `custom/grok-mcp-session`

**Server only.** `actor_session_header` drops an unfilled template (`{{…}}`,
`${…}`, `$NAME`) in `X-Memory-Actor-Session-Id`; the caller falls back to the
next session source, so the Grok sessions that send one literal no longer
share it. Row 4l2 of `docs/security-boundaries.md` lists the adversarial test.

The launcher variable and the Grok MCP header this branch also added were
removed by `custom/hook-session-argument`. An MCP entry that still has the
header is harmless: nothing sets the variable, so the server ignores it.

### `custom/hook-session-argument`

One way for any harness to name its session on MCP calls, with no launcher, MCP
header or per-session setup. The native `pre-tool-use` hook already receives
the live session id; for a harness that applies a hook's `updatedInput` it
answers with the same input plus `_ai_memory_session_id`.

- **Server.** `attach_argument_session` removes the argument from every call
  and uses it only when no header or `_meta` names a session. It knows no
  harness.
- **Hook.** `session_tool_input_reply` rewrites only ai-memory tools, never a
  truncated input, and carries no permission decision. Adding a harness is one
  arm in `names_session_through_tool_input`; it lists Grok only.
  Codex already names its session in `_meta` on every call.
- **Claude Code.** A stdio server keeps the `CLAUDE_CODE_SESSION_ID` it was
  launched with, so after `/clear` or `/resume` the session-aware bridge named
  a session that had ended (wrong `current`, wrong handoff source). Rewriting the
  call, as for Grok, made auto mode refuse every ai-memory call. The hook
  records `tool_use_id` -> session in `hook-state/claude-calls` instead, and the
  bridge looks up the same id (`claudecode/toolUseId` in `_meta`) and sends
  `ai-memory/sessionID` (`commands/claude_call_session.rs`). Under the
  profile `install-mcp` now writes the session-less bridge, like Codex's, and
  `setup` and the autowire replace the older entry instead of keeping it.
  Open sessions keep their old bridge until they are restarted.
- **Texts.** The server instructions, the snippet and the skills name Claude
  Code, Codex and Grok Build as clients that omit `workspace` and `project`:
  Grok followed the static-client rule and guessed the names.

It works however the harness is opened, and after `/new`, `/clear` and
`/resume`. Candidate for
upstream. **On every upstream merge:** re-check `call_tool`,
`caller_hook_session_id` and the hook's reply paths.

### `custom/grok-rule-scope`

Text-only change to the first-turn rule Grok loads from
`$GROK_HOME/rules/ai-memory-handoff.md` (`routing_skills/grok-handoff-rule.md`).
`custom/hook-session-argument` had told every other text that Grok omits
`workspace` and `project`; this rule still called it a static client and told it
to try `default` and the folder name first, so most sessions opened by listing
a guessed project instead of their own.

- **Scope.** Grok omits both names on every call about the current project and
  uses `session_id: "current"` after a compaction.
- **Without the hook** (untrusted folder, hooks off) an unscoped read answers
  from another project instead of failing. The rule checks
  `memory_status` -> `scope.resolved_by` before acting on a handoff, and only
  then reads the names from the marker, `.ai/.ai-memory.toml` included.
- **Installing.** The profile refuses Grok in `install-hooks` and
  `install-skills`. `upgrade` updates a copy that is already installed
  (`custom/upgrade-complete`); the first one is still copied by hand.

**On every upstream merge:** re-read the rule; no fingerprint pins it.

### `custom/handoff-to-agent`

The `handoffs.to_agent` column has existed since V02, but nothing wrote it and
no claim read it, so any harness consumed any baton. Now:

- **Begin.** `memory_handoff_begin` takes `to_agent` (a known harness; an
  unknown name is refused rather than stored as `other`) and echoes it.
- **Claim.** `accept_handoff_in_transaction` claims only when `to_agent` is
  NULL or the accepting agent, so the SessionStart claim, Grok's PostToolUse
  claim and `memory_handoff_accept` refuse alike.
- **Selection.** `startup_handoff` and the new `latest_open_handoff_for_agent`
  skip rows addressed to another harness, so a non-claiming SessionStart never
  shows them and they never shadow an unaddressed baton. `memory_handoff_accept`
  refuses a requested id addressed elsewhere by name. The accepting agent comes
  from the caller's recorded session; a caller with none takes only unaddressed
  rows. `memory_handoff_list` is unchanged and shows `to_agent`.
- **Docs and SDK.** `docs/usage.md`, row 4b2 of `docs/security-boundaries.md`,
  the TypeScript SDK (`toAgent`, schema snapshot, coverage, unit test) and the
  ownercode handoff skill block.

No migration. Candidate for upstream. **On every upstream merge:** re-check
`accept_handoff_in_transaction`, `open_handoff_for` and `memory_handoff_accept`.

### `custom/pages-all-runtimes`

Text-only change to the ownercode skill variants, following the operator's
memory policy: every runtime may now keep work pages, not only Claude's
session summary.

- **Pages.** Both `ai-memory-durable-pages` variants let the runtime write,
  patch, delete and restore pages: work notes, pitfalls and procedures under
  trial in `notes/`, and its own `sessions/<id>.md`. It names each page and the
  reason in the chat. Rules, decisions and "remember this" still go to the
  operator's own records; `scope: "profile"`/`"global"`, the curated
  namespaces (`concepts/`, `decisions/`, `gotchas/`, `_rules/`) and pinning
  stay off.
- **Bulk maintenance** (`memory_write_pages_batch`, `memory_consolidate`,
  `memory_auto_improve`, `memory_forget_sweep`) only on an explicit request;
  `ai-memory-learning-maintenance` no longer forbids `memory_auto_improve`
  outright and warns about `require_approval = false` instead.
- **Handoffs.** The handoff block states that no session claims at start
  (`claim_on_session_start = false`) and that Codex accepts only on an explicit
  request with the id. Grok's first-PostToolUse claim goes through the same
  `GET /handoff`, so that setting covers it too.
- Cursor mentions removed; Grok follows the Claude variants it reads.

### `custom/grok-handoffs`

Text-only change to the ownercode handoff block: Grok may now create a handoff
and accept one, both only when the operator asks; accepting takes the
`handoff_id` and only batons addressed to Grok or to nobody. It never cancels,
and orchestrated workers still only list.

The server tells Grok apart through its `pre-tool-use` hook
(`custom/hook-session-argument`), however Grok was opened. Where that hook does
not run (untrusted folder, hooks off) an addressed baton is refused with "this
session is other", and the block tells Grok to say so.

### `custom/windows-managed-run`

Fixes for `ai-memory run` on Windows, found with Grok. Upstream still has all
three; drop each one once it is fixed there.

- The launcher registered the checkout as `\\?\C:\...` while harness hooks
  report `C:\...`. From the second launch in a checkout on, the server compares
  the two as text and refused every event of the session, so its MCP calls had
  no identity. The launcher now sends the plain form, and each launch rewrites
  the stored folder, so existing workstreams repair themselves.
- The launcher acknowledges the Grok and Crush context packet right after the
  spawn, before the first hook links the session. The server took that state for
  a mismatch; it now admits the first session, with owner, agent and checkout
  still checked.
- A `.cmd` launcher cannot take the multi-line packet as an argument, and the
  spawn failed. The packet is now skipped with a notice.

### `custom/upgrade-restarts-service`

`ai-memory upgrade` on Windows no longer needs a manual `service stop` and
`service start`, nor any session closed:

- **Swap first, then restart.** The swap works while the host runs, so the host
  is restarted through the new binary only once that is in place, and only when
  it was running. A failed download or swap leaves it serving.
- **No fixed `.old`.** A session open since the previous upgrade still runs
  `ai-memory.old`, which Windows will neither delete nor replace, so the next
  upgrade failed with "Access is denied". It now takes the next free name and
  deletes the images nothing runs any more. Sessions are never terminated.

systemd and launchd units still need a manual restart.

### `custom/upgrade-complete`

With a `skills_profile`, `ai-memory upgrade` leaves nothing to do by hand
(module `crates/ai-memory-cli/src/commands/upgrade_profile.rs`). Without one it
behaves as upstream.

- **Backup first.** Once the release is downloaded and verified, the data
  (`/admin/backup`) and the executable are copied to
  `<data dir>-backups/<UTC time>-upgrade-from-<release>/`. If that fails, for
  example because the server is stopped, nothing is replaced; `--no-backup`
  skips it. A remote server's data is not copied.
- **Three kept.** After a successful upgrade only the newest three backups that
  `upgrade` made stay. It recognizes them by a marker file, so a directory made
  by hand is never deleted.
- **Skills and the Grok rule.** The replacement binary updates the profile's
  skills in the Claude Code, Codex and `~/.agents` roots, and the Grok rule,
  only where a managed copy is installed. Replaced copies go to
  `<data_dir>/skill-backups/`.
- **`upgrade --check`** prints the installed release, the fork's published one
  and the newest upstream one, and installs nothing.
- **Piped output.** The Windows host is started through WMI when the caller's
  output is not a terminal. Before, the host inherited the pipe, and
  `upgrade | findstr x` or an agent waited for as long as it ran.

The upgrade that installs this version is run by the previous binary: it
updates the skills and the rule, and makes no backup.

**On every upstream merge:** re-read `upgrade::run` and
`refresh_after_replace`, where the module is called.

### `custom/fork-release-tag`

Every fork release keeps upstream's version number, so the binary now carries
its own release tag. The release workflow passes it at compile time
(`AI_MEMORY_FORK_RELEASE`); a local build has none.

- `ai-memory --version` prints both: `ai-memory 3.7.4 (ownercode oc-v1.2.0)`,
  or `(ownercode, unreleased build)` for a local build.
- `ai-memory capabilities` adds `release` (`null` for a local build) and
  `base_version`.
- `ai-memory upgrade` compares the published tag with the binary's own: equal
  means "already up to date", anything else installs. A local build always
  installs. `--force` still reinstalls.
- `--version oc-v1.1.0` is taken as written (it used to become `voc-v1.1.0`).

## Fork releases

Upstream keeps `vX.Y.Z` (and `Cargo.toml` / `--version` stay on that number so
merges stay clean). This fork publishes its own tags in parallel:

| Fork tag | Upstream base | Notes |
|---|---|---|
| `oc-v1.0.0` | `v3.7.4` + Unreleased sync + `custom/codex-mcp-session` | First OwnerCode release line. Rebuild with `oc-release` (workflow_dispatch) to fill the upgrade mirror. |
| `oc-v1.1.0` | `v3.7.4` + Unreleased sync (same base) | Adds handoffs addressed to one harness, live session identity for Claude Code and Grok Build, work pages for every runtime, and the Windows managed-run fixes. |
| `oc-v1.1.1` | `v3.7.4` + Unreleased sync (same base) | `upgrade` on Windows works with sessions open and restarts the background host; the mirror keeps earlier releases and is published without a manual step. |
| `oc-v1.2.0` | `v3.7.4` + Unreleased sync (same base) | The binary carries its release tag: `upgrade` installs only when the published tag differs and accepts `--version oc-v…`; `--version` and `capabilities` show the release and the base version. |
| `oc-v1.3.0` | `v3.7.5` + its unreleased fixes (`7b2349d3d`) | Upstream sync: `ignore_paths` also judged from the directory a command ran in, cancelled MCP requests released by the bridge, backups that do not hold hook events, and no duplicate automatic handoffs. |
| `oc-v1.3.1` | `v3.7.5` + its unreleased fixes (same base) | The Grok rule and the ownercode skills follow the current scope and `oc-session:absorve`; the CLI builds on Linux again; the release workflow runs only pinned actions. |
| `oc-v1.4.0` | `v3.7.5` + its unreleased fixes (same base) | `upgrade` backs up first, keeps the newest three backups, refreshes the skills and the Grok rule, and has `--check`; `oc-ci` gates every release. |

Do not retag upstream `vX.Y.Z` on fork `main`. GitHub `origin` is
`OwnerCode/ai-memory` (transferred from `NetoMouraJs/ai-memory`).

### CI (`oc-ci`)

Workflow [`.github/workflows/oc-ci.yml`](.github/workflows/oc-ci.yml) runs on
every push to `main` and on demand for a branch
(`gh workflow run oc-ci.yml --ref <branch>`): format and clippy on Windows and
Linux, the whole test suite on both, the TypeScript SDK, `cargo-deny` and
gitleaks over the full history. `oc-release` refuses a new tag whose commit has
no green `oc-ci` run, so push `main`, wait for it, then push the tag.

It replaces the upstream workflows that cannot pass here (macOS runners, the
gitleaks license for organizations) without editing them.

**On every upstream merge:** compare `oc-ci.yml` with what changed in `ci.yml`
and `windows.yml`, and drop the `RUSTSEC-2026-0706` entry of `deny.toml` once
`git2` is 0.22.

### CD (`oc-release`)

Workflow [`.github/workflows/oc-release.yml`](.github/workflows/oc-release.yml)
runs on `oc-v*` tags (and `workflow_dispatch` with an existing tag). It:

1. Builds the Windows zip the same way as upstream `release.yml`.
2. Attaches it to a GitHub Release on that tag.
3. Publishes the static upgrade mirror on GitHub Pages:
   - `{base}/latest/tag` → e.g. `oc-v1.0.0`
   - `{base}/download/{tag}/ai-memory-windows-x86_64.zip`
   - `{base}/download/{tag}/ai-memory-windows-x86_64.zip.sha256`

The `github-pages` environment only accepts `main`, so a run started by a tag
ends by dispatching the same workflow on `main` with `pages_only=true`, which
publishes the mirror. Run that by hand when only the mirror failed:

```bash
gh workflow run oc-release.yml --ref main -f tag=oc-vX.Y.Z -f pages_only=true
```

A Pages deploy replaces the whole site, so each one stages the newest ten
`oc-v*` releases again, and `latest/tag` always names the highest version, also
when an older tag is rebuilt.

**Pinned actions:** every `uses:` names a full commit, like the upstream
workflows, and `actions.lock` lists the same pins
(`packaging::github_actions_are_pinned_to_full_commits`). To move one, edit the
workflow and its lock entry by hand: `gh actions-lock` (0.5.1) rewrites the
commits of every workflow as tags.

**One-time:** repo Settings → Pages → Source = **GitHub Actions**.

**Machine config** (`skills_profile = "ownercode"` already requires this):

```toml
release_base_url = "https://ownercode.github.io/ai-memory"
```

or `AI_MEMORY_RELEASE_BASE_URL` to the same value (no trailing slash). That host
is not `github.com`, so `upgrade` uses `/latest/tag` instead of the upstream
Akita API.

**Phase 1 proven** (2026-12-16): Release `oc-v1.0.0`, Pages mirror live,
`ai-memory upgrade --force` installed the fork zip (`build: ownercode`).

From the first release built with `custom/fork-release-tag` on:

```bash
ai-memory upgrade                      # installs only when latest/tag differs
ai-memory upgrade --version oc-v1.1.0  # a release still on the mirror
ai-memory upgrade --force              # reinstall the current one
```

Releases up to `oc-v1.1.1` carry no tag: their `upgrade` always reinstalls,
and `--version oc-v…` 404s there (it is rewritten to `voc-v…`).

Upstream `release.yml` stays untouched and still only fires on `v*.*.*`.

### Next phases (backlog)

Phase 1 (mirror + Pages + `release_base_url` + a successful
`ai-memory upgrade --force` from that mirror) is done. Remaining:

1. **Upgrade knows `oc-v…`.** Done: `custom/fork-release-tag`.
2. **GitHub latest without Akita.** If `release_base_url` is ever a
   `github.com/OwnerCode/…` URL, resolve latest from OwnerCode (today any
   `github.com` base still calls `akitaonrails/ai-memory`). Prefer keeping the
   Pages / non-`github.com` base unless this is needed.
3. **CI noise on the fork.** Disable or ignore upstream-only schedules that
   stay red (nix/CodeQL/secret-scan/sdk-ts-publish as unused); keep a small
   green gate that matters for OwnerCode, plus `oc-release`.
4. **Optional:** Linux (and later macOS) assets on the same mirror layout;
   document Scoop/local tap only if we actually publish them.

## Build cache

Keep **one** fixed Cargo output directory. Do not invent per-agent or
per-worktree `target/` trees (that is what blew past 80 GiB here and ~150 GiB
on Onetho before its shared caches).

| Name | Path | Use |
|---|---|---|
| **Normal** (default) | `<checkout>/target` | Everyday `cargo t` / `cargo build --release` / packaging into `target/dist-custom` |
| **Optional absolute** | `CARGO_TARGET_DIR` → e.g. `<checkout>/.ai/.local/build` | Same cache from another cwd; create the folder once; `.ai/` stays out of git |

Rules:

1. Prefer the default `<checkout>/target` unless a second checkout or sandbox
   forces an absolute `CARGO_TARGET_DIR` — then always the same absolute path.
2. Give rust-analyzer its own dir (`rust-analyzer.cargo.targetDir = true`) so
   save-triggered checks do not lock the Normal cache.
3. **Do not** `cargo clean` after routine builds or installs. Clean only at
   milestones: after an `oc-v…` tag/release packaging, when `target/` grows
   past a comfortable threshold (~20–30 GiB of stale `debug/` test binaries is
   plenty), or about weekly with
   `cargo clean-all --keep-days 7 <checkout>` (lists old target dirs; confirm
   before delete). Deleting the cache is safe; the next build regenerates it.
4. Companion crates (`companions/*/`) keep their own workspace `target/` only
   when you build them; the desktop Tauri app does **not** merge into the
   root cache. Clean those separately if they appear.

## Upstream sync log

- **2026-12-20** — `sync/upstream-v3.7.5-unreleased` merged `upstream/main`
  (`7b2349d3d`, v3.7.5 plus its unreleased fixes) onto fork `main`
  (`aef6c62ac`); previous merge-base `c1966f80c`. Content conflicts:
  `mcp_bridge.rs` (kept the fork's `_meta` handling, took upstream request
  cancellation), `hooks/src/router.rs` (kept the orchestrated session-start
  log, took the ledger append off the runtime), `docs/security-boundaries.md`
  (rows 4l2 and 6b ours, the others upstream) and `actions.lock` (upstream
  pins plus the `oc-release` entries). One silent conflict: the new upstream
  cancellation test builds `SessionAwareBridge` without the fork's `data_dir`.
  `routing_skills/`, the default config, the config keys and the database
  schema (118) did not change. `fmt`, clippy and the whole workspace suite are
  green except `packaging::github_actions_are_pinned_to_full_commits`, which
  `oc-release.yml` already failed. The ownercode profile was exercised on an
  isolated install with one data directory: oc-v1.2.0, the merge, then
  oc-v1.2.0 again. `release/3.8` not included.
- **2026-12-11** — `sync/upstream-unreleased` merged `upstream/main`
  (`c1966f80c`) onto fork `main` (`c267f4fbb`); previous merge-base
  `6f5757cac` (v3.7.4). Sole content conflict:
  `crates/ai-memory-cli/src/commands/hook.rs` — kept `InjectLevel` /
  session role+label and took upstream `RuntimeEnv` / query-suffix wiring.
  `routing_skills/` unchanged (fingerprints still pin v3.7.4). Profile
  checklist green: fingerprints, `profile_tests`, upgrade release-source
  refusal, `memory_install_self_routing` under install profile, inject-none
  front-door. `fmt --check` and clippy (`-D warnings`) on
  `ai-memory-cli` / `ai-memory-mcp` / `ai-memory-core` green. Broader
  `cargo test` on those crates: Antigravity hook failures under parallel
  load re-ran green serially (61/61 `antigravity_`);
  `shell_home_route_runtime_fixture_agrees` needs `sh` on PATH (local
  Windows residual, not a sync regression). `release/3.8` not included.
