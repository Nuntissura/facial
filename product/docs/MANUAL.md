---
file_id: facial-manual
file_kind: built_in_manual
updated_at: 2026-10-10
---

# FACIAL — Built-in Manual

<topic id="match-video-appearances" wp="WP-086" summary="Exact video appearance navigation and metadata corrections">

## Match video appearances

Person galleries expose explicit appearance loading and timestamp seek controls. Continue with the returned cursor while `has_more` is true, including after an empty filtered page. The `match_video` intent's `person_appearance_list` action accepts `person_id`, the current presentation's nonempty `media_key`, and the returned `person_cursor`; its results span that Person's media. `appearance_list` accepts a media key and `after_track_id`. Cursors are scoped to their inventory and stale Person revisions require a fresh first page. A gallery appearance seek selects its exact media and requests the stored timestamp through Viewer.

Select a video in Media and open its Viewer metadata panel. **Load appearances** reads the stored track inventory. Select a track and an exact timestamp row; selection does not move playback. **Seek to appearance** is the explicit playback action. Seeking preserves source PTS/timebase and verifies the source container before choosing its native playback profile. Matroska uses absolute source time; the avformat ISO-BMFF profile uses time relative to the container origin. Unsupported mappings reject the seek and leave Inspect exact appearance available. A changed profile reloads the media; ordinary playback retains its default profile. Changing the selected media or tab invalidates pending presentation. Playback preparation has a bounded timeout; retry from the currently selected video if it fails.

The editor displays metadata rows, with no face boxes over native video. Choose Assign Person, Reassign Person, Remove assignment, Ignore track, or Not a person, then **Preview track correction**. Assign requires the target Person ID; reassign requires source and target IDs; remove requires the source ID. Review the exact track revision, observation/exemplar/timestamp counts and reversible-row budget before **Confirm exact preview**. A changed selection requires a new preview. For a contaminated track, tick the exact observation rows and **Preview contaminated-track split**. Corrections use stored track membership, not the current playback cursor or visible row subset.

**Review contextual ranking** displays visual and context scores separately. Producers use folder, filename, confirmed cooccurrence, and explicitly supplied canonical capture-time/album records described below. Time and album comparisons use current operator-confirmed reference media; filesystem timestamps are not substituted. Context changes review order only; it does not assign a Person or authorize trust. Live snapshots containing this panel's context require the existing explicit sensitive-Match opt-in.

The receipt-backed `match_video` UI intent accepts `appearance_list`, `seek_appearance`, `inspect_appearance`, `correction_preview`, `correction_apply`, `split_preview`, `split_apply`, and `context_review`. All scoped actions require `media_key`, `track_id`, positive `track_revision`, and `timestamp: {pts,numerator,denominator}` from the stored inventory. Corrections additionally use `correction_action` (`assign`, `reassign`, `remove`, `ignore`, `not_a_person`) and the applicable `source_person_id`/`target_person_id`; split uses unique `split_observation_ids`. Apply repeats the preview's exact request with `confirmed: true` and `preview_token` set to its returned `preview_id`. A stale token, changed track, mismatched timestamp or over-limit correction is rejected; obtain a fresh preview. The live GUI must be running to apply UI intents. A seek receipt confirms a request to the existing Viewer, not completion of native playback.

The `match_video_appearances` inspector gate renders the actual metadata controls, checks exact scope and separately labelled scores, and rejects a render that initiates a seek. Its PNG/SVG/layout artifacts are synthetic fixtures and contain no operator identity data.

Inspect exact appearance explicitly pauses native playback and displays a source-verified frame at the selected track timestamp. Inspection is private Viewer imagery and is excluded from ordinary diagnostic receipts. Close inspection / resume previous playback resumes the previous native transport position; inspection does not claim native seek completion.

</topic>

<topic id="match-benchmark-capture" status="active" version="1" wp="WP-087" summary="Explicit bounded Match render benchmarking and raw sample analysis" updated_at="2026-09-30">

## WP-087 render capture

Set `FACIAL_MATCH_BENCHMARK_CONFIG` to an operator-prepared JSON file before launching the packaged GUI. The JSON is limited to 64 KiB, rejects unknown or duplicate fields, and must provide `schema_version: 1`, a safe unique `run_id`, `state` (`match_disabled`, `active_quiet`, `typical_face_edit`, or `pathological_1000_face_edit`), a full hexadecimal `git_commit`, `model_generation`, `schema_generation`, `fixture_generation`, `cache_state`, lowercase SHA-256 values for the input script, hardware manifest, and display profile, and `power_mode`. `admission_counts` (`match_workers`, `model_loads`, `match_index_queries`) and `admission_evidence` (`path`, `sha256`) are optional measurement inputs. Unknown counts stay unknown; a disabled capture can run diagnostically with null admission metadata, but its disabled gate remains pending until an independently verified receipt proves actual zero admissions across that completed run's full measurement interval. A pre-run config reference cannot prove a future interval.

The app prepares the run before its first paint, then records a 30-second warmup and a 120-second measurement. It writes only to `<workspace_root>/.facial/benchmarks/<run_id>.jsonl` with create-new semantics; existing filenames are refused. Each capture is limited to 100,000 frames, 20 MiB, and 16 KiB per JSONL record. A full queue, writer failure, early exit, or limit overflow marks the run invalid; samples are never silently dropped. The header hashes the actual running executable and records the compiled app version and `Cargo.lock` hash. Frame duration is eframe 0.27.2 `IntegrationInfo.cpu_usage` for the previous frame, which includes `App::update` and backend rendering but excludes vsync wait. Its timestamp is the monotonic observation at the next update, not a physical display-presentation timestamp. Acceptance requires a completed end record after the full measurement.

After a complete run, analyze it with `python product/scripts/analyze-match-render-samples.py --input .facial/benchmarks/RUN_ID.jsonl --gate-profile normal_typical --output .facial/benchmarks/RUN_ID-result.json`. Use `pathological_1000` for the 1,000-face gate. For the render A/B, create a JSON manifest listing the four raw captures in `match_disabled`, `active_quiet`, `active_quiet`, `match_disabled` order and run `python product/scripts/analyze-match-render-samples.py --ab-manifest .facial/benchmarks/RUNS.json --output .facial/benchmarks/RUNS-result.json`. Every run needs the same binary, hardware, display, fixture generation, cache state, input script, and power mode. Missing samples, any undersampled rolling window, a non-completed end record, missing independent full-interval admission proof for disabled runs, or an invariant mismatch invalidates the gate.

</topic>

<topic id="match-nonrender-benchmark" status="active" version="1" wp="WP-087" summary="Receipt-backed Match interaction timing and live governor snapshots">

## WP-087 interaction and runtime diagnostics

These are receipt-backed paths through the live packaged GUI; Settings and autocomplete require their exact existing UI context, while diagnostics requires the Match store to be ready. They do not open a window or change focus:

```text
facial-cli match_settings_manage_people
facial-cli match_editor_autocomplete --query TEXT --id MEDIA_KEY --expected-revision N [--target-id FACE_ID]
facial-cli match_runtime_diagnostics
facial-cli match_intent --action diagnostics
```

`match_settings_manage_people` acknowledges the existing Settings > Match > Manage people route only when that exact Settings surface is already visible; it does not navigate there. `match_editor_autocomplete` applies a query only in the already active editor, for the specified media and catalog revision, with the currently selected Face ID or an existing ready manual region when `--target-id` is omitted. Stale media, revision, or Face selection and unavailable UI context are rejected; neither command opens an editor or selects media implicitly. Autocomplete query, media key, target ID, and Person identity are not copied to its terminal result.

Applied Settings and autocomplete endpoint results include `duration_us`, `duration_scope`, `current_state_confirmed`, `rendered`, `result_count`, and `query_present`. The current scope is `ui_state_rendered_by_render_ui_excluding_backend_and_vsync`: it ends after the application render traversal, excludes backend rendering and vsync wait, and is not a physical display or presentation-latency measurement. A terminal receipt confirms this endpoint's rendered UI state only.

`match_runtime_diagnostics` reads the ready store owned by the same running GUI and returns a redacted `snapshot`. It does not initialize a second Match store or navigate the UI. Inspect `snapshot.execution.resource_budget` for configured ceilings, `resource_usage` for the current gauge, and `resource_telemetry` for `lifetime_id`, `scope`, `current_usage`, `peak_usage`, acquisition/replacement/release/preparation-release/pressure counters, and `overflow`. The nine usage axes are `admitted_items`, `queued_items`, `queued_bytes`, `cpu_inference`, `decoded_bytes`, `gpu_vram_bytes`, `worker_memory_bytes`, `surreal_writes`, and `vector_index_builds`. Telemetry scope is `governor_lifetime_including_warmup`; peaks and counters can include work before a particular benchmark interval. A changed lifetime, reset, or `overflow: true` makes the comparison unusable. The snapshot is a diagnostic observation, not proof that Match admission is disabled.

`match_intent --action diagnostics` returns the same ready GUI-owned public `snapshot` with `runtime_observation`: current usage, live stage/unclassified leases, runtime identity and monotonic capture time. It does not rotate the interval, navigate or refresh the UI. Use it for workload progress/drain observation while one `match_runtime_diagnostics` collector owns interval reads. The current observation excludes history and kernel execution evidence.

## Collect interaction samples

Use generated media and fictitious People in the fixture. Point the collector at the same workspace, API root, packaged GUI/CLI build, hardware manifest, and fixture manifest. It performs 20 warmup and 200 measured calls for the selected endpoint, then creates a JSONL capture under `<workspace_root>/.facial/benchmarks/`:

```text
python product/scripts/match-nonrender-benchmark.py collect-interaction --run-id RUN_ID --workspace-root WORKSPACE --api-root API_ROOT --facial-cli FACIAL_CLI --packaged-portable PORTABLE_EXE --hardware-manifest HARDWARE.json --fixture-manifest FIXTURE.json --endpoint settings_manage_people_acknowledgement
python product/scripts/match-nonrender-benchmark.py collect-interaction --run-id RUN_ID --workspace-root WORKSPACE --api-root API_ROOT --facial-cli FACIAL_CLI --packaged-portable PORTABLE_EXE --hardware-manifest HARDWARE.json --fixture-manifest FIXTURE.json --endpoint cached_autocomplete --query QUERY --media-key MEDIA_KEY --catalog-revision REVISION [--face-id FACE_ID]
python product/scripts/match-nonrender-benchmark.py collect-interaction --run-id RUN_ID --workspace-root WORKSPACE --api-root API_ROOT --facial-cli FACIAL_CLI --packaged-portable PORTABLE_EXE --hardware-manifest HARDWARE.json --fixture-manifest FIXTURE.json --endpoint match_people_10000_open --fixture-people-count 10000
python product/scripts/match-nonrender-benchmark.py collect-interaction --run-id RUN_ID --workspace-root WORKSPACE --api-root API_ROOT --facial-cli FACIAL_CLI --packaged-portable PORTABLE_EXE --hardware-manifest HARDWARE.json --fixture-manifest FIXTURE.json --endpoint operator_pause_feedback
python product/scripts/match-nonrender-benchmark.py analyze --input WORKSPACE/.facial/benchmarks/RUN_ID.jsonl
```

The raw `duration_us` measures monotonic caller-observed CLI-to-terminal-applied-receipt time; it includes command/receipt transport. One deadline covers both CLI execution and terminal receipt polling. The collector requires a canonical UUIDv4 action ID and matches the terminal receipt's action ID and kind to that request. Analysis reports caller timing separately from each endpoint's exact rendered `duration_scope`. Serialized calls cannot overlap, and endpoint duration cannot exceed its enclosing caller interval.

Existing `match_intent` actions `open_settings`, `open_people`, `pause_all`, and `resume_all` provide bounded render receipts. People opening ends after the current virtualized catalog is painted (`match_people_open_render_ui_excluding_backend_and_vsync`). Settings opening ends after its Match category and backdrop settle (`match_settings_open_render_ui_excluding_backend_and_vsync`). Pause/resume timing requires Settings > Match already visible and ends after the actual requested state is painted (`operator_pause_feedback_render_ui_excluding_backend_and_vsync`). Ordinary global pause/resume remains available from other surfaces without claiming rendered feedback timing. Navigation receipts retain their nested `navigation` object. A rejected queued rendered intent is cancelled before backend work begins; this does not cancel a database write already executing. Accepted Pause immediately fences new admission before waiting for the service or durable mutation. A failed or expired pause retains that admission hold until a successful durable Resume; Resume preserves playback/fullscreen holds and cannot release a newer accepted pause. Rendered Pause/resume receipts separately expose bounded, action-bound `operator_control` events and the existing nonrotating `worker_control` snapshot on the same process clock; these are parent admission/commit observations, not exact kernel timings.

The Settings collector reopens Settings > Match before every Manage people measurement, outside its timed interval. The separate `operator_pause_feedback` endpoint resumes and confirms rendered running state before each measured pause. Captures retain these context-setup receipts; failed or misattributed setup invalidates the run. This feedback measure does not prove the 250 ms stage-admission cutoff or 2,000 ms safe-unit deadline. The combined pause/route/safe-unit gate remains pending. The 10,000-People count flag is a declaration. The collector now requires canonical nonhidden counts, catalog revision, schema generation and store-session identity from independent same-GUI diagnostics before/after the run and from every actual rendered People receipt. Each page must materialize at most 256 rows. Missing evidence keeps the gate pending. The fixture file hash binds the supplied artifact; it does not attest catalog membership or prove immutability between observations. Autocomplete never substitutes `MediaSearch`.

Runtime diagnostics terminal receipts permit at most 1,982,464 bytes for five bounded 256-sample rings, 200 recent jobs, and fixed interval/envelope overhead. Reads reject excess bytes before JSON parsing. Individual benchmark JSONL records remain limited to 16 KiB.

A test-only fixture generator provisions a new or empty absolute workspace with 10,000 fictitious People and no media or Faces. Set `FACIAL_WP087_FIXTURE_ROOT` to that owned fixture directory, then invoke the canonical Cargo wrapper with the exact ignored test `match_store::tests::wp087_generate_10000_people_fixture` (`test --release --lib --locked --offline`, then `--ignored --exact --test-threads=1`). It refuses existing workspace contents, writes `wp087-people-fixture.json`, and closes the engine. Launch the same GUI against that workspace and independently read its canonical count/revision before measurement. This fixture is benchmark data and supplies no WP-082 heldout evidence or 1M-Face proof.

## Observe concurrent Match work

First arrange the real contract workload: Match indexing, Viewer playback, visible thumbnails, and navigation on the same packaged GUI. The collector is read-only; it does not create those jobs. Run:

```text
python product/scripts/match-nonrender-benchmark.py collect-concurrency --run-id RUN_ID --workspace-root WORKSPACE --api-root API_ROOT --facial-cli FACIAL_CLI --packaged-portable PORTABLE_EXE --hardware-manifest HARDWARE.json --fixture-manifest FIXTURE.json
python product/scripts/match-nonrender-benchmark.py analyze --input WORKSPACE/.facial/benchmarks/RUN_ID.jsonl
```

This captures a 60-second warmup and 600-second measurement by polling `match_runtime_diagnostics` from that same GUI, with a 2-second per-request deadline and approximately one-second target polling interval. The capture includes governor baseline/terminal evidence, per-series visible-work checkpoints and each newly observed successful sample once, plus persisted index-stage counts. Thumbnail and grid-navigation samples measure request-to-paint through the named UI endpoint and exclude backend rendering and vsync; playback samples measure request-to-raw-libvlc-clock confirmation and exclude physical presentation. Seek samples cover displacements of at least 1,000 ms from an available baseline; confirmation must differ by more than 500 ms from predicted natural clock progress. Shorter/no-op seeks and unavailable baselines are excluded, so this is not all-seek or decoded-frame latency proof. The analyzer checks series lifetime IDs, clocks, sequence continuity and ring coverage, pending/abandoned state, and the 600-second interval; it reports observed percentiles without inventing visible-work budgets. `index_stage_scope` is `persisted_asset_next_stage_counts`: these canonical persisted-asset counts include history/paused assets and do not represent active native operations. `indexing_progress_scope` is `canonical_all_index_jobs`, the canonical aggregate over every index job; the public `jobs` array is only a recent-200 diagnostic projection and is not used for throughput. Polling does not itself prove the required simultaneous workload, and visible-work budget verdicts remain pending until independently supplied. There is no `collect-saturation` command: a governor summary cannot substitute for executing the contract's combined pressure workload and supplying its independent visible-work verdicts.

Same-GUI diagnostics now return `runtime_evidence` on one process-local monotonic clock shared with visible-work samples. Each dedicated request rotates a governor interval with exact opening/closing usage, interval peaks, resource counters and sequence boundaries; ordinary snapshots do not consume intervals. Peaks start with leases already spanning the interval. Bounded numeric lease activity identifies admitted stage leases and explicitly excludes actual kernel execution. Native playback observations use raw LibVLC state and available clock values before public optimistic reconciliation, with player generations and numeric sequence/loss markers. The consumer rejects missing/interfering intervals, changed runtime/lifetime identities, overflow and uncovered ring loss. Lifetime peaks remain warmup-inclusive diagnostics. Interval ceiling evidence does not prove actual kernel workload, every required pressure axis, authoritative workload stop/drain, existing visible-work budget acceptance, or the shared database's hard deadline. Playback holds still prevent new automatic stages; indexing/playback proof must respect that policy.

Runtime evidence schema 2 adds a bounded `worker_control` ring on the same process clock. It records the parent request's original budget start, transport dispatch, identity-fenced replies/checkpoints, quarantine, observed owned exits, and bracketed playback/fullscreen CAS changes. These spans include transport and child work; they are not exact kernel timing. Hold event order does not imply CAS order, and operator pause plus unobserved raw Job reaping remain outside this producer. Missing events or overwritten sequences leave proof incomplete. The consumer retains schema 1 support and rejects a schema change within a capture or a header/checkpoint version mismatch.

Each capture uses a safe unique run ID and create-new output. Preserve an interrupted or invalid capture and use a fresh ID for a retry; do not treat it as a completed result. Run/resource captures report measurements only. They do not pass WP-082 calibration, WP-086 predecessor/performance proof, independent review, or the WP-087 package/release matrix.

</topic>

<topic id="match-shared-database-owner" status="active" version="1" wp="WP-086" summary="Shared-store modules, bounded queries and canonical commit recovery" updated_at="2026-10-01">

### Shared database owner and recovery

Media, CLIP and Match retain the application database at `<workspace>/.facial/media/surrealdb`. Its embedded engine runs in one hidden app-owned Rust child. Timeline retains its separate ledger root. The GUI and CLI self-host the owner before configuration or window startup; no separate database installation or foreground window is required.

Match database units carry their original admission deadline through lock wait, queries and commit. A timed-out owner is quarantined, and replacement waits for confirmed owned-process exit. Missing acknowledgement means `commit_outcome_unknown`, not a cancelled commit: atomic checkpoints include a durable operation receipt, and explicit recovery rereads the canonical receipt and job cursors before retry. Media has a separate transaction gate and foreground admission priority; a failed read is never treated as a successful favorite-toggle decision.

Lazy Match initialization yields to Media between queries and limits each background database request to two seconds. This does not bound the entire initialization or filesystem recovery; explicit recovery uses the foreground lane.

The `match_status` execution diagnostics include `database_owner`: owner ID, epoch, PID, lifecycle phase, queued request count/bytes, foreground waiters, timeout/unknown-outcome counts and unreconciled operations. When canonical reads are unavailable, status and public diagnostics expose parent-held owner state and holds with canonical mode/revisions explicitly unavailable. A redacted, non-authoritative journal retains up to 16 pending failure notes and reports evictions; these notes are not durable database records. These fields contain no SQL, Person names or face data. `database_owner_quarantined` blocks automatic Match admission; explicit Resume, Retry or Play reconciles canonical state and rereads job cursors before removing that hold or clearing pending notes. Other holds and an operator pause retain their own state. Failure recording remains pending if the database cannot acknowledge it; a missing acknowledgement never proves a durable failure record.

For missing database-owner replies, exact `FACIAL_DBOWNER_PHASE_TRACE=1` enables diagnostic stderr events in the hidden child. Each child emits at most 128 events containing only a closed phase name, monotonic elapsed microseconds, owner epoch and an optional validated operation ID. Default operation remains quiet. Tracing can affect timing and is not benchmark acceptance evidence. The package verifier requests this trace for Timeline initialization, writes a diagnostic manifest and retains failed verification exports at the exact path reported in stderr; successful exports are cleaned. Preserve the failed database for canonical reconciliation before retrying an unknown commit.

Engine isolation does not by itself prove Media responsiveness or the full-workload deadline: those remain measured acceptance gates. The protocol, client, process supervision and owner runtime are separate modules with thin Media and Match adapters; Cargo-crate extraction is reserved for the later Facial split.

</topic>

<topic id="match-explicit-cluster-review" wp="WP-086" summary="Caller-supplied review policy and candidate acceleration probe">

In Viewer video metadata, select **Cluster review member** rows and expand **Unnamed cluster review**. Supply the model generation, similarity threshold, minimum quality and minimum independent family count. Inputs have no defaults. **Review selected unnamed clusters** reviews exactly those Face IDs; it never assigns or names a Person or authorizes trust. Exclusion reasons and independent-family counts apply to the explicit selection, not the whole gallery.

Models can call `match_cluster_review --path REQUEST.json` without a live GUI. The JSON object requires `face_ids` (1–256 unique IDs), `model_generation`, `similarity_threshold` (finite, -1 through 1), `minimum_quality` (finite, 0 through 1), and `minimum_independent_families` (1–256). The request file is limited to 64 KiB. Results contain the requested IDs, model and identity/catalog revisions, cluster/family IDs and exclusions. Re-run the explicit review after relevant identity or model changes.

`match-acceleration-probe --manifest PATH --image PATH [--samples N]` probes a candidate configuration. Add `--cpu-only` to measure CPU preparation, inference and worker memory without loading CUDA; its report marks the candidate as not requested. Neither mode activates a candidate. Inspect the resulting diagnostics before making any separate activation decision.

For packaged CPU diagnostics, launch the GUI with `--background --match-cpu-benchmark-policy=baseline` or `--background --match-cpu-benchmark-policy=private_two_thread`. The fixed policy applies only to that process; ordinary launches use Baseline. Its diagnostic viewport uses a unique eframe app ID, disables window persistence and requests 1920x1080 logical pixels with Inter 19; physical pixels and DPI require live verification. Malformed or duplicate values and combination with `--media-label-benchmark` reject before service startup. `match_diagnostics` includes `cpu_policy_diagnostic`: selected policy, diagnostic-only status, `promoted: false`, and the last actual executor acknowledgement after a job iteration returns. A null acknowledgement means none was recorded; a retained worker/model/thread acknowledgement is historical and never a live thread count or process CPU ceiling. Playback/fullscreen holds, model-generation fences, resource admission and owned-worker exit remain active. This route does not establish sustained gain or promote the candidate.

Match's hidden worker self-hosts in the running executable. A portable GUI needs no
separate CLI executable for indexing; installed GUI and CLI runs use the same bounded
worker protocol before configuration, services or windows initialize. Public terminal
commands remain available through `facial-cli`.

Automatic model preparation uses separate supervised checkpoints for reading/hashing and for detector/embedder parsing, preparation and startup. Model reads advance by at most 4 MiB per request, with a 240 MiB combined declared artifact limit. Every request retains the two-second watchdog; holds prevent the next request. A timeout quarantines the worker and retry requires confirmed exit and a fresh worker. Probe diagnostics distinguish total preparation time from `max_prepare_unit_micros` and `preparation_units`; a long total does not extend any individual deadline.

The `match_cluster_review` inspector fixture renders the actual blank-policy controls and verifies that rendering cannot initiate review. This is synthetic UI proof, not clustering runtime proof.

</topic>

<topic id="match-canonical-media-context" wp="WP-086" summary="Explicit capture-time and album context acquisition">

`match_media_context_get --path REQUEST.json` reads stored review metadata. The closed JSON request is `{"media_key":"EXACT_MEDIA_KEY"}`. The response contains `review_only: true` and `context` (null if absent). A stored row exposes its original media fingerprint and revision; reading it does not certify that it matches the current file.

`match_media_context_replace --path REQUEST.json` explicitly replaces that media's review metadata. Supply `media_key`, raw lowercase SHA-256 `media_fingerprint`, and `expected_revision` (0 for creation; otherwise the revision just read). Optional `capture_unix_millis`, `time_window_millis`, and `album_ids` carry operator-supplied capture time and stable album IDs. A time window requires a capture time and a positive width; no implicit proximity window is inferred. Album IDs must be unique, sorted, nonempty canonical strings, at most 32 IDs of 256 bytes each. Both request files are bounded to 64 KiB.

The store rejects a stale revision or a fingerprint that does not match the canonical current media asset. To remove all context, submit the current expected revision with both time fields null and an empty album list; this records a new revisioned tombstone. These actions never change assignments, names, cannot-links or trust. Filesystem creation/modification times, arbitrary tags and indexing timestamps are not automatically reinterpreted as capture time or albums.

</topic>

<topic id="contents" summary="What Facial is, plus a quick-link contents list to every section">

## Contents

**What Facial is.** Facial is a desktop app for sorting and grading batches of
photos. You bring in a folder of images, pick the automatic checks you want (photo
quality, duplicate-finding, and — when switched on — face identity), press Run, and
the app scores every picture and can split the batch into keep / review / cull piles
for you. Its **Compare** tab can show folders side by side for human compare work.
Headless lane commands provide the model-safe way to split large folders across parallel
agents. It never changes your original files in the normal mode (it works on
copies), and it never opens external pop-up windows or OS file browsers. Most paths
are typed or pasted as text; the Compare tab also has an in-app folder picker that
stays inside Facial.

This manual has two halves. The first half is **for operators** — plain steps for
getting work done, one section per tab. The second half is a clearly separated
**reference part** for technical users and automation (the CLI, the command API, file
paths, recovery, and the like). If you just want to use the app, read the operator
half and ignore the reference half.

### Operator guide

1. [Start here (for operators)](#start-here-for-operators)
2. [The tabs at a glance](#the-tabs-at-a-glance)
3. [Media tab](#media-tab)
4. [Match tab](#match-tab)
   - [Match unnamed face groups](#match-unnamed-face-groups)
     - [Microsteps for people](#microsteps-for-people)
     - [Microsteps for models (LLM agents)](#microsteps-for-models-llm-agents)
5. [Timeline tab](#timeline-tab)
6. [Project tab](#project-tab)
7. [Quality & IQ tab](#quality--iq-tab)
8. [Identity tab](#identity-tab)
9. [Duplicates tab](#duplicates-tab)
10. [Run tab](#run-tab)
11. [Compare tab](#compare-tab)
12. [App settings](#app-settings-settings--app)

### Reference part (technical / automation)

13. [Reference: Headless CLI](#reference-headless-cli)
14. [Reference: File-based command + receipt API](#reference-file-based-command--receipt-api)
15. [Reference: AppStateSnapshot schema](#reference-appstatesnapshot-schema)
16. [Reference: Output & artifact paths](#reference-output--artifact-paths)
17. [Reference: Where errors & events appear](#reference-where-errors--events-appear)
18. [Reference: Failure recovery & rerun](#reference-failure-recovery--rerun)
19. [Reference: No-window safety rule](#reference-no-window-safety-rule)
20. [Reference: Identity model provisioning](#reference-identity-model-provisioning)
21. [Reference: Media browser automation](#reference-media-browser-automation)
22. [Reference: GUI inspector](#reference-gui-inspector)
23. [Reference: Timeline-ledger intake](#reference-timeline-ledger-intake)
24. [Reference: Clean media database baseline & recovery](#reference-clean-media-database-baseline--recovery)
25. [Reference: Match storage & indexing](#reference-match-storage--indexing)
26. [Reference: Match calibration & strict recognition](#reference-match-calibration--strict-recognition)
27. [Reference: Match search, identity exchange & recovery](#reference-match-search-identity-exchange--recovery)

In the in-app **Manual** tab, use the **Quick links** row at the top to jump to any
section.

</topic>

<topic id="match-storage-indexing" summary="Shared Match identity storage, resumable index state, status diagnostics, and recovery boundaries" wp="WP-081">

## Reference: Match storage & indexing

Match stores its typed identity graph, review operations, resumable index jobs, and
native 512-dimensional face vectors in Facial's existing embedded SurrealDB application
root. It does not launch a database service or create a second database engine. First-use
schema initialization runs on a named owned worker so app launch, dormant fullscreen
transitions, and Match-disabled operation do not trigger database DDL. The explicit
`match_status` command waits for that owned initialization attempt and returns one
deterministic ready result or a stable redacted error code; it does not detach a worker
that can be abandoned when the one-shot CLI process exits.

Use the convenience command `facial-cli match_status` or the raw backend command below
for a privacy-redacted diagnostic receipt:

```json
{"action_id":"match-status-1","kind":"match_status"}
```

The ready result reports schema and model generation, record counts, desired operator
mode, transient holds, resource use/budgets, HNSW configuration, bounded job lifecycle
and progress aggregates, canonical failure-code counts, and evidence from the last actual
HNSW planner execution. Failure writers accept only the closed Match code vocabulary;
unknown or tampered stored codes are reported only as `unknown`. Status intentionally omits
failure messages, media keys, embeddings,
face crops, and database handles. Entering the Media immersive Viewer
adds only the transient `immersive_fullscreen` hold; leaving it removes only that hold.
It never changes a persisted operator pause or revives a terminal job.

The per-media People projection cache is revision-filtered and capped at 4,096 rows.
Startup asks SurrealDB only for the newest matching rows with a database-side limit;
older cache misses use the explicit off-render warm path. Identity or catalog mutation
invalidates cached projections, and paint never performs that database lookup. Automatic
stage admission rejects zero accounting, enforces durable stage order, checks serialized
write bytes against the lease, and releases filesystem/resource leases on every outcome.

Index work is persisted by asset and stage (`discover`, `detect`, `align`, `embed`,
`persist`, `suggest`, `complete`). Restart recovery moves interrupted work to `paused`
when the operator mode is paused and otherwise to `retrying`. Async writes must carry
the current job, media fingerprint, schema/model generation, and identity/catalog
revision fence; stale work is rejected. Rebuilds remove regenerable detections,
embeddings, suggestions, strict-automatic assignments, and cached projections while
preserving People, Looks, operator-confirmed evidence, trusted authorization,
constraints, and operation history.

A still image is analysed in bounded steps of at most two seconds each (WP-089): one
step reads the image and finds its faces, and each further step embeds at most four
of those faces, so a group photo never needs more than one step can do. If a step
still runs over two seconds, only that image is marked failed with
`safe_unit_timeout`; Match retires that worker, waits for it to exit, starts a fresh
one and continues with the next image. Three such images in a row stop the job with
`safe_unit_timeout`, because that points at the machine rather than at one file.
Images larger than about 11 megapixels (width × height × 24 bytes above 256 MiB) are
not analysed and are counted as `decode` failures.
Loading the face models also runs in steps of at most two seconds. If one step runs
over (the first warm-up run of the face detector did on a busy machine), Match
retires that worker, waits for it to exit and loads the models again in a fresh one,
up to three times; the fourth timeout stops the job with `safe_unit_timeout`. A
database request that finds the shared database queue full (two requests already
admitted) waits for its turn within its own deadline instead of failing at once. Only
if the queue stays full past that deadline is it refused with
`database_owner_queue_bytes_limit`, before anything was sent to the database.
Opening Match never reads every face or every embedding at once: it rebuilds the
trusted-search index from the trusted-template members alone and fetches only the
rows they name. On a large library the embedding table could not be read in one
step, and Match failed to open with `match_store_initialization_failed`.

If `match_status` returns an incompatible schema marker or initialization error, stop
Match mutations and preserve the workspace database. Do not delete or rewrite the
shared store as a repair shortcut. Use the error receipt to diagnose the exact schema
or engine mismatch before migration. Ordinary media browsing and manual reads remain
separate from automatic Match-stage admission.

</topic>

<topic id="match-calibration-strict-recognition" summary="Fail-closed Match calibration verification, strict activation binding, and evidence recovery" wp="WP-082">

## Reference: Match calibration & strict recognition

Match strict recognition searches only independently authorized, operator-confirmed,
high-quality templates that belong to an explicit Look. Candidate generation uses the
trusted-only HNSW index, then exact F32 cosine reranking. The final result is one Person
while retaining the winning Look and observation; no Person-wide centroid is used.
Automatic commits additionally require the frozen model generation, calibration
generation, gallery-envelope hash, quality threshold, similarity threshold, different-
Person runner-up margin, and cannot-link checks. A mismatch produces a suggestion or an
unidentified face, never a permissive fallback.

The portable protocol is
`governance/validation/wp-082-match-calibration-v1.yaml`. Evaluation media and manifests
remain outside the repository under an operator-selected `FACIAL_MATCH_EVAL_ROOT`. Verify
a completed evidence set with:

```text
facial-cli match_calibration_verify --contract governance/validation/wp-082-match-calibration-v1.yaml --eval-root DIR
```

The verifier accepts only bounded regular files reached through evaluation-root-relative
paths, opens and hashes every referenced fixture through a stable handle, checks exact
lowercase SHA-256 identities, and reconstructs the manifest graph and acquisition closure.
It requires the exact predeclared probe/pair outcome matrix and derives effectiveness and
error state from immutable terminal pipeline outcomes; candidate-authored `effective` or
`error` flags are rejected. It recalculates exact one-sided 95-percent Clopper-Pearson
bounds and compares the recorded metrics exactly. Its receipt redacts the evaluation root,
fixture paths, raw outcomes, and non-canonical identifiers.
Missing evidence, traversal/symlink input, hash drift, partition/gallery leakage, reused
spent evidence, correlated trials, incomplete hard slices, an undersized denominator, a
metric mismatch, or a missing independent review returns `status: error`, verifier
`verdict: fail_closed`, and a nonzero process exit.

The repository artifact intentionally remains `protocol-defined-results-pending` until
the real held-out manifests, 10,000-Person aggregate gates, 3,000-Person slice gates, and
scale results exist. This is an expected fail-closed state, not a reason to edit the
verifier or lower thresholds. Strict activation also remains disabled until the durable
WP-084 correction/shadow-review path and the WP-087 integrated release gate are ready.
To recover from a failed verification, use the stable `failure_codes` in the redacted
receipt, repair or regenerate the named external evidence, update its declared hashes and
independent review, and rerun the same command. Every signed completed evaluation issues a
private spend-only capability, including statistically failing candidates; a successful verifier
also issues a non-deserializable activation claim bound to the complete evidence/review digest
and exact live trusted-gallery composition. The schema-v5 Match store consumes observed People
and acquisitions before any later activation check. Its trusted HNSW is rebuilt from the full
membership-id-sorted source under seed zero and emits a content-bound build receipt that the
activation and strict write path recheck. Candidate-provided replay history is never the
activation authority. Gallery, Look, trusted-template, model, rebuild, or reassignment drift
invalidates activation before mutation. Never activate from self-authored aggregate results
without the raw-outcome and manifest reconciliation pass.

</topic>

<topic id="match-search-exchange-recovery" summary="Stable-ID Person search, bounded versioned identity exchange, optional sidecar XMP, and distinct rebuild/clear recovery" wp="WP-085" ingestable="true">

## Reference: Match search, identity exchange & recovery

Media search accepts stable-ID `person:` filters without changing its existing AND
grammar. Type a partial Person name or alias after `person:` and choose an autocomplete
row so Facial inserts the stable ID; completion remains available while that unfinished
filter has no membership results. Display names are never silently treated as identity.
Multiple additive Person filters all have
to match. `!person:PERSON_ID` and `-person:PERSON_ID` remove any media assigned to that
Person. The raw query and mode persist with the Media tab. Match Person tabs refresh
their canonical assignment inventory and Person name on activation and after restart.
A cached viewport remains visible while the asynchronous refresh completes; the visible
page is not the search or action authority.

Facial's authoritative portable identity format is canonical plain JSON v1. It contains
stable People, aliases, Looks, explicit Look/Unsorted placement, trusted-reference
authorization and eligibility evidence, normalized face regions, exact suggestion /
strict-automatic / operator-confirmed provenance, constraints, correction dispositions,
typed operation history, portable roots, and model/schema manifests. Embeddings, crops,
vector indexes, jobs, and cached projections are excluded. ZIP/TAR/compressed bundles
are not accepted. Import first performs a bounded dry run and validates bytes, strings,
nesting, entity/reference counts, canonical paths, stable-ID uniqueness, live graph
references, schema, and SHA-256 before any Match write transaction. Root relocation is
explicit: map every source stable root ID to an existing canonical destination directory.

Optional IPTC/MWG interoperability writes only `.xmp` sidecars after an exact preview.
It never writes original image/video bytes and does not claim that XMP can represent the
full Facial identity graph. Unsupported XMP properties are reported in preview warnings;
face rectangles must have positive width and height and remain inside normalized bounds.

`rebuild_match_analysis` is the ordinary repair operation. It removes only declared
regenerable Match analysis and preserves operator-owned People, aliases, Looks,
memberships, manual regions, confirmed assignments, constraints, trusted authorization,
history, configuration, and raw media. `clear_all_match_data` is intentionally separate:
its preview must first create and independently re-read a versioned recovery bundle, then
returns a token bound to the unchanged full Match state and that exact bundle. Clear-all
removes Match state only; it never deletes raw media or non-Match tables.

No-context models submit the typed live-GUI intent as JSON and wait for the same receipt
to advance from `accepted` to `applied` or `rejected`. Preview/dry-run results supply the
exact digest/token echoed by the apply request. Examples (replace paths, IDs, digests,
tokens, and relocation roots with the latest receipt values):

```json
{"action_id":"match-export-preview-1","kind":"match_maintenance","action":"identity_export_preview"}
{"action_id":"match-export-1","kind":"match_maintenance","action":"identity_export","path":"D:/exports/facial-identity-v1.json","expected_digest":"<64-hex-preview-digest>","confirmed":true}
{"action_id":"match-import-dry-run-1","kind":"match_maintenance","action":"identity_import_dry_run","path":"D:/exports/facial-identity-v1.json","relocations":{"match-root-id":"D:/relocated-media"},"conflict_policy":"reject"}
{"action_id":"match-import-1","kind":"match_maintenance","action":"identity_import","path":"D:/exports/facial-identity-v1.json","relocations":{"match-root-id":"D:/relocated-media"},"confirmation_token":"<dry-run-plan-token>","conflict_policy":"reject","confirmed":true}
{"action_id":"match-import-rollback-dry-run-1","kind":"match_maintenance","action":"identity_import_dry_run","path":"D:/facial-data/api/match-recovery/pre-import-recovery.json","relocations":{"match-root-id":"D:/relocated-media"},"conflict_policy":"replace"}
{"action_id":"match-import-rollback-1","kind":"match_maintenance","action":"identity_import_rollback","path":"D:/facial-data/api/match-recovery/pre-import-recovery.json","relocations":{"match-root-id":"D:/relocated-media"},"confirmation_token":"<rollback-dry-run-plan-token>","conflict_policy":"replace","confirmed":true}
{"action_id":"match-xmp-export-preview-1","kind":"match_maintenance","action":"xmp_export_preview","path":"D:/exports/media-a.xmp","media_key":"media/a.jpg"}
{"action_id":"match-xmp-export-1","kind":"match_maintenance","action":"xmp_export","path":"D:/exports/media-a.xmp","media_key":"media/a.jpg","confirmation_token":"<xmp-preview-token>","confirmed":true}
{"action_id":"match-xmp-import-preview-1","kind":"match_maintenance","action":"xmp_import_dry_run","path":"D:/exports/media-a.xmp"}
{"action_id":"match-xmp-import-1","kind":"match_maintenance","action":"xmp_import","path":"D:/exports/media-a.xmp","confirmation_token":"<xmp-import-preview-token>","confirmed":true}
{"action_id":"match-rebuild-preview-1","kind":"match_maintenance","action":"rebuild_match_analysis_preview"}
{"action_id":"match-rebuild-1","kind":"match_maintenance","action":"rebuild_match_analysis","confirmation_token":"<state-bound-preview-token>","confirmed":true}
{"action_id":"match-clear-preview-1","kind":"match_maintenance","action":"clear_all_match_data_preview","path":"D:/recovery/pre-clear-facial-identity-v1.json"}
{"action_id":"match-clear-1","kind":"match_maintenance","action":"clear_all_match_data","path":"D:/recovery/pre-clear-facial-identity-v1.json","confirmation_token":"<state-and-bundle-bound-token>","confirmed":true}
{"action_id":"match-clear-restore-1","kind":"match_maintenance","action":"restore_recovery_bundle","path":"D:/recovery/pre-clear-facial-identity-v1.json","relocations":{"match-root-id":"D:/relocated-media"},"confirmation_token":"<recovery-bundle-restore-token>","confirmed":true}
```

### XMP import is staging, not identity import

`xmp_import` parses a bounded MWG sidecar but applies zero Match rows and zero
identity truth. Its terminal `applied` receipt at
`<api_root>/receipts/<xmp-action-id>.json` is the durable staging artifact. Read
`result.staged_regions` and `result.next_action_contract`; XMP `face_id`, `person_id`,
and `name` values are interoperability hints only. The receipt also names its own
`staging_artifact.receipt_relative_path`, so a no-context model can reopen the exact
staged set after restart or workspace relocation. Original media rows and bytes remain
untouched.

For each staged region, use this concrete route:

1. Choose the canonical media key that the sidecar belongs to. The sidecar path does
   not authorize Facial to guess that key. Run
   `facial-cli match_intent --action open_media_faces --id ROOT_RELATIVE_MEDIA_KEY`
   and wait for its terminal receipt.
2. Choose an existing canonical Person from `open_people`, or create one with
   `facial-cli match_intent --action create_person --name "Person name"`. Never treat
   the staged XMP Person ID or name as a Match assignment. Omit `person_id` if the new
   manual face should remain unassigned.
3. Submit one `match_correction` with `action: "manual_face"` for that staged region.
   Map the region's four `bounds_normalized` values to `left`, `top`, `width`, and
   `height`. Fill `media_fingerprint`, `source_width`, `source_height`,
   `exif_orientation`, schema/model generation, catalog revision, and any selected
   Person revision only from the fresh `open_media_faces` terminal result. Use an
   empty `face_ids` list and empty `face_revisions` map. The copyable manual-face
   envelope in **Match corrections and Edit faces** shows the exact typed shape.
4. Wait for that correction's terminal `applied` receipt before considering the one
   region mapped. Refresh `open_media_faces` before the next correction because the
   prior correction may have advanced the catalog or Person revision fences.

Recovery is receipt-first. After restart, reopen the same terminal XMP receipt and
continue only the regions whose later manual-face action IDs do not already have
terminal `applied` receipts. If Facial crashed after writing the terminal receipt but
before its audit copy, startup reconstructs `intents/applied/<xmp-action-id>.json` from
the authoritative receipt without parsing or applying the sidecar again. If the XMP
receipt never reached `applied`, do not use a partial or accepted result: rerun
`xmp_import_dry_run`, submit `xmp_import` with its fresh token and a new action ID, and
then use the new applied staging receipt. A rejected or stale manual-face correction is
retried with a new action ID and fresh `open_media_faces`/Person revision fences; the
XMP staging receipt itself remains reusable because it contains no Match truth.

Recovery rules: never substitute database deletion for a failed preview; never reuse a
token after Match state changes; never use `replace` conflict policy without inspecting
the dry-run destructive counts; preserve the recovery bundle until a fresh-workspace
restore and independent derived-analysis rebuild have both been verified.
Before any mutating import, rollback, rebuild, clear, or restore, use **Pause all** and
wait until Match reports no active or pending index workers. The apply command verifies
both the persisted `operator_paused` desired mode and the settled worker state; an idle
runtime that is still set to Running is not sufficient. Maintenance fails closed without
cancelling workers, and clear-all preserves the paused desired mode across restart. After
any Match state change, discard prior previews and tokens and generate fresh ones against
the new state.

</topic>

<topic id="timeline-ledger-intake" summary="Isolated SurrealDB source intake for provider-neutral timeline research" wp="WP-077">

## Reference: Timeline-ledger intake

`facial-cli timeline-ledger` is an isolated, headless research-intake boundary for
timeline projects. It discovers a project by walking upward from `--project-root`
until it finds `timeline-maintenance.yaml`, then stores its state in the portable
project-relative `.facial/timeline-ledger/` directory. Timeline and media state use
separate namespaces/roots within Facial's embedded SurrealDB architecture.

```text
facial-cli timeline-ledger init --project-root PATH
facial-cli timeline-ledger doctor --project-root PATH
facial-cli timeline-ledger status --project-root PATH
facial-cli timeline-ledger list-sources --project-root PATH [--job-prefix JOB-PREFIX]
facial-cli timeline-ledger propose-source --project-root PATH --job JOB-ID --url HTTPS-URL --source-kind official-group|official-agency|broadcaster|venue|brand|platform
facial-cli timeline-ledger propose-source-batch --project-root PATH --job-prefix JOB-PREFIX --source-kind KIND --url HTTPS-URL [--url HTTPS-URL ...]
```

Workers submit only the bounded command arguments. The application fetches an HTTPS
source, stores the raw capture, and creates proposal or rejection audit records itself.
The batch form accepts at most 1,000 repeated `--url` arguments, reuses one database/client
session, and derives stable numbered job IDs from the validated prefix; it never accepts a
worker-authored manifest or ingestable file.
`list-sources` is the read-only coordinator surface for reconciling captured intake; its
optional prefix filter never promotes a capture or writes canonical vault state.
This command never writes a canonical timeline fact or an Obsidian projection; a
coordinator validates and promotes evidence through the timeline workflow. Use
`doctor` before a maintenance run to confirm the anchor, engine, and isolated state
root. Rejections are expected outputs for invalid or unreachable sources and remain
auditable.

SurrealDB runs inside `facial.exe` and `facial-cli.exe`; the installer does not need
or launch a separate database server. Each canonical release refreshes to the newest
stable SurrealDB version allowed by `product/Cargo.toml`, records the exact embedded
version in `product/Cargo.lock`, and smoke-tests ledger initialization from the
compiled setup payload before publication.

</topic>

<topic id="clean-media-database-baseline" summary="Audit, preserve, retire, initialize, diagnose, and recover Facial media database state without consulting legacy files" wp="WP-079" updated_at="2026-08-22">

## Reference: Clean media database baseline & recovery

Facial uses one embedded SurrealDB application store at
`<workspace_root>/.facial/media/surrealdb`, identified by the sibling
`<workspace_root>/.facial/media/engine.json`. Historical
`media_metadata.json`, `media.redb`, `inventory.redb`, and `clip_index.redb`
files are not runtime inputs: Facial neither imports nor renames them.

Use the WP-079 tool only with Facial and `facial-cli` closed. Run the commands
from the repository root or the installed Facial folder; setup ships the exact
tool under `product/scripts/`, while its isolated regression suite remains
repository-only and is not included in an installed product tree. The standalone
portable executable does not carry external operator scripts, so pair it with a
repository checkout or an installed copy before performing retirement. Audit
mode is read-only and prints a machine-readable inventory. Execute mode refuses
running Facial processes, reparse points, unmarked or ambiguous current
stores, and an unspecified Timeline boundary. Exact database targets, both
recovery copies, and an anchor-verified Timeline project use content SHA-256.
Raw media, thumbnail state, and unrelated `.facial` state use a compact
metadata-tree SHA-256. Directory records contain relative path/type; file
records additionally contain size, UTC creation/write ticks, and attributes.
Audit binds that digest into its token; Execute recomputes it
before any move and after quarantine. It does not reread protected file content
or emit one manifest row per protected file. If the selected workspace has no
Timeline ledger, say that explicitly with `-NoTimelineLedger`.

All seven exact current/legacy candidate paths are checked again after each
long protected-tree scan, including candidates that were absent during Audit.
Execute moves `engine.json` before the SurrealDB directory; if Facial races a
retirement attempt, the missing marker makes startup fail closed instead of
recreating the just-moved store. A ready manifest is written only after every
exact candidate path is absent at the final reconciliation gate.

```powershell
$audit = powershell -ExecutionPolicy Bypass -File product/scripts/retire-legacy-media-db.ps1 -Mode Audit -WorkspaceRoot PATH -NoTimelineLedger | ConvertFrom-Json
powershell -ExecutionPolicy Bypass -File product/scripts/retire-legacy-media-db.ps1 -Mode Execute -WorkspaceRoot PATH -NoTimelineLedger -RunId SAFE_ID -AuditToken $audit.audit_token
# Or replace -NoTimelineLedger in both commands with: -TimelineRoot ANCHORED_TIMELINE_PROJECT
```

If Audit finds a legacy-named file, its filename alone is not treated as proof
of ownership. Inspect its recorded path, size, and SHA-256 first; Execute then
requires the additional `-ApprovePathOnlyLegacyFiles` switch. The tool never
deletes or initializes a database. It first creates a verified cold copy and
then moves the original into a separately verified quarantine below:

```text
<workspace_root>/.facial-media-retirement/<run-id>/manifest.json
<workspace_root>/.facial-media-retirement/<run-id>/cold-backup/
<workspace_root>/.facial-media-retirement/<run-id>/quarantine/
```

This dedicated sibling archive is outside both normal media discovery and every
installer cleanup target. Full reset and uninstall may delete only the exact
`%LOCALAPPDATA%\Facial\.facial` directory and the exact
`%LOCALAPPDATA%\Facial\config\default.json` file. They remove `config` or the
`Facial` data root only when that directory is empty. Unknown siblings, raw files,
configured workspace roots, and `.facial-media-retirement` are preserved. A
cleanup also refuses every target when that target or any existing lexical
ancestor is a junction, symbolic link, or other reparse point, so an elevated
delete cannot escape through a user-controlled `%LOCALAPPDATA%` path. A
relocated workspace's exact `.facial` child is offered separately with a default
of Keep; the workspace root itself is never a deletion target. Relocated cleanup
also rejects the workspace root, its `.facial` child, or any existing ancestor
segment when it is a reparse point.

When a newer setup removes a registered 0.1.7 installation, it first verifies
`InstallLocation` and `UninstallString` from the same exact registry key/view and
accepts only `InstallLocation\unins000.exe` inside the appropriate trusted root.
It atomically holds the entire default data directory at
`%LOCALAPPDATA%\Facial.wp079-data-dir-hold`, runs the predecessor silently, and
restores the complete directory in a `finally` boundary before deleting either
exact current app-owned target. If setup reports a restore error, do not delete
the named hold or rerun cleanup over it. If `%LOCALAPPDATA%\Facial` is absent, the
hold is the complete recoverable directory; if both paths exist, preserve both
and inspect the destination collision before attempting any recovery move.

Only a manifest with `status: ready-for-clean-initialization` authorizes the
next step. A normal new Facial/CLI process creates the replacement store. With
the GUI closed, diagnose the exact component counts and marker through:

```text
facial-cli media_db_status
```

`clean_user_state: true` means notes, tags, label assignments, favorites,
operator settings, inventory generations/staging, and CLIP embeddings are all
zero. A fresh store has two internal settings rows for the current color-label
schema and catalog. They are reported separately as `settings_internal` and do
not count as imported user state; the recognized predecessor-catalog key is
also classified as internal if it exists in an older SurrealDB store. The
receipt also carries the canonical store path and the parsed engine marker.

Recovery is intentionally supervised. Never overwrite a live store and never
delete the cold backup as part of retirement. If rollback is needed, keep
Facial closed, verify the manifest hashes, confirm both live `surrealdb` and
`engine.json` are absent, and restore that exact pair from one preserved copy.
The separate Timeline ledger, raw media, thumbnails, and unrelated state are
not rollback sources and must remain untouched.

</topic>

<topic id="start-here" summary="The simplest end-to-end path for a new operator, in plain steps">

## Start here (for operators)

This is the shortest path from a folder of photos to sorted results. Follow it once
and you will understand how the whole app fits together.

1. **Set an output folder.** Open **Settings → App**. In the **Copy output folder**
   box, type or paste a folder path and click **Set**. This is where the app will
   save the pictures it works on and the results it produces. Nothing else in the app
   will run until this is set, so do it first.

2. **Import your images.** Go to the **Project** tab. Open the **Import images**
   section, click into the big box, and type or paste the location of your photos —
   one per line. You can point to a single picture or to a whole folder. Click
   **Import images**. (There is no "browse" pop-up anywhere in this app — you always
   type or paste the path.) Your originals are left untouched; the app works on
   copies.

3. **Pick what to check.** Decide what you want the app to do and tick the matching
   checks on the right tab:
   - **Quality & IQ** tab — grade photos for sharpness, exposure, composition, and an
     overall quality score.
   - **Duplicates** tab — find exact copies, look-alikes, and burst/blink runs.
   - **Identity** tab — confirm a face is really the person you care about (this one
     needs you to switch on the face-recognition engine first; see the Identity tab
     section).
   - Ticking a box just *selects* the check — nothing runs yet.

4. **Run.** Go to the **Run** tab. Check the **Selected features** line shows
   the checks you ticked, then click **Run selected features**. Watch the **Run
   summary** fill in, line by line, as each check finishes.

5. **Review and sort.** Still on **Run**, scroll to **Sort run into folders**
   and click **Sort now**. The app copies your photos into three piles — **keep**,
   **review**, and **cull** — inside your output folder. Nothing is moved or deleted;
   sorting only copies.

6. **Review visually.** Use the new **Media** tab for fast browsing and bulk file actions:
   filter images/videos, select groups, and run Open / Copy / Paste / Delete from
   right-click menus or shortcuts.

7. **Eyeball them.** Use the **Compare** tab any time you want to *look* at pictures
   instead of scoring them — open folders side by side and flip through them to make
   your own call. Headless lane commands support parallel model work over massive folders.

That is the whole loop: output folder → import → tick checks → Run → sort → Media/Compare.

</topic>

<topic id="tour" summary="A one-line plain-language description of each of the ten tabs">

## The tabs at a glance

Ten tabs run across the top of the app, in this left-to-right order: Media, Match,
Timeline, Project, Quality & IQ, Identity, Duplicates, Run, Compare, Manual. Here is what each
one is for, in one line, so you know where to go.

- **Media** — the front page: a book-style media browser with a Library panel,
  Viewer panel, folder navigation, labels/tags/notes, favorites, full controller
  support, and name/fuzzy/semantic search.
- **Match** — opt-in People galleries, uncertain suggestions, unidentified media,
  and explicit background indexing progress without prompts during Media browsing.
- **Timeline** — browse K-pop groups and members, canonical public-activity events,
  planned schedules, linked media and evidence, and clearly separated research intake.
- **Project** — name the job, import your photos, and list the people (models) you
  are sorting for.
- **Quality & IQ** — tick the automatic photo-grading checks (sharpness, exposure,
  composition, overall quality).
- **Identity** — switch on the face-recognition engine and tick identity checks that
  confirm whether a face is the right person.
- **Duplicates** — tick the checks that find exact copies, look-alikes, and burst /
  blink runs.
- **Run** — the "go" button: run your ticked checks, watch results, and sort
  a finished batch into keep / review / cull.
- **Compare** — view folders side by side for human compare work.
- **Manual** — this guide, with quick links to jump to any section at the right end
  of the tab row.

The header **Settings** button beside **Refresh** opens the unified settings window.
Its **App** category sets paths, theme, and text size and exposes Advanced / Debug.

</topic>

<topic id="media-tab" summary="Media tab — the book-style media browser front page">

## Media tab

### What it is

The Media tab is the front page of the app: a persistent folder-tab strip above a
media browser that reads like an open book. The left side is the **Library panel**: folder navigation plus the
virtualized thumbnail overview. The right side is the **Viewer panel**: the selected
image or video, its playback controls, and its metadata outside fullscreen. Those are
the canonical names used in the app, code, diagnostics, and this manual. The Library
panel starts with large **500-point thumbnails** and filenames hidden. Thumbnail images
and the full Viewer are borderless. The tags and notes
editors are also borderless, using a slightly darker recessed fill to remain
obviously editable. Drag the **Library / Viewer split** handle to resize them; press **Tab** to
collapse the Viewer into a **full-window thumbnail wall** and Tab again to
bring the book back. Everything works with mouse, keyboard, or a game
controller.

Each folder tab is a separate viewport over the same media database. It preserves its
folder, selected item(s), cursor, search and filter, search scope, sorting, thumbnail
layout, Library scroll position, and staged folder-navigator location. Use **+** or
**Ctrl+T** to choose
a folder for a new tab, **Ctrl+Tab/Ctrl+Shift+Tab** to move between tabs, and
**Ctrl+W** or the tab close control to close one. Note that **+** and **Ctrl+T** open the
folder browser first — the tab appears when you commit a folder with **Open in new tab**.
Commands sent while that browser is still capturing its blurred backdrop are accepted
rather than rejected, and a failed commit closes the browser and states why instead of
leaving you behind the blur.
Not every tab is a folder: the **★ Favorites** tab is a collection built from the
metadata database (see [Favorites and panels](#favorites-and-panels)).
Switching tabs immediately restores
its last-good inventory while an asynchronous reconciliation scan checks for changes.
That restore now also republishes the tab's last grid order, so the thumbnails are on
screen in the same frame instead of blanking while the order is recomputed, and it works
even for a folder whose previous scan was interrupted or hit an unreadable subfolder.
On a cache hit, the activation receipt is returned before filesystem reconciliation
starts. `media_tabs --action list` reports `activation_restore` and `reconciliation`
as structured fields: `cold_scan_started_on_activation=false` proves the activation
did not launch a cold walk, while `reconciliation.pending=true` proves the mandatory
background revalidation was scheduled rather than omitted.
Tab changes are committed to the shared Media database before the visible viewport
changes. If a stored tab document is corrupt, Facial starts with one safe tab and keeps
the rejected raw value under the `media_tabs_v1_rejected` recovery key; a later clean
save does not erase that recovery copy. If that separate recovery write fails, Facial
leaves the corrupt primary value untouched, disables automatic tab persistence for that
session, and reports `persistence_blocked: true` in Media diagnostics. Repair the
workspace database or switch to a writable workspace before changing tabs you need to
retain, then restart Facial; it will retry recovery before permitting persistence.

### Browsing

- **Choose a folder** with the Browse button, by pasting a path, by clicking a
  breadcrumb segment or folder row, or from the Favorites panel.
- **Folder strip**: the current path renders as clickable breadcrumbs; below it,
  a compact **Drives** row switches directly between assigned disks, and `..` plus
  the child folders are plain rows — click to enter. Drag the short
  handle under the folder list to change how tall it is before it scrolls. Both
  minimalist handles keep a wider invisible grab target, so they are easy to catch.
- **Folders window**: choose **Folders** in the toolbar, press **Ctrl+G**, or press
  controller **Select/Back**. Facial opens a large couch-distance folder navigator
  over a lightly softened media book while leaving the compact desktop strip unchanged.
  Its stable 1800×1360 preferred size is clamped to the current screen, so it cannot
  slowly grow between frames. Folder names and icons are 52 points high in 112-point
  rows with a clear vermilion focus marker. D-pad/left stick moves through the folder
  list; on the drive rail, Left/Right changes disks and Down returns to the folders.
  **A** browses into the focused item; Right enters a focused folder.
  **B** or Left goes to the parent from folder rows; at a drive root it keeps the navigator open
  and focuses the current drive so another disk is one D-pad move away. Select/Back or
  Esc closes it. Assigned disks appear in a large horizontal drive rail above the
  virtualized folder list, so folders remain immediately visible. Returning
  without changing folders preserves the thumbnail cursor and scroll position.
  Mapped NAS drives appear in the rail. For a share with no drive letter, paste
  its UNC location (for example `\\server\share`) into the navigator's **Go** field;
  Facial validates and stages it in-app, or reports that exact location as unavailable.
  For an assigned network drive, Facial asks the Windows network provider for the
  proven UNC identity once per root generation. `media_io_diagnostics.roots[].root.key`
  therefore shows the physical `//server/share/...` key while file paths remain in
  the operator's drive-letter spelling. After upgrading from a build that stored the
  lexical drive key, Facial promotes that inventory manifest in place so the last-good
  rows remain available without copying the item table or waiting for a cold scan.
  Browsing, Parent, and Go never change the active Media tab or trigger its scan. Choose
  **Open folder** to commit the staged path to the current tab, or **Open in new tab**
  to create and select a separate viewport while leaving the prior tab untouched.
  Models use `facial-cli media_folder_navigate --action ACTION` with `open`, `close`,
  `toggle`, `up`, `down`, `page_up`, `page_down`, `home`, `end`, `enter`, `parent`,
  `refresh`, `commit`, or `open_new_tab`; these receipt-backed intents drive the same navigator state as the
  controller and work without injecting keyboard focus.
- **Tree** in the toolbar toggles showing media from all subfolders (recursive).
- The **media type** dropdown selects **Images**, **Videos**, or **All** for the grid.
  It filters only the selected folder and, when **Tree** is on, its subfolders. Visible video tiles get
  real cached frame thumbnails from one dedicated FFmpeg worker; an unavailable or
  failed decoder falls back to the film-strip tile. Video work never occupies the
  image decoder pool. Visible extraction gets a 15-second off-thread attempt cap so
  temporary CPU contention does not become a permanent failed tile; speculative
  prefetch keeps a five-second cap. A fresh Media view starts on **Tree + All**, so the chosen
  folder and every supported image/video below it appear in one progressive view.
- **Sort** by Name, Modified, Size, or Created — click the active one again to
  flip between ascending and descending. The same sort menu is in the right-click
  menu. **Sort is per tab**, so two open tabs can be ordered differently at once,
  and each tab keeps its choice across restarts.
  Name sorts from the path alone; Modified, Size, and Created need a background
  metadata pass, which is collected in one filesystem call per file and is
  cancellable. Files whose creation time the volume does not record sort **last**
  in both directions rather than pretending to be zero. Note that Windows sets a
  *new* creation time when a file is copied, so a copied file can look "newer"
  than the original — that is Windows behavior, not Facial reordering things.
  Choosing a sort no longer blanks the grid: the current order stays on screen
  and is replaced when the new one is ready. While a stat-backed order is still
  being built, the toolbar says **ordering by Created/Modified/Size… current rows
  remain usable**. `media_tabs --action list` reports the exact request and
  completion generations, whether the display order uses the current stat
  generation, `sort_settled`, sweep time/failures/row count, and
  `unknown_created_count`; do not treat `display_provenance=settled` alone as proof
  that a stat sort has settled.
  If a newer build wrote a sort token this build does not recognize, the tab still
  loads and falls back to Name rather than rejecting the complete tab session.
- **Load order**: thumbnails come first. A folder publishes its rows in batches
  while it is still being enumerated, and every batch is immediately renderable,
  so you can look and scroll before the scan finishes — regardless of the sort
  key or an active query. Playback controls, color-label dots, and favorite stars
  fill in afterwards. That order is the point of the app: you should never wait
  on metadata to start looking at a large folder. The same `media_tabs` receipt
  exposes a bounded per-tab/per-scan timing record for first row, first thumbnail
  actually painted, first scrollable frame, and settled order. Its
  `ui_frame_diagnostics` includes a rolling two-second sample count and p50/p95/max
  in addition to the session-cumulative maximum, so current scrolling is not judged
  from an old startup spike. Models can generate real background-safe virtual-grid
  movement with `media_tabs --action navigate_grid --path page_down` (or `page_up`,
  `left`, `right`, `up`, `down`, `home`, `end`) and poll that rolling window. This
  moves by display coordinate in constant time; it does not search the full inventory.
- **Background-safe chrome**: `media_tabs --action set_chrome --path hidden|visible`
  changes only Facial's in-app header/chrome. It never activates or raises the window
  and never requests native fullscreen; receipts expose both `chrome_hidden` and
  `native_fullscreen_changed=false`.
- **Filenames in other scripts**: Japanese, Korean, Thai, Chinese, Cyrillic,
  Hebrew, Arabic and emoji filenames render using fonts Windows already ships.
  Facial tries several candidates per script (for example Meiryo, then Yu Gothic,
  then MS Gothic for Japanese) and falls back silently if none is present, so
  nothing is bundled and the download stays small. Measured on this Windows 11
  machine the resolved faces are **60.8 MB** across six distinct files (Yu Gothic
  13.8, Malgun 13.5, Microsoft YaHei 19.7, Segoe UI Emoji 12.5, Segoe UI 1.0,
  Leelawadee UI 0.4). The exact figure depends on which faces your Windows
  edition ships. If you only ever see Latin filenames, set
  `FACIAL_SYSTEM_FONTS=0` to skip them and reclaim it. The test
  `system_fallback_font_bytes_stay_within_the_documented_budget` prints the
  number for your machine.
  Emoji render in **black and white** in the app — the UI renderer does not draw
  layered color fonts. Right-to-left names (Hebrew, Arabic) are legible but are
  laid out left to right: Facial does not reorder bidirectional text, so treat
  the on-screen character order as approximate for those names.
- **Thumbnail size**: the toolbar slider, Ctrl+mouse-wheel over the grid, or
  the controller triggers. Thumbnails decode in the background, are cached on
  disk, and appear without blocking scrolling. **Names** toggles filenames; it
  starts off and the choice is saved. A caption too long for its tile is
  shortened in the middle, measured against the actual rendered width rather
  than a character count, so a wide-glyph name (CJK, Thai, emoji) cannot run
  into the caption beside it at small thumbnail sizes.
- **Scrollbars** are intentionally large, with a 24-point grab region and a long
  handle. They stay invisible at rest, appear quickly when the scroll area or bar
  is hovered (and while scrolling/dragging), then disappear quickly when idle.
- **Very large folders** publish a first batch of at most 64 items, then bounded
  follow-up batches while the recursive scan continues. A saved last-good
  inventory appears immediately on repeat visits. If a NAS share disconnects or
  part of its tree becomes unreadable, Facial keeps that inventory and labels it
  stale/offline instead of treating an incomplete scan as authoritative deletion.
  The current viewport is decoded first; rapid scrolling drops obsolete queued
  work instead of making the new viewport wait.

### Playing videos

Select a video and press the large **Play** control in the Viewer panel, press **Enter**, or
press controller **A**. Facial loads LibVLC only at that moment and embeds its native
video surface in the Viewer panel; merely scanning, selecting, or scrolling videos
does not load VLC. The large control strip provides play/pause, a scrubbable timeline,
volume, audio-track selection, and subtitle-track selection. Videos **loop by default**;
turn this off in **Settings → Playback**. **Open in VLC** and double-click/Open file
hand the exact path to Windows' registered media-file application (normally VLC when it
is the association). **Choose app…** opens the Windows app selector, owned by the
Facial window itself, so it cannot open behind the app or on another monitor.

Viewer Play is a two-step surface-safe transition. The command first enters
`preparing_surface` with `playing=false`; no decoder or audio starts until the next
render has produced a visible clipped Viewer rectangle. Facial places the child at
that geometry before calling LibVLC play. This prevents hidden 16x16 audio-only starts.

Every video thumbnail retains a small **Play** button and cached static thumbnail. The
exact hardwired-NAS matched benchmark measured stopped median p95 at 6,106 us and
inline-playing median p95 at 6,955 us (+13.9%), failing WP-058's <=10% regression
gate. The button therefore selects that video and plays it in Viewer; it never starts
a decoder inside the virtualized Library grid. The compatibility
`media_video_control --action play_library` intent is rejected with this gate result.
In fullscreen, Viewer transport becomes a translucent bottom strip that appears only
while the video is hovered.

Facial discovers VLC from a portable `vlc` folder beside the executable, the normal
Windows Program Files locations, PATH, or `FACIAL_VLC_DIR`. Video thumbnails discover
FFmpeg through PATH or `FACIAL_FFMPEG`. Leaving Media, selecting a different item, or
opening an in-app overlay hides/stops the native video surface so it cannot cover UI.
Embedded playback and VLC prewarm use the distribution’s `plugins/plugins.dat` cache with plugin scanning disabled, avoiding synchronous startup scans. A nonempty matching cache is required in the selected VLC folder and any `VLC_PLUGIN_PATH` folders. Missing caches produce an actionable error; Facial does not rebuild or modify the VLC installation.

Embedded playback defaults to VLC's composition-safe `wingdi` output because affected
Direct3D overlay/DPI combinations can produce sound while leaving the host visually blank.
This renderer is loaded only after Play. `FACIAL_VLC_VOUT=direct3d11|direct3d9|directdraw|wingdi|glwin32`
is an expert override for a machine where accelerated 4K playback has been visually verified.
During playback, Facial reserves interactive media capacity and reduces scan, stat,
and thumbnail-prefetch pressure without stopping reconciliation. If an action selects a
video while a very large asynchronous display index is still building, Facial keeps the
requested file pending for ten seconds normally, or for at most 120 seconds while the
same large-folder scan is still reconciling. Terminal publication relocates the exact
canonical file and restores the ordinary ten-second invisible-tile cutoff. A stalled
scan therefore cannot keep an invisible decoder alive indefinitely. Facial scrolls and
attaches playback only when that exact row becomes available rather than silently
targeting another row. The native video window is **clipped to the panel that owns it**, so a tile
scrolled half out of view can no longer paint video over the toolbar or the
Viewer, and a video whose owning tile is not drawn this frame is hidden rather
than left floating. Hiding it repaints the area underneath, so the last frame
cannot linger on screen. Exactly one decision is applied per frame: the Library
tile and the Viewer each only *claim* the surface while painting, and a single
reconciler at the end of the frame moves, shows, or hides the window once. Two
surfaces can no longer move the same window within one frame, which is what used
to smear the previous video across the app. If no surface claims it, it is
hidden. Changing folders makes an explicit decision about
playback: a video that is not inside the folder you moved to is stopped and
released, instead of continuing to play audio with no picture.

Set
`FACIAL_PLAYBACK_TRACE` to a writable TSV path for owner, command, timing, native HWND,
and surface-bound diagnostics. The trace now also records the placement
lifecycle — `vlc.show_at` (with the exact pixel bounds and whether clipping
applied), `vlc.clip`, `vlc.hide`, `vlc.stop`, and
`ui.folder_change.stop_playback` — which is the fastest way to tell "not
decoding" from "decoding into a surface nobody placed". An experimental
remote-file VLC cache can be enabled with `FACIAL_VLC_REMOTE_CACHE_MS=50..10000` only
after comparing recorded start, seek, and stall timings; there is deliberately no
guessed default.

### Selecting and acting on files

Click selects; Ctrl+click toggles; Shift+click (or Shift+arrows) selects a
range; Ctrl+A / Ctrl+Shift+A / Ctrl+I select all / none / invert. The
right-click menu is the same Explorer-style list everywhere (tiles, preview,
folder rows, empty space):

- **Open file** (Enter) and **Open file location** (Ctrl+L). Open file location opens
  an Explorer window at the file's parent folder **with the file selected**.
- **Copy** (Ctrl+C) then **Paste** (Ctrl+V) copies files into the current folder.
- **Cut** (Ctrl+X) then Paste **moves** them — cut tiles dim until pasted, and a
  file is never deleted unless its copy arrived intact.
- **Delete** (Delete key) asks for confirmation, then moves the selected files to the
  **Windows Recycle Bin**, so a mistake is restorable from Explorer's bin. Files on
  network or UNC locations have no Recycle Bin — the confirmation says so in red and
  those files are **permanently** deleted. **Delete permanently** (Shift+Delete) skips
  the bin everywhere, still behind its own confirmation. Nothing is ever deleted
  without the popup; Escape cancels. Notes, tags, labels, and favorites are kept, so a
  restored file gets its metadata back. Deletes run in the background and report
  per-file results (partial failures name the exact files).
- **Rename** (F2) opens an in-app rename box (the extension is kept unless you
  type a new one; name collisions are refused, never overwritten).
- **New folder** creates a folder here; **Refresh** (F5) rescans.
- **Copy absolute path** copies selected file paths (or the folder) as usable full paths.
  **Copy portable path** copies workspace-relative paths where possible, otherwise paths
  relative to the selected media folder so a drive-letter move does not rewrite them.
- **Labels** adds or removes reusable labels for the selected files;
  **Toggle favorite** stars the file
  or, with nothing selected, the current folder.
- **Move to folder… / Copy to folder…** pick a destination folder and file **every
  selected file** there (not just the ones on screen). Copies are length-verified and
  never overwrite: a name clash becomes `photo (2).jpg`. Choosing a destination never
  changes what any tab is showing.
- **Copy into new folder…** starts in the selection's own parent folder (you can
  browse elsewhere), asks for a folder name, creates it, and copies into it.
- **Export contact sheet…** writes a PNG of the selected files next to their folder,
  with filenames burned in when the sheet's **Sheet names** toggle is on.

### Filing into another folder by dragging

**Right-click any other tab → Open in right panel.** The right panel stops previewing
the selected file and becomes a **receiving folder** showing that tab's contents. Your
current tab is untouched — it does not switch, rescan, or lose its selection.

Now drag files from the left grid onto that panel: **drop = move**, and **hold Ctrl
while dropping = copy**. Dragging a selected tile carries the whole selection; dragging
an unselected one carries just that file. The panel highlights while you drag over it.
If the panel changes to a different folder mid-drag, the drop is refused and says so
rather than filing into the wrong place. The right-click menu on the same tab (or the
panel's **Close** button) returns the panel to the Viewer.

Two things worth knowing: a video stops playing when the panel becomes a receiving
folder (the panel is where video plays), and a tab you have not opened yet in this
session shows "contents not loaded" — drops into it still work.

### Selecting many files at once

Turn on **Select** in the toolbar and a plain click adds or removes a tile from the
selection — no modifier keys needed. Ctrl+click, Shift+click, Space, and Ctrl+A keep
working exactly as before, and the mode is remembered per tab.

Once **two or more** files are selected, the toolbar shows the count and a **Sheet**
button. Sheet shows only the selected files as a contact sheet — the same grid, just
filtered — so you can look at your picks together, right-click them for any action,
and leave the sheet to get the full folder back untouched. While the sheet is open, a
**Sheet names** toggle appears (it exists only there, and never changes the tab's own
filename setting). Both affordances disappear when the selection drops below two.

### Labels, tags, and notes

The Viewer panel carries the file metadata editors below the picture. **The divider
between picture and editors is draggable** — grab the thin lane above the info section
and drag to give tags/notes more room, or double-click it to return to the compact
default (also adjustable as **Settings → Media → Viewer info height**). The height is
remembered per tab. Everything below the filename row **scrolls**, so long notes and
many labels stay reachable at any height and font size instead of being cut off.

They are related, but each has a different job:

- **Labels** are reusable named color markers. A file can have zero, one, or several.
  With no labels assigned, use **Create label** to enter a unique name and choose a
  unique color. Use the **Labels** dropdown to add existing labels; the same checked
  list removes an assigned label. Renaming or recoloring a label changes its presentation
  everywhere without disconnecting files because assignments use an immutable internal ID.
- **Tags** are lightweight comma-separated words or phrases. Facial trims them,
  lowercases them, removes duplicates, and stores them in deterministic sorted order.
  Use tags when you want an open-ended vocabulary without creating a color definition.
- **Notes** are free text and keep the text you enter. Use them for descriptions,
  reminders, provenance, or anything that does not fit a reusable tag/label.

Assigned label colors appear in a bounded badge lane at the top-right of each Library
thumbnail; when a tile cannot fit every badge, `+N` reports the hidden remainder. The
favorite and video controls remain in separate positions.

Open **Settings → Media → Label manager** to view every definition, create a label,
rename or recolor it, see its usage count, or remove it. Removing an in-use label always
shows the affected count and requires confirmation; the definition and its assignments
are removed atomically. Names are unique without regard to case, and colors are stored
as unique canonical `#RRGGBB` values even though the normal GUI uses a color picker.

Everything saves to `<workspace_root>/.facial/media/surrealdb` and survives restarts
and workspace relocation. File edits debounce for about 800 ms after the last change and
force-save on shutdown or workspace switch. A failed save is shown in the Settings/footer
status and remains queued for retry; it is never silently discarded.

### Search

The toolbar search box searches only the **currently selected Media folder** and the
items included by its Tree setting; it never searches all disks or the whole PC. It combines free text with **filter chips**:

- `tag:hero` — only files carrying that tag; `label:selects` — only files carrying
  that current label name (a stable label ID also works);
  `kind:img` / `kind:vid` — only that media type; `note:word` — notes containing
  the word; `fav:` — only favorites (`fav:0` for only non-favorites). Every
  recognized additive or subtractive filter shows under the toolbar as the exact
  token you typed, with an × to remove it, and they all combine (AND). Conflicting
  favorite requirements such as `fav: fav:0` therefore match no files; neither
  token silently overrides the other.
- **Subtract a filter** by putting `!` or `-` in front of it: `!tag:reject`,
  `-label:red`, `-kind:vid`, `!note:draft`, `!fav:`, or a bare word like
  `-blooper` to exclude file names containing it. Both markers work, so whichever
  habit you have is fine. A **quoted** term is always literal, so a file that
  really starts with a hyphen is found with `"-take01"` rather than excluded.
  Additive and subtractive terms combine: `tag:hero -label:red` means *carries
  hero, does not carry red*.
- **This folder** (next to Tree) limits results to files sitting directly in the
  current folder while the subfolder scan stays loaded. It filters what you
  already have rather than rescanning, so toggling it is instant and does not
  throw away the recursive inventory. It is per tab.
- **Ctrl+K** jumps straight to the search box from anywhere in Media.
- The **mode** menu picks how free text ranks: **Name** (substring),
  **Fuzzy** (typo-tolerant subsequence — `rdress` finds `red_dress`), or
  **Semantic** (meaning-based, see below).
- **Autocomplete** pops under the box while you type: tags, labels, folder
  names, and file names, ranked. Tag/label/folder rows complete the token you
  are typing. **A file row is a result you can open**: click it to select and
  reveal that file in the current tab, or **Ctrl+click** to open it in a new tab
  rooted at its folder. If the file has since moved or been deleted, the app
  says so instead of opening whatever is now in its place.

**Semantic search** understands what is IN the picture (“red dress”, “beach at
sunset”). It needs two CLIP model files dropped into `product/models/`
(see [Reference: Media browser automation](#reference-media-browser-automation)).
The first time you search a folder semantically the app indexes it in the
background (progress shows under the toolbar); afterwards queries are instant.
Without the models, Semantic mode still works using your names, tags, and notes
— the status line says it is in local fallback.

### Favorites and panels

- **Favorites tab** (Ctrl+B or a custom remap): favorites are a Media tab named
  **★ Favorites**, not a side panel, so it sits beside your folder tabs and you
  can keep it open. It has three sub-views:
  **Fav videos**, **Fav images**, and **Color labels** (pick a label to list the
  files carrying it; the count beside each name is how many files use it).
  Opening it again focuses the existing tab rather than making another one.
  It builds its rows from the metadata database, so it never scans the disk and
  appears immediately. Thumbnails, selection, playback, context menus, tags and
  labels all behave exactly as in a folder tab.
  Create, rename, recolor, and delete labels in **Settings → Media → Label
  manager** — that stays the single place labels are edited.
  A row here can outlive its file: the media was moved, deleted, or lives on a
  share that is currently offline, and its tile then shows only a placeholder.
  Select those rows and press **Remove from view** on the right of the sub-tab
  strip. On **Fav videos** / **Fav images** that unstars them; on **Color
  labels** it takes them out of the shown label. It only changes membership —
  the file itself is never touched — and it needs no disk access, so it works
  while the share is still offline. A model does the same with
  `media_select --file PATH` then `media_tabs --action remove_from_view`.
  A search typed on a folder tab keeps filtering when you switch here; this
  toolbar has no search box, so an active filter appears as a **✕ filter: …**
  button beside the item count. Click it to clear.
- **Settings window** (header button beside global Refresh, or Ctrl+P):
  one viewport-clamped popup with **Media**, **Playback**, **Controls**, and **App**
  categories. Its outer size stays fixed while categories change; content scrolls inside,
  so the title and Close footer remain reachable. It captures the unobscured app once,
  applies a neutral Gaussian blur, and uses that untinted image as its backdrop.
  Clicking outside or pressing Escape closes it through the existing
  live auto-save path, without an Apply/Save prompt. It replaces the separate Options tab.
  The Controls category uses a centered, width-capped **Action / Keyboard / Controller**
  table rather than the Media panel split. Every empty cell says **Unassigned**; narrow
  windows switch to labeled stacked rows instead of clipping the Controller column.
  Click any binding, press the new key or controller input, done. Conflicting bindings
  move to the new action; one click resets all defaults.
  Choose **Couch fullscreen** in the Settings header for a screen-filling surface with
  larger local type and controls. This temporary mode does not change the normal app font
  preference or normal Settings geometry. The first Escape returns to normal Settings;
  Escape again closes it. If the app was already fullscreen, that prior state is restored.

### Controller

Plug in a gamepad and it just works (a small pad icon shows in the toolbar):
D-pad moves the thumbnail selection, the **left stick scrolls** smoothly, **A** opens
images and plays/pauses the selected video,
**B** goes to the parent folder, **X** toggles selection, **Y** switches
Library + Viewer / full Library, **LB/RB** jump to sibling folders, **LT/RT** zoom
thumbnails, **R3** toggles controller cursor mode, **L3** toggles fullscreen, and
**Select/Back** opens the large Folders window. In cursor mode the right stick moves
the Windows pointer, A left-clicks, and B right-clicks. **Start/Menu** performs Facial's
built-in Alt+Tab, immediately releases simulated pointer buttons, disables cursor mode,
and hands control to the newly focused app. Guide + Start/Menu remains reserved because
Facial suppresses all controller input while Guide is held.
Facial also suppresses controller input and releases simulated buttons whenever its
window loses focus.
During active embedded-video playback, the **right stick** controls transport instead:
left/right seeks 10 seconds and up/down changes volume. Push the **left stick right** to
focus the selected-folder search field. Every control remains remappable.
Settings stays available from the header, Ctrl+P, or an explicit remap. While the Folders window is
open, D-pad/left stick moves its focus, A/Right enters, and B/Left goes to the parent;
thumbnail actions cannot leak through the window. **Open file location** remains
Ctrl+L and can be assigned any controller input in Settings. Every action is remappable.

If the toolbar or Controls category says no controller is detected, run
`facial-cli controller-probe` from a terminal. It uses the same acquisition stack as
the GUI without opening or focusing a window and prints structured JSON. Facial accepts
a Windows joystick (WinMM/DirectInput-compatible) as soon as that direct route exposes
one and initializes gilrs/WGI only for controllers absent from the direct route, so a
broken or broker-dependent WGI startup cannot block an already usable pad. Read
`gamepads` for WGI-route devices and `legacy_fallback` for direct joystick devices;
`gamepad_count: 0` alone does not mean the controller is absent. The snapshot reports
device identity, buttons, and centered axes when acquired, so a no-context model can
separate acquisition, mapping, and focus-gate problems without guessing or injecting input.

### Hiding the interface

**Ctrl+F** (the **Fullscreen** shortcut, or L3) makes Facial a borderless fullscreen app and hides every
surface except the Library panel and full Viewer panel.
The Library / Viewer split remains resizable. **Esc** or Ctrl+F restores the normal
window (a hint shows briefly so you are never stuck). The Viewer's filename,
favorite/rating-like star, color labels, tags, and notes are not rendered in this mode,
leaving the full Viewer-panel surface for the image or video.

### Large-folder diagnostics and recovery

While a scan runs, the Media status reports the growing item count. If a fast
scroll briefly shows placeholders, stop over the desired row: current-viewport
requests take priority and cached thumbnails fill in without blocking input.

Disk work is ordered so the picture arrives first. From highest priority to
lowest: video playback, thumbnails for rows you can see, folder enumeration,
thumbnails just outside the viewport, and last of all whole-folder sweeps no
visible row is waiting on — the size/date stat pass behind those sort keys, and
the semantic index. Sorting a very large folder by size therefore no longer
starves the thumbnails that sort is meant to reorder. The lowest layer is
throttled, not starved: it still gets a scheduled turn, so a size sort settles.

The shared media-I/O diagnostics report queue depth/wait, active work class, cache
hits, filesystem latency, scan/query timing, player command/poll timing, and maximum
UI-frame time. Model-facing Media intent receipts include this structured snapshot.
Use Media **Refresh** or **F5** to rescan the selected folder after external file changes.
The header's **Global Refresh** separately reloads models, worktrees, features, the
manual, and retryable thumbnails; it does not replace a folder scan. Models can reproduce the UI
without opening a foreground window with `facial-cli ui-inspect --out DIR`; couch-folder
presets cover normal, long-list, deep-path, empty-folder, and fullscreen states. The
index includes `media_grid`, `media_full`, `media_hidden`, `media_names`,
`media_settings`, and `media_scrollbar` states. For a real-tree scan timing and
exact-path-set check, set `FACIAL_LARGE_MEDIA_TEST_DIR` (and optionally the independent
`FACIAL_EXPECT_MEDIA_COUNT`), then run the ignored Cargo test `large_media_scan_probe`
with `--nocapture`.
For video proof, use a folder containing an MP4/MKV/WebM/MOV/AVI/M4V/WMV/MPEG;
the dedicated thumbnail test generates a real MP4 through FFmpeg, and the LibVLC
loader test checks every required runtime symbol without launching a window.

</topic>

<topic id="match-tab" summary="Match tab — opt-in People galleries, suggestions, unidentified media, and indexing controls" wp="WP-083">

## Match tab

Match groups indexed photos by Person without changing, copying, or relocating the
original media. It is deliberately opt-in: opening Match or navigating Media never
starts a scan. Before the first index run, open **Settings → Match**, type or paste an
index root, add comma-separated root-relative exclusions if needed, choose **Add root**,
then choose **Start** for that root.

Use the three Match views as follows:

- **People** is the canonical Person manager. Create or rename People, maintain aliases,
  favorite or hide a Person, choose a cover from that Person's assigned media, and open
  the scan-free gallery. People are fetched in bounded pages; use **Previous page** and
  **Next page** to reach the complete catalog. Match gallery tabs use the same controls
  for complete, bounded access to every assigned media row. A gallery opens the existing
  Media collection viewport over persisted source paths; it does not perform a folder scan.
- **Suggestions** holds uncertain model candidates for deliberate review. Suggestions do
  not appear as committed Viewer identities and never interrupt ordinary browsing.
- **Unidentified** shows the faces that have no person yet as unnamed groups you can
  name in one step, plus the remaining ungrouped media. See
  **Match unnamed face groups**.

The summary distinguishes the desired operator mode, transient holds such as Viewer
playback, job lifecycle, partial results, and whether indexing has settled. **Pause
automatic analysis** persists across restart; **Resume** changes only that operator
choice and does not remove transient holds or revive terminal work. Individual jobs have
their own **Pause**, **Resume**, **Cancel**, and—after a failed or partial run—**Retry**
controls. Retry resumes from a reset durable per-asset stage while keeping the configured
root and source-path evidence. A source that could not be identified during discovery
stays failed across Retry until a later walk positively observes and reconciles that exact
entry; an empty retry cannot turn an unresolved placeholder into a completed job. Failed
and skipped files retain actionable reasons in
**Settings → Match**. One oversized, unreadable, or malformed source does not abort the
root walk: it becomes a durable failed-file row and other files continue, producing a
`partial` job when usable/skipped results coexist with failures. Directory and root walk
errors are also durable failures, so an unreadable subtree cannot be silently reported as
complete. A Pause that arrives after a discovery unit starts lets that one bounded success
or failure commit and then settles the job as Paused rather than Failed. Directory iteration,
metadata reads, and source snapshots each enter the shared background filesystem queue before
touching the root. Their admitted observation acquires a database writer only after the I/O
finishes; no traversal/stat latency holds a writer, and no new filesystem operation begins
after Pausing wins the admission race. Before image decode,
asset processing derives source length from that exact owned snapshot instead of issuing an
unadmitted pathname stat, and the snapshot lease consumes no database-writer slot. The lease
stays live while the encoded bytes are owned, is atomically resized to their exact length, and
is atomically transferred into Detect accounting. If Detect capacity is busy, the original
snapshot lease remains authoritative throughout retry/backoff.
Facial reads dimensions from the exact fingerprinted snapshot, charges conservative
working memory to the Match governor, and rejects a source above the per-image ceiling.

If a run is partial, cached People galleries remain usable. Fix the reported source or
model problem and retry the affected job; do not clear the shared database or recreate
People as a recovery shortcut. Model generations, thresholds, and strict-calibration
details remain in diagnostics rather than the normal Match screen.

No-context model automation uses the live GUI's receipt-backed background queue. Every
command below completes its Match database work off the render frame and writes a
terminal receipt only after the operation settles:

```powershell
facial-cli match_intent --action open_people --offset 0
facial-cli match_intent --action open_suggestions
facial-cli match_intent --action open_unidentified
facial-cli match_intent --action open_groups --offset 0
facial-cli match_intent --action open_group --id GROUP_ID --offset 0
facial-cli match_intent --action open_ungrouped
facial-cli match_intent --action open_ungrouped --id NEXT_AFTER
facial-cli match_intent --action group_request --id GROUP_ID --target-id PERSON_ID
facial-cli match_intent --action open_settings --offset 0
facial-cli match_intent --action refresh
facial-cli match_intent --action create_person --name "Person name" --alias "Alias"
facial-cli match_intent --action update_person --id PERSON_ID --expected-revision 3 --name "New name" --alias "Alias"
facial-cli match_intent --action set_person_preferences --id PERSON_ID --expected-revision 4 --cover-media-key ROOT_RELATIVE_KEY --favorite --not-hidden
facial-cli match_intent --action open_person --id PERSON_ID --offset 0
facial-cli match_intent --action open_media_faces --id ROOT_RELATIVE_MEDIA_KEY
facial-cli match_intent --action open_person_faces --id PERSON_ID --offset 0
facial-cli match_intent --action configure_root --path D:\photos --exclude exports --exclude cache
facial-cli match_intent --action remove_root --id ROOT_ID
facial-cli match_intent --action start --id ROOT_ID
facial-cli match_intent --action pause --id JOB_ID
facial-cli match_intent --action resume --id JOB_ID
facial-cli match_intent --action cancel --id JOB_ID
facial-cli match_intent --action retry --id JOB_ID
facial-cli match_intent --action pause_all
facial-cli match_intent --action resume_all
facial-cli ui_snapshot --out .facial/ui-snapshots/live-ui/match.png --include-sensitive-match
```

If another Match request is active, the new intent rejects with `match_operation_busy`;
it never claims that a refresh or mutation was queued when it was not.
`--offset` is accepted only by `open_people`, `open_person`, `open_person_faces`,
`open_settings`, `open_groups`, and `open_group` and is
capped at 10,000,000; `open_ungrouped` pages by `--id NEXT_AFTER` instead; unpaged
Suggestions, Unidentified, refresh, and mutation actions
reject it rather than returning a misleading navigation receipt. Omitted `open_person`
offsets always resolve to zero rather than inheriting the page of a previously opened
Person. Omitted `open_settings` offsets use its own first page, never the ambient People
offset. Terminal navigation receipts distinguish requested and applied offsets.
`open_settings` pages roots, jobs, and failures in bounded 200-row slices with durable
totals, including after restart.

</topic>

<topic id="match-unnamed-groups" summary="Unnamed face groups — how grouping works, what it never does, and microsteps for people and for models: open, check, name, stop, finish, undo, ignore, regroup, calibrate, recover" wp="WP-089" ingestable="true" updated_at="2026-11-27">

## Match unnamed face groups

Match groups the faces of one unknown person on its own and lets you name the whole group once. A group is a suggestion made by the machine. It is never an identity until you name it, it never trains automatic recognition, and it can always be rebuilt.

**Quick start.** Open **Match → Unidentified**, choose **Open group** on the largest group, click the faces that are someone else, choose or create the person, choose **Preview: name as …**, read the preview, choose **Confirm**. **Undo last action** takes it back.

### How it works

**What a group is.** A group holds faces that have no person yet and that look like the same person in at least three different photos. Copies of one photo count once, and so do all the frames of one video track, so three copies of one picture never make a group.

**When grouping runs.** It runs on its own, in the background:

- after an index job has stopped (completed, partial, failed, cancelled or paused) that analysed at least one file;
- when you open **Match → Unidentified** on a library that was indexed but never grouped, or where grouping was interrupted;
- after a correction that takes a face out of its group without giving it a person, for example splitting a video track, and after a correction that removes a person from faces;
- after an identity import, its rollback, or a recovery-bundle restore;
- after **Regroup all…**.

Grouping that an earlier session left unfinished continues only when you open **Match → Unidentified**, choose **Resume all**, resume a job, or start a new index job. Browsing Media, opening the Viewer, a video that ends in Media, and read-only commands never start grouping.

**How it stops.** Grouping pauses while Match is paused, while a video plays, and in fullscreen, and continues afterwards from where it stopped. It works in small units of at most two seconds and gives way to whatever you do in the app; a naming preview is never slowed down by it.

**How a face finds its group.** For each face without a person, Match looks at the faces that look most like it.

- The face joins an existing group only when it looks like **every** example face of that group, and of exactly one group.
- A face that fits two groups equally well joins neither. Those two groups are then listed as **Similar groups**.
- Otherwise a new group is made when enough look-alike faces from at least three different photos agree with each other.
- A face that cannot be grouped yet is tried again by later passes, at most three times; a face that is too small or of too low quality only after it is analysed again.
- Two different faces from the same photo, and two video tracks of the same video that overlap in time, are never put in one group: they are two different people.

**How groups change.** A group keeps its members; a face never moves from one group to another. A face leaves its group when you name it, ignore it, mark it not a face, or when it is analysed again or deleted. When you name most of a group and fewer than three different photos are left in it, the next pass dissolves the rest; those faces are then grouped again if enough photos of that face exist. Groups are never merged on their own.

**What naming does.** Naming writes a confirmed tag of the chosen person on exactly the faces you previewed, filed in **Unsorted**. One stored operation holds a few dozen tags, so a large naming is applied in several steps of one confirmation. Every step is checked against the store again before it is applied, and each step can be undone.

**Video faces.** A face from a video stands for its whole video track: the same person followed through the video. A track keeps one stored face for every half second, so a long track holds hundreds of them. Naming a video face names every stored face of its track, also the ones the group does not show, over as many steps as the track needs; the face the group shows is named last.

**Where it is stored.** Groups live in five regenerable tables of the Match store. **Rebuild match analysis** and **Clear all Match data** remove them and the cached face pictures; the next index job makes them again. Your people and confirmed tags are not in those tables.

### What it does not do

- It never names anyone by itself. Nothing becomes a person or a tag until you confirm a preview.
- It never changes a face that already has a person, and never replaces a tag.
- It never deletes or moves a photo or a video.
- It never trains automatic recognition and never makes a face a trusted reference.
- It never merges two groups and never moves a face from one group to another.
- It does not group faces that are small (shorter side under 112 pixels in the original), of low quality, ignored, marked not a face, or rejected for a person, and it does not group a video face until that video's analysis has finished. Those faces appear neither in a group nor under **Ungrouped media**.
- It does not promise an error rate. Strict's link similarity of 0.60 was confirmed with a read-only calibration run on a real library; that run shows how often groups come close to each other, not how often a group is wrong.
- **Undo** does not put faces back into the group they came from. They return to the pool without a person, and the next pass groups them again, maybe differently.
- One confirmation covers at most 1,024 faces; a larger group needs another preview.
- Only the eight best-matching groups are compared for each face, and a group that already holds more than 256 faces from one file takes no more from that file.
- Ungrouped media lists a face only after a pass has looked at it.
- While a video track is named only in part, the track tools in the Viewer refuse that track until you finish or undo the naming.

### Microsteps for people

Each step is one action and what you should see after it. Stop at the first step that does not show what it says, and look it up under **When something looks wrong**.

**A. See your groups**

1. Open the **Match** tab. You see **People**, **Suggestions** and **Unidentified**.
2. Choose **Unidentified**. You see **Unnamed groups** and **Ungrouped media**.
3. Choose **Unnamed groups**. The heading says **Unnamed groups (N)**.
4. Read the line under the heading:
   - **Grouping is up to date** — the list is complete.
   - **Grouping is running in the background** — wait; the list updates by itself.
   - **Grouping waits for an active recognition model** — index a folder first.
   - **Grouping is paused with Match** — choose **Resume all** in Match when you want it to continue.
   - **Grouping waits while Match is held** — it continues when the video stops or fullscreen ends.
5. Each cell shows a face picture, **N faces · M media**, and **Open group**. The largest groups come first.
6. Use **Next groups** and **Previous groups** to reach every group. **Refresh groups** reads the list again at once.

**B. Check one group**

1. Choose **Open group**. The heading says **Unnamed group · N faces · M media**.
2. Look at the faces from the top. They are shown weakest match first, so a face that does not belong is most likely near the top.
3. Every face starts selected, with a coloured border.
4. Click a face that is someone else. It turns dark: it is left out. The line above the faces now says one face less is selected.
5. Click it again to take it back.
6. A face with a film icon is from a video. Clicking it leaves out every face of its video track on this page together.
7. To see a face in its whole photo or video, right-click it. Media opens the folder in a tab with that file selected and shown in the Viewer. Return to the **Match** tab to continue; the group, its left-out faces and your chosen person are still there.
8. For a large group use **Next faces** and **Previous faces**. Faces you left out stay left out until you leave the group.

**C. Name the group as a person who already exists**

1. Click in **Who is this?** and type the first letters of the name.
2. Below the field the matching people are listed. People whose confirmed faces look like this group are listed first; that is only the order, nothing is chosen for you.
3. Click the person. Their name is highlighted.
4. Choose **Preview: name as NAME**. Nothing changes yet.
5. The preview replaces the field and the buttons. Read it:
   - **Preview: name N faces as NAME · M media** — how many faces and files.
   - **First step: …** — the exact change of the first step.
   - **Applied in steps of up to N faces** — the naming takes several steps.
   - **Video tracks included** — how many hidden track faces are named with them.
   - **Faces skipped** and **Video tracks left out** — what is not named, and why.
6. Choose **Confirm: name N faces as NAME**, or **Cancel preview** to change something.
7. A line **Naming: X of N faces** with **Stop** shows the progress. You may switch to another tab meanwhile.
8. When it ends, the line under the tabs says **Named X of N faces as NAME**. The group is gone or smaller.
9. To check, open **People**, open the person, and look at the new faces in **Unsorted**.

**D. Name the group as a new person**

1. Type the full name in **Who is this?**.
2. When no listed person has that name, choose **Create person ‘NAME’**.
3. The new person is created and chosen for this group.
4. Continue with step 4 of **C**.

**E. Stop a naming**

1. While **Naming: X of N faces** is shown, choose **Stop**.
2. The line says **stopping after this step**. The step in progress finishes.
3. What was named stays named and can be undone. Preview again to name the rest.
4. If the end line says that video tracks are **named only in part**, follow **F**.

**F. Finish a video track that is named only in part**

1. Open the same group again. It still shows the track.
2. Choose the **same** person. Another person cannot be put on that track.
3. Preview and confirm. The preview takes exactly the faces that are left.
4. Or choose **Undo last action** to take the part back instead.

**G. Undo**

1. Choose **Undo last action**. Point at it first: it says which action it undoes, for example **Undo naming 40 faces as NAME**.
2. A line **Undoing: X of N steps** shows the progress.
3. The faces have no person again and come back as unnamed faces after the next pass.
4. After a restart the button is gone. Undo each step instead: open a photo that was named in the Viewer, choose **Edit faces**, and use **Undo last correction**, which reverses the newest operation that touched that photo.

**H. Ignore faces, or mark them not a face**

1. Open the group and leave out every face that should stay.
2. Choose **Ignore faces…** for faces you do not want to name, or **Not a face…** for something that is not a face.
3. Read the preview and confirm it. Only the faces shown are changed, not the hidden faces of their video tracks.
4. **Undo last action** takes it back.

**I. Use similar groups**

1. Under the controls, **Similar groups (may be the same person)** lists groups that a face could have joined as well.
2. Choose **Open N faces**. The person you chose stays chosen.
3. Check the faces and name this group the same way, with its own preview.

**J. Look at ungrouped media**

1. Choose **Ungrouped media**. The line says **Page 1 · N media**.
2. Each row is a file with a face that could be grouped but was not yet: too few photos of that face so far, or a face that fits more than one group.
3. Use **Next media** and **Previous media** to page.
4. These faces are grouped by a later pass when more photos of that face are indexed.

**K. Change the preset and regroup**

1. Under **Grouping preset** choose **Strict** (default) or **Balanced**. Strict makes more, smaller groups with fewer wrong faces; Balanced makes fewer, larger groups that need more checking. The exact value can also be set with a slider in Settings (see L).
2. The line says the preset takes effect only after a confirmed regroup.
3. Choose **Regroup all…**, read the question, and choose **Confirm regroup**, or **Cancel**.
4. People you named are not changed. The old groups go when the regroup pass starts, not at the moment you confirm; while Match is paused they stay visible.
5. **Rebuild match analysis** and **Clear all Match data** return the preset to Strict.

**L. Set the link similarity in Settings**

1. Open **Settings → Match**. Under **Match processing**, the **Grouping link similarity** row shows the value used now, marked **(default)** for Strict's 0.60, **(custom)** for a value set here, or **(Balanced preset)** for 0.50 chosen as a preset. Hover over the slider for a short explanation.
2. Drag the **link similarity** slider between 0.50 and 0.70; it moves in steps of 0.01. Higher groups fewer faces and mixes different people less often; lower groups more faces. A calibration run on a real library confirmed 0.60 as the default.
3. **Reset to default (0.60)** moves the slider back to the default. **Keep current** drops a value you have not applied.
4. A new value takes effect only after a regroup. The line below the slider shows the value still in force; choose **Apply and regroup…**, read the question, and choose **Confirm regroup**, or **Cancel**. People you named are not changed, and the old groups go when the regroup pass starts.
5. While a custom value is in force, **Unidentified** says so under **Grouping preset**. Choosing **Strict** or **Balanced** there and regrouping replaces it, and so do **Rebuild match analysis** and **Clear all Match data**.

### Microsteps for models (LLM agents)

**Rules.**

- Use only the commands below. Never click the GUI, never focus its window, and never write to the Match database or its tables.
- Never guess an ID, a revision or a fingerprint. Take every value from the latest terminal receipt.
- A UI intent prints an `accepted` receipt with its `action_id`. Then read `<api_root>/receipts/<action_id>.json` until `status` is `applied` or `rejected`. `<api_root>` is `<workspace_root>/.facial/data/api` unless `FACIAL_DATA_ROOT` is set.
- Send one Match request at a time. A second one while the first runs is rejected with `match_operation_busy`; wait and send it again.
- The live GUI must be running for every intent. Start it with `facial --background`.
- A name is operator truth. Name a group only when the operator asked for that person and that group.

**M1. Read the state**

1. Run `facial-cli match_intent --action open_groups --offset 0`.
2. Wait for the terminal receipt.
3. Read `result.model_ready`. `false` means no recognition model is active: stop and report that a folder has to be indexed first.
4. Read `result.pending`. `true` means grouping is not finished.
5. Read `result.worker.last_failure_code`. A value means the worker stopped on an error: report it.
6. Read `result.grouping.phase` and `result.grouping.progress`.

**M2. Wait until grouping has settled**

1. Repeat M1 about every 10 seconds while `result.pending` is `true`.
2. If `result.pending` stays `true` and `result.worker.active` stays `false`, grouping is waiting: Match is paused, a video plays, or fullscreen is on. Report it; do not resume Match unless the operator asked for that.

**M3. List the groups**

1. Read `result.total_groups` and `result.rows`. Each row has `cluster_id`, `face_count` and `media_count`, largest first.
2. For the next page, run M1 with `--offset` raised by 64.

**M4. Look at one group**

1. Run `facial-cli match_intent --action open_group --id GROUP_ID --offset 0`.
2. Read `result.rows`: `face_id`, `face_revision`, `media_key`, `media_fingerprint`, and `track_id` (the video track of a video face, `null` for a photo).
3. Read `result.similar` for groups that may be the same person.
4. To see the media behind one face, run `facial-cli match_intent --action open_media_faces --id MEDIA_KEY`.

**M5. Get the person**

1. For an existing person, run `facial-cli match_intent --action open_people --offset 0` and take `person_id` from the row whose name the operator gave.
2. For a new person, run `facial-cli match_intent --action create_person --name "NAME"` and take `person_id` from its receipt.

**M6. Build one step**

1. Run `facial-cli match_intent --action group_request --id GROUP_ID --target-id PERSON_ID`.
2. Read `result.batch_faces`. `0` means nothing more can be named this way: go to M9.
3. Read `result.skipped_face_ids`. These faces are passed over: they meanwhile have a person, were rejected for this person, or belong to a video track that is left out.
4. Keep `result.request` unchanged.

**M7. Preview the step**

1. Write a command file with `"kind": "match_batch_correction_preflight"`, a new `action_id`, `"protocol_version": 1`, an `actor`, and every field of `result.request` unchanged.
2. Run `facial-cli command FILE.json` and wait for the terminal receipt.
3. Check that `result.within_limit` is `true` and that `result.face_ids` equals `request.face_ids`. Otherwise stop and report.

**M8. Apply the step**

1. Write a command file with `"kind": "match_correction"`, a new `action_id`, the same request fields, `"operation_id"` set to the preview's `preview_id`, `"batch_preview"` set to the whole preview, and `"confirmed": true`.
2. Run `facial-cli command FILE.json` and wait for the terminal receipt.
3. Write down `result.operation_id`; Undo needs it.
4. Go back to M6. A long video track takes several rounds; repeat until `batch_faces` is `0` or `group_request` is rejected because the group no longer exists, which means its last face has been named.

**M9. Check the result**

1. Run M1. The group is gone or smaller.
2. Run `facial-cli match_intent --action open_person_faces --id PERSON_ID --offset 0` and find the new faces.

**M10. Undo**

1. For each `operation_id` written down in M8, newest first, send a `match_correction` with `"action": "undo"` and that `operation_id`, as described under **Match corrections and Edit faces**.
2. Check with M9 that the faces have no person again.

**M11. Ignore faces, or mark them not a face**

1. Run `group_request --id GROUP_ID --name ignore_face` (or `--name not_a_face`).
2. When `result.requires_batch_preflight` is `true`, do M7 and M8 with that request.
3. When it is `false` (one face), send `result.request` as a `match_correction` with `"confirmed": true` and no preview.
4. Repeat until `batch_faces` is `0`.

**M12. Page through ungrouped media**

1. Run `facial-cli match_intent --action open_ungrouped`.
2. Read `rows_on_page`, `has_more` and `next_after` in the receipt.
3. While `has_more` is `true`, run `facial-cli match_intent --action open_ungrouped --id NEXT_AFTER`.

**M13. Regroup or calibrate**

1. Regroup only when the operator asked for it: send the `regroup_unnamed` `match_maintenance` command below with `"confirmed": true`.
2. The calibration dry run writes nothing; run it when the operator asks for the calibration report.

### Reference for models

Every intent below is receipt-backed and runs off the render frame. Receipts carry group IDs, counts, and the face IDs, media keys, fingerprints and revisions a correction needs. Face pictures and absolute source paths stay in the app.

```powershell
facial-cli match_status
facial-cli match_intent --action open_groups --offset 0
facial-cli match_intent --action open_group --id GROUP_ID --offset 0
facial-cli match_intent --action open_ungrouped
facial-cli match_intent --action open_ungrouped --id NEXT_AFTER
facial-cli match_intent --action group_request --id GROUP_ID --target-id PERSON_ID
facial-cli match_intent --action group_request --id GROUP_ID --name ignore_face
facial-cli match_intent --action group_request --id GROUP_ID --name not_a_face
```

`open_groups` and `open_ungrouped` also start a first grouping pass on a library that was never grouped, and continue an interrupted one.

`open_groups` and `open_group` page by `--offset`. An offset past the end reads the last page; `navigation.applied_offset` in the receipt says which page was read. `open_ungrouped` pages by continuation and takes no `--offset`: its receipt carries `rows_on_page`, `has_more` and `next_after`, and the next page is the same command with `next_after` as `--id`. These four routes refuse every field they do not use, so a field is never silently ignored.

`open_group` returns one `rows` entry per face with `face_id`, `face_revision`, `media_key`, `media_fingerprint` and `track_id`, which is the video track of a video face and `null` for a photo. To inspect the media behind one face, the model equivalent of the right-click is `facial-cli match_intent --action open_media_faces --id MEDIA_KEY`.

`match_status` reports `grouping`: `phase` (`idle`, `reset`, `prune`, `probe`, `seed`), `pending`, group and face counts, `progress.scanned_rows` beside `progress.rows_scanned_by_previous_pass`, the policy version and preset, `link_similarity_hundredths` (the value in force, in hundredths) and `custom_link_similarity`, and `index_probe`, and `model_ready`. Wait for `pending: false` before treating the group list as settled. While Facial is running it owns the store, and `match_status` cannot open it; the terminal receipt of `open_groups` then carries the same block as `result.grouping`, next to `result.pending` and `result.model_ready`. There it also has `worker`: `active` says whether the grouping worker runs now, and `last_failure_code` is set when the worker last stopped on an error.

`assign_person` accepts only faces without a person. It takes `target_person_id` and no `person_id`, and its apply needs `confirmed: true` also for one face. A face that already has a person, is ignored, or was rejected for the target person fails the preview of a request built by hand; nothing is replaced. A video face is accepted only when tracking of that video has finished and no face of its track has another person. Part of a track is accepted, so that a long track can be named over several steps. A request built by hand with more faces than fit one stored operation previews as within the row limit and is then refused at apply; `group_request` sizes every step so that this cannot happen.

Regroup and the read-only calibration dry run are `match_maintenance` commands for the live GUI:

```json
{"action_id":"regroup-1","kind":"match_maintenance","action":"regroup_unnamed","preset":"strict","confirmed":true}
{"action_id":"regroup-2","kind":"match_maintenance","action":"regroup_unnamed","preset":"strict","link_similarity":0.62,"confirmed":true}
{"action_id":"dry-run-1","kind":"match_maintenance","action":"grouping_dry_run","link_similarities":[0.5,0.55,0.6,0.65],"seed_limit":20000}
```

`link_similarity` is the Settings slider value: 0.50 to 0.70 in steps of 0.01, applied on top of the preset; the preset's own value, or a preset without `link_similarity`, clears a custom value. The receipt of `regroup_unnamed` carries `link_similarity_hundredths`, `custom_link_similarity` and `rows_to_remove`: the groups, grouped faces, similar-group links and deferred faces that the regroup pass removes before it groups again. Nothing is removed by the command itself.

When no GUI is running, the dry run can be dispatched directly. The short form compares link similarity 0.50, 0.55, 0.60 and 0.65 over the first 20,000 eligible faces; `--threshold X` runs one value; the JSON form sets any list and a larger `seed_limit`:

```powershell
facial-cli match_grouping_dry_run
facial-cli match_grouping_dry_run --threshold 0.6
facial-cli command --json '{"action_id":"dry-run-1","kind":"match_grouping_dry_run","link_similarities":[0.5,0.55,0.6,0.65],"seed_limit":20000}'
```

The dry run writes nothing and starts no grouping. It groups the indexed library in memory at each listed link similarity and reports, per link similarity: groups, grouped faces, group-size and family histograms, the lowest similarity found inside any group, deferred and ambiguous faces, ineligible faces by reason, and the index probe. It contains no name, media key, FaceId or vector. `truncated_at_seed_limit: true` means the report covers only the first `seed_limit` eligible faces. It reads on the background database lane, so it gives way to everything else and can take a long time on a large library; an open group and its selection are not disturbed by it. Through the running app it does not block naming or corrections, and one dry run runs at a time; a second one is refused with `match_grouping_dry_run_already_running`. **Pause all**, switching the workspace, and closing the app stop it, and its receipt then fails with `grouping_dry_run_stopped`. A dry run started while Match is already paused runs to its end.

The receipts of **Rebuild match analysis** and **Clear all Match data** carry `face_crop_cache` with `complete` and `removed_files`. `complete: false` means cached face pictures could not be removed; run the action again after closing whatever holds the files.

### Checking the views without the live app

`facial-cli ui-inspect --tab match` renders every Match fixture headlessly, including the unnamed-group views (`match_groups*`, `match_group_*`, `match_ungrouped*`), with synthetic identities only. It fails when a required text is missing or clipped, when no face is visible beside a naming preview, or when the last row of a full page cannot be scrolled into view. For `match_groups_large` and `match_group_large` it also writes `<preset>.frames.json` with the render time of 200 frames and fails above a p95 of 16.7 ms, or when drawing starts any Match database request, index query, model load or worker.

### When something looks wrong

- **No groups appear.** Open **Match → Unidentified** once; that starts a first pass on a library that was never grouped. The line under the heading says what grouping is doing. **Grouping waits for an active recognition model** means nothing has been indexed with a face model yet: index a folder first. **Grouping is paused with Match** and **Grouping waits while Match is held** end when Match is resumed or the hold is gone. **Grouping is running in the background** means it is still working. For a model these are `model_ready: false`, `desired_mode` other than `running`, a non-empty `holds` list, and `pending: true` with none of them.
- **Grouping stopped after repeated errors (code).** The background worker gave up after several failed attempts. It starts again with the next index job, with **Resume all**, or when you open **Match → Unidentified** again. For a model this is `worker.last_failure_code` in the `open_groups` receipt.
- **The group list could not be read.** The message says why. Choose **Refresh groups** to try again; it is not retried on its own.
- **This group could not be read.** The group is still open, with the faces you left out and the person you chose. Choose **Retry**.
- **This group changed while it was open.** Grouping added or removed faces after the group was shown, so the preview would have covered faces you had not seen. The group is shown again; check it and preview once more.
- **A person is spread over several groups.** That is expected with Strict. Open one group and use **Similar groups**, or name each group as the same person; the chosen person stays selected when you open a similar group.
- **A group contains a wrong face.** Leave it out before confirming. If it was already named, use **Undo last action**, or correct that one face under **Match corrections and Edit faces**.
- **Naming stopped part-way.** The line under the tabs says how many faces were named and why it stopped. What was named stays named and can be undone. Preview again to name the rest. **Match stayed busy with other work** means other Match work kept getting in before the next step; **a step was dropped before it ran** means the step never reached the store. Nothing of that step was applied in either case. **The last step may or may not have been applied** means the database did not report the outcome; **Undo last action** covers that step if it was written.
- **A video is missing from a naming.** The preview says **Video tracks left out** and why. Open the video in the Viewer and correct the track there.
- **Video tracks are named only in part.** A naming ended inside a long track. Open the group again, preview and confirm with the same person to finish it, or use **Undo last action**. The track tools in the Viewer refuse the track until then.
- **A video face keeps showing a film icon.** Its frame could not be read. FFmpeg must be reachable through PATH or `FACIAL_FFMPEG`, and the video file must be the one that was indexed. The face can still be selected, left out, and named; right-click it to open the video in Media.
- **`index_probe.state` is `index_omission_suspected`.** The vector index left out a neighbour that an exact check found. Groups stay correct, because every join is decided by an exact comparison, but some faces that belong together may be missing from a group. Match never rebuilds the index on its own. Report the status values; **Rebuild match analysis** recreates the index together with all derived analysis.
- **`index_probe.state` is `insufficient_sample`.** The probe found too few faces, or no pair of similar faces, to check anything. It says nothing about the index.
- **`index_probe.state` is `index_plan_unverified`.** The neighbour query did not use the vector index. Grouping still gives correct results but may be slow.
- **Rebuild match analysis says its token is stale.** Grouping changed its tables after the preview. Choose **Pause all** first, then preview and apply.
- **After Rebuild match analysis or Clear all Match data.** All unnamed groups and cached face pictures are removed and are recreated after the next index job. Named people and confirmed tags are kept by Rebuild. The grouping preset is Strict again.

</topic>

<topic id="match-corrections" summary="Edit faces, correct identity evidence, use manual regions, and undo durable Match operations" wp="WP-084" ingestable="true">

## Match corrections and Edit faces

Ordinary Media browsing stays visual-first. When a photo has committed identity
assignments, a compact **People** row appears between the file identity and the
labels/tags/notes editors. It shows at most two Person names, an overflow count, and
whether each visible name is operator-confirmed or strict-automatic. Suggestions never
appear in this row. If there are no committed identities, the row is absent.

After Match has an index root, choose the low-emphasis **Faces** action in the file row
to enter transient **Edit faces** mode in a resizable, scrollable in-app overlay. Face
boxes have no fill and show a name only for the selected or hovered face. The ordered
face list in the overlay is the canonical keyboard fallback for tiny, overlapping, or
dense faces. Press **Escape**, choose **Close**, navigate to another asset or tab, open
Settings, or enter immersive fullscreen to close the editor and discard every
uncommitted region, query, and selection. Leaving fullscreen restores the ordinary
Viewer; it never restores the discarded editor.

Person search matches stable IDs, display names, and aliases. Duplicate display names
remain separate rows with stable-ID and cover context. Typing never selects the first
result: explicitly choose a Person row, or choose the separate **Create person** row.
An ordinary assignment confirms only the Person and enters **Unsorted**. Moving the face
to an existing Look or choosing **Same person, new look** is separate, and neither action
authorizes trusted-reference enrollment.

The correction verbs have deliberately different effects:

- **Same** converts the reviewed candidate into operator-confirmed Person evidence in
  Unsorted. It does not authorize a trusted reference.
- **Different** removes/rejects that candidate and writes a durable face-to-Person
  cannot-link. **This is not _name_** runs this exact transaction.
- **Not sure** changes neither identity truth nor constraints.
- **Change person** confirms the explicitly selected replacement and adds a cannot-link
  to the old Person.
- **Ignore this face** keeps the analysis but excludes the observation from matching.
  **Not a face** records the detector correction separately.
- **Remove assignment**, **delete face-analysis data**, and **delete media** are distinct
  actions. Face actions never delete the media file.

Use **Draw missing face** in Edit faces to drag a normalized region over a still image.
Facial stores the region in orientation-safe coordinates. If landmarks/alignment are not
valid, the region may still be assigned manually but no embedding is generated and it
cannot become trusted matcher evidence. Trusted enrollment independently requires an
operator-confirmed assignment, explicit Look membership, explicit trusted-reference
authorization, the active model generation, and every alignment, quality, pose,
diversity, provenance, and embedding fence.

Merge, split, batch correction, and Person removal always show the exact affected
Person/Look/face/media counts before confirmation and operate on the canonical selection,
not only the rendered page. In **Match → People**, load or refresh the canonical face
page for the source Person, select stable FaceIds across pages, and explicitly choose a
target Person before reassignment or split. Selection persists while paging, but every
submitted batch is bounded to 1,024 faces so its typed inverse remains restart-safe.
Applied operations write a durable operation ID. **Undo last correction** in Edit faces,
or the corresponding typed automation action, uses that inverse after restart and
reverts only rows still owned by the operation; later unrelated imports are never
erased. A stale revision or changed row fails closed and leaves current identity truth
intact.

The Edit-faces header always exposes **Refresh faces**. This editor-local route re-reads
the canonical Match face projection for the currently open media key even when navigation
did not change that key, so it bypasses the normal key-change cache route. While that read
or a correction receipt is pending, every editor mutation control is locked. If the read
fails, the same control becomes **Retry refresh**; use it to retry the same media key. A
successful retry restores the face rows and changes the control back to **Refresh faces**.

No-context automation uses the typed `match_correction` UI intent. Its payload contains
the closed action vocabulary, sorted unique stable FaceIds, action-specific Person/Look/
operation IDs, media identity where required, and exact schema/model/catalog plus
Face/Person revision maps. A one-media correction may use the compact media fence;
cross-media batches must provide an exact `face_media` map from every FaceId to its
media key and fingerprint. Manual regions additionally require finite normalized bounds,
source dimensions, and EXIF orientation `1..8`. Destructive and batch actions require
`confirmed: true`. The accepted receipt is only queue admission; the terminal
`match_correction` receipt and durable Match operation ID prove the mutation.
Use receipt-backed `open_media_faces` first to retrieve the complete current Media face
projection, including revision fences, candidate provenance, source geometry, and durable
Undo candidates. Use paged `open_person_faces` to retrieve canonical Person inventory and
the current Face/Person/media fences. Before merge or Person removal, send the receipt-backed
`person_edit_preflight` intent with the source Person ID and, for merge, the distinct target
Person ID. Use only the returned action-specific `merge.preview_id` or `remove.preview_id` as
the correction `operation_id`, together with that preview's exact Person revisions and
catalog revision. Before split, request its exact action-specific split preflight for the
source Person, target Person, and sorted selected FaceIds, then use only that returned split
`preview_id`; a face-page token is inventory context, not authorization to mutate. Never
synthesize a preview ID or reuse one after any identity, assignment, constraint, or trusted-
reference mutation. Every supported multi-face correction first uses the closed
`match_batch_correction_preflight` intent. Its terminal receipt returns an exact,
action-specific full preview. Apply must echo that entire preview unchanged, set
`operation_id` to its `preview_id`, and set `confirmed: true`; a loading, unavailable,
stale, mismatched, or over-4,096-row preview withholds only that action. **Not sure**
explicitly reports zero topology deltas.

### Copyable correction and receipt flow

Write each envelope below to `<api_root>/commands/<action_id>.json`, run the queue,
then poll `<api_root>/receipts/<action_id>.json`. The first `accepted` receipt proves
only that a live-GUI intent was queued. Wait for the same receipt to become `applied`
or `rejected`. Replace every example ID, revision, generation, media key, and
fingerprint with values from the latest `open_media_faces`, `open_person_faces`, or
preflight terminal receipt; the numbers below are examples, not defaults.

Single-face **Different** (the other single-face verbs use the same fences and a
different closed `action`):

```json
{
  "action_id": "084-single-different-001",
  "protocol_version": 1,
  "actor": "model-a",
  "kind": "match_correction",
  "action": "different",
  "face_ids": ["face-0001"],
  "person_id": "person-source",
  "media_key": "photos/a.jpg",
  "media_fingerprint": "sha256:current-a",
  "expected_revisions": {
    "schema_generation": "match-schema-v2",
    "model_generation": "arcface-generation-7",
    "catalog_revision": 41,
    "person_revisions": {"person-source": 12},
    "face_revisions": {"face-0001": 8}
  },
  "confirmed": true
}
```

Batch **Same** starts with a preview-only request using sorted FaceIds and an exact
`face_media` entry for every FaceId. It has no operation ID or preview and must keep
`confirmed: false`:

```json
{
  "action_id": "084-batch-same-001",
  "protocol_version": 1,
  "actor": "model-a",
  "kind": "match_batch_correction_preflight",
  "action": "same",
  "face_ids": ["face-0001", "face-0002"],
  "person_id": "person-source",
  "face_media": {
    "face-0001": {"media_key": "photos/a.jpg", "media_fingerprint": "sha256:current-a"},
    "face-0002": {"media_key": "photos/b.jpg", "media_fingerprint": "sha256:current-b"}
  },
  "expected_revisions": {
    "schema_generation": "match-schema-v2",
    "model_generation": "arcface-generation-7",
    "catalog_revision": 41,
    "person_revisions": {"person-source": 12},
    "face_revisions": {"face-0001": 8, "face-0002": 3}
  },
  "confirmed": false
}
```

Wait for that intent's terminal `applied` receipt. Its `result` is the full typed
preview. Echo it byte-for-byte as `batch_preview` and copy `result.preview_id` to
`operation_id`. The illustrative object below is complete; never synthesize its
digests, counts, fences, planned ID, or timestamp:

```json
{
  "action_id": "084-batch-same-apply-001",
  "protocol_version": 1,
  "actor": "model-a",
  "kind": "match_correction",
  "action": "same",
  "face_ids": ["face-0001", "face-0002"],
  "person_id": "person-source",
  "operation_id": "batch-preview-id-from-terminal-receipt",
  "batch_preview": {
    "preview_id": "batch-preview-id-from-terminal-receipt",
    "action": "same",
    "source_person_id": "person-source",
    "face_ids": ["face-0001", "face-0002"],
    "person_ids": ["person-source"],
    "look_ids": [],
    "media_keys": ["photos/a.jpg", "photos/b.jpg"],
    "affected_counts": {"persons": 1, "looks": 0, "faces": 2, "media": 2},
    "delta_counts": {"persons": 0, "looks": 0, "template_sets": 0, "faces": 0, "embeddings": 0, "assignments": 2, "constraints": 0, "trusted_members": 0, "trusted_search": 0, "dispositions": 0, "suggestions": 2},
    "required_reversible_rows": 4,
    "correction_delta_row_limit": 4096,
    "within_limit": true,
    "schema_generation": "match-schema-v2",
    "model_generation": "arcface-generation-7",
    "identity_revision": 29,
    "catalog_revision": 41,
    "fences": [
      {"face_id": "face-0001", "face_revision": 8, "media_key": "photos/a.jpg", "media_fingerprint": "sha256:current-a", "assignment_operation_id": null, "schema_generation": "match-schema-v2", "model_generation": "arcface-generation-7", "identity_revision": 29, "catalog_revision": 41, "person_revisions": {"person-source": 12}},
      {"face_id": "face-0002", "face_revision": 3, "media_key": "photos/b.jpg", "media_fingerprint": "sha256:current-b", "assignment_operation_id": null, "schema_generation": "match-schema-v2", "model_generation": "arcface-generation-7", "identity_revision": 29, "catalog_revision": 41, "person_revisions": {"person-source": 12}}
    ],
    "provenance_digest": "from-terminal-receipt",
    "delta_digest": "from-terminal-receipt",
    "planned_operation_id": "from-terminal-receipt",
    "planned_at": "from-terminal-receipt"
  },
  "face_media": {
    "face-0001": {"media_key": "photos/a.jpg", "media_fingerprint": "sha256:current-a"},
    "face-0002": {"media_key": "photos/b.jpg", "media_fingerprint": "sha256:current-b"}
  },
  "expected_revisions": {
    "schema_generation": "match-schema-v2",
    "model_generation": "arcface-generation-7",
    "catalog_revision": 41,
    "person_revisions": {"person-source": 12},
    "face_revisions": {"face-0001": 8, "face-0002": 3}
  },
  "confirmed": true
}
```

Merge/remove preflight (omit `target_id` for removal), followed by a merge using
the terminal receipt's `merge.preview_id`, catalog revision, and exact Person revisions:

```json
{
  "action_id": "084-person-preflight-001",
  "protocol_version": 1,
  "actor": "model-a",
  "kind": "match_intent",
  "action": "person_edit_preflight",
  "id": "person-source",
  "target_id": "person-target"
}
```

```json
{
  "action_id": "084-merge-001",
  "protocol_version": 1,
  "actor": "model-a",
  "kind": "match_correction",
  "action": "merge_people",
  "person_id": "person-source",
  "target_person_id": "person-target",
  "operation_id": "merge-preview-id-from-terminal-receipt",
  "expected_revisions": {
    "schema_generation": "match-schema-v2",
    "model_generation": "arcface-generation-7",
    "catalog_revision": 41,
    "person_revisions": {"person-source": 12, "person-target": 5},
    "face_revisions": {}
  },
  "confirmed": true
}
```

For removal, use `action: "remove_person"`, omit `target_person_id`, and use
`remove.preview_id` plus only the source Person revision.

Split has its own closed, read-only, receipt-backed preflight. It validates the exact
source/target Persons, sorted bounded FaceIds, all Face/Person revisions, and every
Face/media fence before returning a terminal `preview_id`:

```json
{
  "action_id": "084-split-preflight-001",
  "protocol_version": 1,
  "actor": "model-a",
  "kind": "match_split_person_preflight",
  "source_person_id": "person-source",
  "target_person_id": "person-target",
  "face_ids": ["face-0001", "face-0002"],
  "face_media": {
    "face-0001": {"media_key": "photos/a.jpg", "media_fingerprint": "sha256:current-a"},
    "face-0002": {"media_key": "photos/b.jpg", "media_fingerprint": "sha256:current-b"}
  },
  "expected_revisions": {
    "schema_generation": "match-schema-v2",
    "model_generation": "arcface-generation-7",
    "catalog_revision": 41,
    "person_revisions": {"person-source": 12, "person-target": 5},
    "face_revisions": {"face-0001": 8, "face-0002": 3}
  }
}
```

```json
{
  "action_id": "084-split-001",
  "protocol_version": 1,
  "actor": "model-a",
  "kind": "match_correction",
  "action": "split_person",
  "face_ids": ["face-0001", "face-0002"],
  "person_id": "person-source",
  "target_person_id": "person-target",
  "operation_id": "split-preview-id-from-terminal-receipt",
  "face_media": {
    "face-0001": {"media_key": "photos/a.jpg", "media_fingerprint": "sha256:current-a"},
    "face-0002": {"media_key": "photos/b.jpg", "media_fingerprint": "sha256:current-b"}
  },
  "expected_revisions": {
    "schema_generation": "match-schema-v2",
    "model_generation": "arcface-generation-7",
    "catalog_revision": 41,
    "person_revisions": {"person-source": 12, "person-target": 5},
    "face_revisions": {"face-0001": 8, "face-0002": 3}
  },
  "confirmed": true
}
```

Undo uses the durable operation ID from the applied mutation receipt:

```json
{
  "action_id": "084-undo-001",
  "protocol_version": 1,
  "actor": "model-a",
  "kind": "match_correction",
  "action": "undo",
  "operation_id": "operation-id-from-applied-receipt",
  "expected_revisions": {
    "schema_generation": "match-schema-v2",
    "model_generation": "arcface-generation-7",
    "catalog_revision": 42,
    "person_revisions": {},
    "face_revisions": {}
  }
}
```

Manual face creation uses the latest `open_media_faces` terminal receipt's source
geometry and fingerprint. Include `person_id` plus its exact revision to assign the
new face immediately; omit both to create it unassigned:

```json
{
  "action_id": "084-manual-face-001",
  "protocol_version": 1,
  "actor": "model-a",
  "kind": "match_correction",
  "action": "manual_face",
  "person_id": "person-source",
  "media_key": "photos/a.jpg",
  "media_fingerprint": "sha256:current-a",
  "normalized_bounds": {
    "left": 0.18, "top": 0.12, "width": 0.27, "height": 0.36,
    "source_width": 4032, "source_height": 3024
  },
  "exif_orientation": 6,
  "expected_revisions": {
    "schema_generation": "match-schema-v2",
    "model_generation": "arcface-generation-7",
    "catalog_revision": 41,
    "person_revisions": {"person-source": 12},
    "face_revisions": {}
  }
}
```

Stale recovery is always re-read, never field patching: retain the rejected receipt,
issue fresh `open_media_faces` or `open_person_faces`, rerun the relevant merge/remove
or split preflight, and create a new action ID whose complete fence set comes from those
new terminal receipts. Never reuse the rejected action ID or a previous preview ID.

Recovery: refresh the selected photo after a successful correction to reload the immutable
per-media projection. If a revision fence rejects, do not retry with guessed revisions;
refresh, inspect the new stable IDs/revisions, and deliberately reissue the action. Match
automatic analysis can remain operator-paused while manual correction and Undo run.

</topic>

<topic id="timeline-tab" summary="Timeline tab — professional public-activity chronology and research intake" wp="WP-077">

## Timeline tab

The Timeline tab is a read-oriented projection over a timeline project's canonical
Obsidian stores and Facial's separate SurrealDB research-intake ledger. Paste any
folder at or below the project into **Timeline project folder**, then choose **Load /
refresh**. Facial walks upward to `timeline-maintenance.yaml`, so the vault and project
may move without changing the application.

Use the left rail to select a group and then all members or one member. The five views
serve different questions:

- **Overview** shows canonical event, planned-event, source, and intake counts plus
  recent canonical activity.
- **Events** shows chronological occurrence cards and standalone publication cards.
  Results are cached for the active subject/filter/order and shown in bounded pages of
  25 cards. Expand a card for Summary, People, Media, or Evidence. Media scrolls
  inside the expanded card and **Copy link** copies without opening an external window.
- **Planned** shows announced schedules and their latest append-only transition. A
  passed scheduled date is not displayed as a verified occurrence.
- **Sources** shows the canonical source registry first and raw captured proposals
  under **Research intake · not promoted**. Intake never appears as a verified event.
- **Coverage** reports loaded counts and explicitly avoids claiming that a source lane
  is complete without cursor and failure records.

Occurrence, publication, and scheduled times have explicit labels and retain the
precision stored in the vault. Unknown time, location, and participation remain
unknown. The Timeline view never infers a private location or turns a group-level
publication into member attendance.

</topic>

<topic id="project" summary="Project tab — name the job, import images, and list models">

## Project tab

**What it is**
The Project tab is your starting point. It is where you name the batch of photos you
are working on, bring your images into the app, and keep a short list of the people
(models) you are sorting photos for. Think of it as setting up the job before you do
any reviewing.

**When to use it**
Use it at the very beginning, whenever you start working on a new set of pictures. If
you have only ever used the Compare tab to look at photos side by side, the Project
tab is the step that happens *before* that: it is how the pictures get into the app
and how you label the job so everything stays organized.

**How to use it**
The tab is split into three drop-down sections. You can open or close each one by
clicking its title.

1. **Project & worktrees** (the top section):
   - Type a name for this batch into the **Project name** box (for example, the
     model's name or the shoot date). This is just a label so you can tell your jobs
     apart.
   - Leave the **Work in place / source parent** checkbox unticked for now. Unticked
     means the app makes its own copies of your photos and never changes your
     originals (the safe default). The line of text right under the checkbox tells
     you which mode you are in.
   - You usually do **not** need the **New worktree** button. The app makes its own
     work folder automatically when you run things. Only click it if you specifically
     want a fresh, separate internal folder.
   - The **Worktrees** list shows past work folders grouped by project name. You can
     click one to switch back to it, but for everyday use you can ignore this list.

2. **Import images** (the middle section):
   - Click into the big box and type or paste the location of your photos — one per
     line. You can point to a single picture or to a whole folder (the app will look
     through the folder and everything inside it).
   - Click the **Import images** button.
   - A short summary line appears telling you what was brought in. Note there is no
     pop-up "browse" window anywhere in this app — you always type or paste the
     location as text.

3. **Models** (the bottom section):
   - To add a person you are curating photos for, type their name in the **New
     model** box, optionally add a short description underneath, and click **Add
     model**.
   - The list above shows the models you have already added.

**What you get**
After these steps you have a named job with your photos loaded into the app and ready
to be scored, compared, or sorted on the other tabs. Imported photos are copied into
the app's own images folder (unless you turned on "Work in place"), so your originals
are left untouched. The Compare tab and the analysis tabs will now have something to
work with.

**Good to know**
- The app never touches your original files in the normal (copy) mode — it works on
  copies. That is deliberate and safe.
- Two important settings used to live here but now live under **Settings → App**: the
  **Workspace root** (where the app keeps its working files) and the **Copy / output
  folder** (where copies and results are written). The note at the top of the Project
  tab points you there. You must set the copy/output folder before you can run any
  analysis or sorting.
- Unsupported file types (anything that is not a normal image like jpg or png) are
  simply skipped during import — they will not cause an error. Supported types are
  jpg, jpeg, png, webp, bmp, tif, tiff, and gif.

**For automation (LLMs):** This tab maps to these surfaces. UI-intents (need a
running GUI): `set_project --project NAME`, `set_worktree --worktree PATH`,
`set_in_place [--in-place]`, `import_paths --project NAME [--image PATH ...]
[--in-place]`, and `select_tab --tab project`. Backend (headless) equivalents:
`list_worktrees` (project → run dirs) and `start_run --project NAME --image PATH ...
--feature KEY ...`, which ingests and runs in one step without the GUI. There is no
headless command to add a model. Workspace root and copy/output location are set via
**Settings → App** or `set_workspace_root --path DIR` / `set_copy_location --path DIR`.

</topic>

<topic id="quality-iq" summary="Quality & IQ tab — pick automatic photo-grading checks">

## Quality & IQ tab

**What it is**
This is where you pick the automatic "photo grading" checks you want the app to run
on a batch of images. The app can score things like sharpness, exposure, focus on the
eyes, overall composition, and a general quality rating for each picture, so you do
not have to judge every shot by eye.

**When to use it**
Use it when you have a folder of images and you want the app to grade them for you
instead of comparing them one by one. It is the step that lets you later separate the
good keepers from the weak or rejected shots automatically.

**How to use it**
1. Open the **Quality & IQ** tab. You will see a short description line and a
   scrollable list of grading checks, each with a tick box.
2. Tick the checks you want to run. The general-purpose quality score is a good
   default; you can add composition and face/sharpness checks for more detail.
3. You can tick as many as you like. (Tip: if you only see "No features mapped to this
   tab", the plugins have not loaded yet — see the Good to know note below.)
4. That is all you do here. Ticking a box just adds that check to your selection —
   nothing runs yet.
5. Go to the **Run** tab and press **Run selected features** to actually
   grade the images. (Before that, make sure you have imported your images on the
   Project tab and set a copy/output folder under **Settings → App**, or the Run button stays
   disabled.)

**What you get**
Each check you ticked produces a per-image score sheet for the whole batch — for
example a 0–100 quality number and a quality band like "excellent / good / usable /
weak / reject" for every image. After the run, the results appear in the **Run**
tab under "Run summary", and you can then use the **Sort** action there to
automatically split the batch into keep / review / cull folders based on these scores.
So the payoff is: tick a few boxes here, and the app does the tedious grading and
sorting for you.

**Good to know**
- Ticking boxes does nothing on its own — the grading always runs from the **Run**
  tab. Think of this tab as your checklist, and Run as the "go"
  button.
- Your ticks stay selected when you switch tabs, so you can set them up here, then
  walk over to Run.
- If the list says "No features mapped to this tab", click **Refresh plugins** on the
  Run tab to reload the available checks, then come back.
- These quality scores are honest, useful heuristics for triage, not lab-grade
  measurements — treat them as a fast first pass to separate obvious keepers from
  obvious rejects.

**For automation (LLMs):**
- Open this tab as a ui-intent: `facial-cli select_tab --tab quality_iq`.
- Tick/untick checks via `facial-cli set_features --feature facet:quality_pass --feature
  python-ofiq:scalar_quality ...` (Quality & IQ holds all `facet:*` except
  `duplicate_pass`/`burst_blink_pass`/`diagnostics_pass`, plus all `python-ofiq:*` and
  all `ediffiqa:*`); unknown keys are dropped.
- List the exact feature keys with `facial-cli list_features`. Selection is reflected in
  `selected_features` from `facial-cli get_state`.
- These are ui-intents (need a running GUI to apply). To run fully headless instead,
  skip the tab and use the backend command directly: `facial-cli start_run --project NAME
  --image PATH --feature facet:quality_pass ...`.

</topic>

<topic id="identity" summary="Identity tab — switch on face recognition and tick identity checks">

## Identity tab

**What it is**
The Identity tab is where you switch on the app's face-recognition "engine" so it can
tell whether the person in your photos is the same person you care about. Until you
turn it on, the app cannot judge identity at all.

**When to use it**
Use it when you are working with one specific model/person and you want the app to
help you confirm a face is really her (and flag the ones that are not, or that show no
clear face). You set this up once at the start of a working session, then you can lean
on identity checks for the rest of your sorting and comparing.

**How to use it**
1. Open the **Identity** tab.
2. In the **Model path (ArcFace ONNX)** box, point the app to the face-recognition
   model file. This is the brain that recognizes faces. If the box is empty, the
   engine stays off.
3. The **Detector path (YuNet ONNX, optional)** box is optional. The app already has
   a built-in face finder, so you can leave this blank. Only fill it in if someone
   gave you a specific detector file to use instead.
4. Click **Set identity engine**.
5. Read the status line that appears right under the button. If it says **loaded**,
   the engine is on and ready. If it starts with **error:**, the engine did not turn
   on. Read the message, fix the file you pointed to, and click the button again.
6. Below the line "All deepface identity features," tick the identity checks you want
   to use. Each one you tick gets added to the list the app will run later (the actual
   running happens over on the Run tab).

**What you get**
Once the status line says "loaded," the identity engine is active for the whole
session. From then on the app can compare faces and give an honest verdict instead of
guessing. Any identity checks you ticked here are now selected and ready to run. If
the engine is off, the app simply reports that identity is unavailable rather than
faking an answer, so you never get a fake "match."

**Good to know**
- The detector box is genuinely optional. Leave it empty and the built-in face finder
  is used. Filling it in only matters if you were handed a specific file.
- A "loaded" status is what you want before relying on any identity result. If you
  skip this tab, identity checks have nothing to run on.
- The model file is large and only needs to be set once per session. The status line
  is your proof it worked.
- For the full list of files the engine can use (and how to provision them outside the
  GUI), see the reference section "Identity model provisioning."

**For automation (LLMs):**
- `facial-cli identity_status` reports availability and provenance; `facial-cli match_faces
  --image PATH` reports redacted per-face inference; `facial-cli identity_gate
  --image PATH` and `facial-cli identity_gate_dir --dir DIR` run identity verdicts;
  `facial-cli identity_dedup --dir DIR` groups near-duplicate faces.
- UI-intents: `select_tab` with `tab="identity"` opens this tab in a live GUI;
  `set_features` with `feature_keys` ticks the `deepface:*` identity checks shown
  here.

</topic>

<topic id="duplicates" summary="Duplicates tab — tick checks that find copies, look-alikes, and bursts">

## Duplicates tab

**What it is**
The Duplicates tab is where you tick on the checks that hunt for repeated and
near-repeated photos in your batch: exact copies, look-alikes that are almost
identical, and burst-shot runs where you fired off many frames of the same moment
(including ones where someone blinked). It is the "find the same picture over and
over" toolbox.

**When to use it**
Use it when a folder feels bloated with shots that are basically the same: the same
export saved twice, ten near-identical frames from a burst, or two pictures so close
you would only ever keep one. Turning these checks on tells the app to flag those
clusters so you do not have to eyeball every pair yourself. It pairs naturally with
the Compare tab: Compare lets you eyeball folders, Duplicates lets the app point out
the repeats for you.

**How to use it**
1. Open the **Duplicates** tab. You will see a short line at the top ("All imagededup
   features + facet duplicate_pass / burst_blink_pass.") and a scrolling list of
   checkboxes underneath. Each checkbox is one duplicate-finding check.
2. Tick the checkbox for each check you want to run. You can tick one, several, or all
   of them. Plain-language guide to what each one looks for:
   - **Exact duplicate / hash duplicate checks** — finds files that are the same
     picture (true copies), and groups them so you can see each set of repeats
     together.
   - **Near-duplicate (look-alike) check** — finds pictures that are not identical but
     are so close they are effectively the same shot.
   - **Remove-candidates check** — goes one step further and builds a conservative
     suggested "you could drop this one" list, keeping the best of each look-alike
     pair.
   - **Burst / blink check** — spots runs of rapid-fire frames of the same moment,
     points out which frames have closed eyes, and recommends one frame to keep per
     burst.
3. Ticking a box only **selects** the check; it does not run anything yet. Selecting
   here adds it to the app's shared selection list.
4. Go to the **Run** tab and press **Run selected features** to actually run
   everything you ticked (across Duplicates and any other tab). A copy/output folder
   must be set first, or the Run button stays greyed out.

**What you get**
Nothing on your original photos changes — these checks only look and report. After the
run finishes, the Run tab shows a short summary line for each check (done or
failed), and the findings are written out as results you can open: groups of exact
copies, lists of look-alike pairs, a suggested remove list, and burst groups with a
recommended keeper and blink flags. From there you can use **Sort run into folders**
(on the Run tab) to copy your images into keep / review / cull buckets, which
uses these duplicate and blink findings to decide what lands in "cull."

**Good to know**
- This tab is a checklist, not a Run button. Ticking boxes here does nothing until you
  press Run on the Run tab.
- The remove-candidates and burst checks only ever *suggest* what to drop — they never
  delete anything. You stay in control; deletion is your decision.
- Treat the suggestions as a smart shortlist, not a final verdict. For anything
  borderline, open the Compare tab and look at the pair yourself before culling.

**For automation (LLMs):**
Open this tab with the `select_tab` ui-intent, vocab `duplicates` (CLI: `facial
select_tab --tab duplicates`). The checkboxes correspond to feature keys
`imagededup:hash_duplicates`, `imagededup:cnn_duplicates`,
`imagededup:remove_candidates`, `facet:duplicate_pass`, and `facet:burst_blink_pass`;
select them with `set_features --feature <key> ...` and trigger the run with
`start_run_ui` (or run fully headless with the backend `start_run --feature <key>
...`). Headless layout snapshot: `facial-cli ui-inspect --tab duplicates`.

</topic>

<topic id="run-debug" summary="Run tab — run your checks, watch results, and sort into folders">

## Run tab

**What it is**
This is the tab where you actually press "go." You pick which checks you want done on
your pictures, run them, and then watch the results come in. The behind-the-scenes
debug panels that used to live here have moved to **Settings → App → Advanced / Debug**; this
tab now focuses on running checks, reading the summary, and sorting the batch.

**When to use it**
Use it after you have chosen your photos and decided which checks to run (for example,
quality checks or duplicate-finding from the other tabs). Come here when you are ready
to start the actual run, when you want to see whether a run finished, or when you want
the app to automatically split a finished batch into "keep," "review," and "cull"
piles.

**How to use it**
1. Look at the top line, "Selected features." This tells you how many checks are
   turned on right now and lists them. If it says zero, go turn some on in the other
   tabs first.
2. If you have added new tools and they are not showing up, click **Refresh plugins**
   to reload the list (note: this also clears your current selection, so re-pick your
   checks afterward).
3. Make sure you have set an output folder. If you have not, you will see a message
   telling you to set a "copy output folder" first, and the run button will not work.
   You set this in **Settings → App → Workspace settings**.
4. Click **Run selected features** (the play button) to start. The app works on the
   photos you have imported.
5. Watch **Run summary** fill in. Each line shows a check and whether it passed or
   failed, plus a short message.
6. When a run is finished, you can sort it automatically. Scroll to **Sort run into
   folders**. Leave the "Run id" box blank to sort the most recent run. Click **Sort
   now**.
7. By default, sorting makes copies into "keep," "review," and "cull" folders inside
   your output folder. Your originals are never moved or deleted. If you would rather
   choose your own three folders, tick **Work in parent folder** and type a folder
   path for each pile.

**What you get**
- A live list of results in **Run summary**, showing every check and whether it passed
  or failed.
- The **Run output** box shows where the app saved the results file for this run.
- After sorting, your photos are copied (not moved) into three piles: **keep** (the
  good ones), **review** (borderline, worth a second look), and **cull** (rejects,
  blanks, blinks, or duplicates). A status line tells you how many landed in each
  pile.
- The behind-the-scenes panels — the live **Events** list, **Last applied model
  action**, **Last receipt**, **AppStateSnapshot**, and **Artifact links** — are no
  longer on this tab. They now live under **Settings → App → Advanced / Debug**. You do not
  need them for normal use, but they are there if something goes wrong and you want to
  look closer (see the App settings section).

**Good to know**
- Sorting only copies files. Nothing is ever overwritten or deleted, so it is safe to
  run.
- If "Sort now" complains, it usually means there is no finished run yet, or the run
  id box is empty and there is no recent run to fall back to. Run your checks first.
- This tab never opens any pop-up windows or extra programs. Everything stays inside
  the app.
- How sorting decides: a picture lands in **cull** if it is on the
  remove-candidates list, marked keep:false, a blink frame, or scored "reject"; in
  **review** if it scored "weak"; and in **keep** otherwise.

**For automation (LLMs):**
This tab is exposed for headless and GUI driving. Read live state with `facial
get_state` (returns the full `AppStateSnapshot`, `active_tab` = `run_debug`). Open the
tab via the `select_tab --tab run_debug` ui-intent. Run features headlessly with
`facial-cli start_run` or, against a live GUI, the `start_run_ui` ui-intent (which presses
"Run selected features"). Check progress with `facial-cli get_run_status --run-id ID`,
results with `facial-cli get_run_summary --run-id ID`, and files with `facial-cli
list_artifacts --run-id ID`. Sort a finished run with `facial-cli sort_run --run-id ID
[--in-parent --keep-dir DIR --review-dir DIR --cull-dir DIR]`.

</topic>

<topic id="compare" summary="Compare tab — view folders side by side without changing files">

## Compare tab

**What it is**
The Compare tab is the visual side-by-side light table: open folders next to each
other and flip through their pictures, so you can judge which images or which version
of a batch looks best with your own eyes. It is the operator compare tool and should
not be renamed to Lanes.

**When to use it**
Use it whenever you need to *look* at pictures rather than score them with a tool.
Common situations: picking the best shot out of a folder, comparing two exports of the
same shoot to see which came out better, or eyeballing a batch before you decide what
to keep. The visual compare mode does not change, sort, or delete anything — it is
purely for viewing and judging.

**How to use it**
1. You start with visible compare panes. Use the **2**, **4**, or **8** preset buttons
   in the top bar to expand the workspace quickly, or use **+ Pane** / **- Pane** for
   one-at-a-time changes. You can have up to 16 compare panes.
2. In a pane, click **Browse...** to open the in-app folder picker. Click a folder to
   step into it, use **Up** to go back out, and confirm with **Use this folder**.
   (Nothing pops open outside the app — it all happens inside Facial.) If you already
   know the folder path, you can paste it into the box instead and press Enter.
3. If you want the pictures inside sub-folders included too, tick **Include
   subfolders**. The pane reloads automatically.
4. Flip through the images with the **Prev** / **Next** buttons under the picture, by
   rolling the **mouse wheel** while hovering over the picture, or with the **left/
   right arrow keys** (the arrows move whichever pane your mouse is hovering over).
5. Open files from the list or image area with **Open file** from right-click context
   menus, or press **Ctrl/Cmd+O** for the active pane.
6. To jump straight to a specific image, type its number into the small **go to** box
   at the bottom of the pane and press Enter.
7. (Optional) Give each pane a name in the small name box at the top — handy when
   several panes are open so you remember which batch is which.
8. (Optional) Use **Clone** to add another pane with the last pane's folder and
   recursive setting copied over. It does not copy decoded images or runtime state.
9. (Optional) Turn on **Sync panes** in the top bar to move every pane together at the
   same time — perfect for comparing two versions of the same shoot picture-for-
   picture. Leave it off and each pane moves on its own.

**What you get**
A clean, full-size view of the current picture in each pane, sitting on a white mat
like a print on a contact sheet. Under each picture you see the file name (hover it to
see the full location) and a counter showing where you are, like "12 / 340". Nothing
is saved, moved, or altered — the result is simply that you can see and compare the
images and make your own decision about them.

**Good to know**
- The **Prev/Next** buttons stay greyed out until a folder has finished loading. Very
  large folders load their list first, then show pictures one at a time, so the screen
  may say "loading" for a moment.
- Compare is designed for folders with thousands of images. The UI shows counts,
  current image, and status; it does not try to draw every file path on screen.
- **Anchors** (top bar) pins your identity reference pictures as a small strip above
  the compare panes, so you can keep "what the right person looks like" in view while you
  judge. It is only available when a reference folder has been set up; if the button
  is greyed out, hover it for the hint.
- The previous picture stays on screen while the next one loads, so flipping never
  leaves you staring at a blank panel.
- Right-click on an item, the image, or the list body for Explorer-style list actions:
  **Open file**, **Copy**, **Paste**, **Delete**, and bulk selection actions (**Select all / none / invert**).

**For automation (LLMs):**
Open this tab with the ui-intent `select_tab --tab compare`. A headless layout snapshot
is available with `facial-cli ui-inspect --tab compare`; it produces the canonical
`compare.svg` / `compare.layout.json` snapshot. `--tab lanes` remains accepted as a
temporary compatibility alias, but it still opens/captures Compare.

For model/automation work, use lane commands when one project has several large folders
and you want each folder to become its own explicit unit of work instead of forcing one
serial run over everything. Headless lane state is available through `list_lanes`,
`set_lane`, `scan_lane`, `scan_all_lanes`,
`claim_lane`, `release_lane`, and `lane_status`; these commands write normal JSON
receipts and persist state under `<workspace_root>/.facial/lanes/`. Bounded per-lane
batch processing is available through `start_lane_batch` and
`start_all_lane_batches`.

</topic>

<topic id="options" summary="Settings App category — set output/workspace folders, choose theme and text size, and reach Advanced / Debug">

## App settings (Settings → App)

**What it is**
The **App** category in the unified Settings window is where you tell the app two important
"where" things (where it should keep its working files, and where it should save the
pictures and results it produces), and where you set how the app looks (light or dark,
and how big the text is).

The App category has two sub-tabs across the top: **Preferences** (the everyday
settings described below) and **Advanced / Debug** (the behind-the-scenes panels moved
here from the Run tab). The view opens on **Preferences** by default; non-technical
operators can ignore the Advanced / Debug sub-tab entirely.

**When to use it**
Use it right at the start, before you run anything, to point the app at the folders
you want it to use. Also come back here any time the text feels too small or too big,
or you want to switch between a light and a dark look. Setting the output folder here
is the thing that unlocks the rest of the app, so it is a natural first stop for a new
project.

**How to use it**
1. Click **Settings** beside **Refresh**, then choose **App**. It opens on the
   **Preferences** sub-tab, where all the everyday settings below live.
2. Under **Workspace**, look at the **Copy output folder** box. This is where the app
   saves the pictures it works on and the results it produces. Type or paste a folder
   path into it and click **Set**. If this box is empty, the app shows a reminder that
   it is required, and runs and sorting will not start until you fill it in.
3. (Optional) Under **Workspace root**, you can point the app at a different project's
   working area by typing a folder path and clicking **Set workspace**. Most of the
   time you can leave this as it is. After you set either folder, a short status line
   confirms it worked or explains the problem.
4. Under **Interface**, click **Paper (light)** for a bright look or **Ink (dark)**
   for a dark look. The whole app changes the instant you click.
5. Still under **Interface**, drag the **Font size** slider left for smaller text or
   right for bigger text. The text resizes as you drag so you can see the effect live.
   The available range is small to large (about 12 up to 40).
6. If you ever want the original text size back, click **Reset to default (19 pt)**.
7. At the bottom, read the **Current configuration** lines. These just show you, in
   plain text, the current settings: which settings file is in use, the current font
   size, the in-place default, and which folders are active. Nothing here is a button;
   it is for reference.
8. (Optional, for troubleshooting) Switch to the **Advanced / Debug** sub-tab at the
   top to see the behind-the-scenes panels that used to sit on the Run tab: the live
   **Events** stream, **Last applied model action**, **Last receipt**,
   **AppStateSnapshot**, and **Artifact links**. These are status and diagnostic
   details, useful when something goes wrong or when an LLM/agent is driving the app.
   Non-technical operators can ignore this sub-tab; nothing here changes your pictures
   or settings.

**What you get**
Once the **Copy output folder** is set, the rest of the app comes to life: you can run
features and sort pictures, and everything the app produces lands in that folder. Your
theme and font-size choices take effect immediately and are remembered, so the next
time you open the app it looks exactly the way you left it. The window's own size and
position are also remembered between sessions.

**Good to know**
- The output folder is a gate. If runs or sorting refuse to start, the most common
  reason is that this folder is still empty here. Set it and try again.
- There are no pop-up "browse for folder" windows anywhere in this app. You type or
  paste the folder path into the box yourself, on purpose.
- Theme and font size are looks only. Changing them never changes your pictures, your
  results, or any run; they are purely how the app appears to you.

**For automation (LLMs):**
This tab maps to the `select_tab --tab options` ui-intent (vocab value `options`). The
two workspace fields are backed by headless backend commands: `facial-cli
set_workspace_root --path DIR` and `facial-cli set_copy_location --path DIR`; current
values appear in `facial-cli get_state` (`workspace_root`, plus copy-location state in the
status bar). Theme and font size are display-only with no headless command
(`FACIAL_THEME` and `FACIAL_FONT_SIZE` set them at startup). The whole tab can be
rendered headlessly for inspection with `facial-cli ui-inspect --tab options`.

</topic>

<topic id="ref-headless-cli" summary="Reference — the headless CLI: subcommands, flags, and examples" ingestable="true">

## Reference: Headless CLI

> **This is the reference / automation half of the manual.** The sections from here
> down are the technical surfaces — the CLI, the command/receipt API, schemas, paths,
> recovery, and provisioning. Operators using the GUI do not need them.

`facial.exe` is GUI-only. Terminal and model commands run through `facial-cli.exe`; the
egui GUI is never launched by them. Exit codes: `0` = ok/accepted/applied; `1` =
error/rejected/parse failure.

In an installed build, shortcuts target `facial.exe` directly. The GUI resolves its
writable config and default workspace internally below `%LOCALAPPDATA%\Facial`; it does
not need a `.cmd` launcher or launcher-populated environment. Development and controlled
automation may still override roots with `FACIAL_REPO_ROOT`, `FACIAL_CONFIG_PATH`, and
`FACIAL_WORKSPACE_ROOT`.

Release verification uses `product/scripts/check-exe-layout.ps1`. Besides checking the
two canonical delivery files, it quietly asks the compiled setup to export its embedded
GUI and CLI payloads to a temporary directory, confirms their PE subsystems are GUI=2
and console=3, and applies an exact source allowlist: the two Facial shortcuts and sole
completion action must target `{app}\{#AppExe}` where `AppExe` is exactly `facial.exe`,
and the only other shortcut target may be `{uninstallexe}`. Unquoted, unparseable,
shell-host, script, and extra targets fail validation. This verifier does not install or
launch Facial and removes its bounded temporary extraction directory afterward.

```
facial-cli controller-probe             inspect controller acquisition/state as JSON
facial-cli run-queue [--once | --watch [--poll-ms N]]
                                        drain commands/ (default --once;
                                        --watch loops until <api_root>/stop)
facial-cli command <path>               parse + dispatch a command file, print receipt JSON
facial-cli command --json '<json>'      parse + dispatch an inline JSON command
facial-cli <kind> [--flags...]          convenience builder for a single command
```

Convenience kinds and flags:

```
list_features | list_models | list_worktrees | get_state
start_run --project NAME [--feature plugin:feat ...] [--image PATH ...] [--worktree PATH] [--in-place]
get_run_status --run-id ID | get_run_summary --run-id ID | list_artifacts --run-id ID
read_artifact --path PATH
set_workspace_root --path DIR | set_copy_location --path DIR
sort_run --run-id ID [--in-parent --keep-dir DIR --review-dir DIR --cull-dir DIR]
identity_status | match_faces --image PATH | identity_gate --image PATH | identity_gate_dir --dir DIR
identity_dedup --dir DIR [--threshold 0.90]
render_eval --dir DIR
calibrate_threshold
anchor_montage --image PATH
review_init --dir DIR [--shards N] [--gate-manifest PATH] [--clusters PATH]
review_claim --session S [--shard K] [--actor A] [--steal]
review_decide --session S --id ID --decision accept|reject|hold [--reason TEXT] [--actor A]
review_status --session S
review_montage --session S [--shard K] [--page N] [--face-crop] [--filter k=v ...]
review_export --session S --out DIR --name NAME [--repeats N] [--allow-partial]
set_project --project NAME | set_worktree --worktree PATH | select_tab --tab VOCAB
set_features [--feature plugin:feat ...] | set_in_place [--in-place]
import_paths --project NAME [--image PATH ...] [--in-place] | start_run_ui
```

Review queue (WP-016): `review_init` walks a folder (recursive), assigns every image a
stable content ID (sha256; the 16-char short form works everywhere), splits the set
into N shards, and writes a session under `<copy_location>/review/<session_id>/` (or
`<workspace_root>/.facial/review/` when no copy location is set). Optional joins at
init: `--gate-manifest` attaches each image's identity-gate row (verdict, framing,
face box, sharpness, yaw, hair flag) as filterable metadata; `--clusters` attaches
near-dup cluster ids from `identity_dedup`. Parallel agents each `review_claim` a
shard (atomic; `--steal` takes over a dead agent's claim and is ledgered), work
through the returned worklist with `review_decide`, and anyone can read
`review_status` for funnel counts (candidates/accepted/rejected/hold/undecided),
per-shard/per-actor/per-cluster progress, live claims, and surfaced decision
conflicts. All state is an append-only `ledger.jsonl` + derived views — nothing is
tracked in chat.

`review_montage` renders paged contact sheets (6x5 tiles, 256px) with a `.map.json`
keyed by image ID — never positional inference; near-dup clusters tile together.
`--face-crop` crops tiles to the joined gate face box (+30% margin, flagged per tile,
full image fallback). `--filter` terms compose: `decision=undecided`,
`framing=close-up`, `hair_color=pink_purple`, `yaw_estimate=profile`,
`face_crop_sharpness_min=50`, `cluster=c0000`, `shard=1`.

`review_export --format kohya` (the default and only format) verifies every accepted
image's sha256, copies into `<out>/<repeats>_<name>/`, and writes
`dataset_manifest.json` with the full lineage funnel (source -> candidates -> decided
-> exported), per-file hashes, and explicit problems (changed/missing files are
reported, never copied). Undecided images block the export unless `--allow-partial`.

Identity tooling (WP-017/WP-018): `identity_dedup` groups a folder by ArcFace cosine
(greedy clustering, deterministic; emits groups + a recommended keeper, deletes
nothing; 20k-image cap). `render_eval` scores a folder of renders against the anchor
set grouped by config key (immediate subfolder name, else filename stem with the
trailing index stripped) and emits per-group mean/min/max — `no_face`/`error` rows are
counted separately and NEVER enter the statistics. `calibrate_threshold` reports
anchor pairwise self-consistency + negative-set distribution and recommends a gate
threshold (refuses below 4 anchors; report-only, never applied). `anchor_montage`
renders candidate-vs-anchors as one grid with per-anchor cosine similarity in the tile
map.

Common flags: `--action-id ID` (join key; uuid auto-generated when omitted), `--actor
ID` (attribution, e.g. swarm model id). `--feature`/`--features` and
`--image`/`--images` are repeatable.

### Quick start (fully headless, no GUI)

Replace paths with real ones on your machine.

1. Set or verify the runtime workspace root for the project you are operating:
   `facial-cli set_workspace_root --path C:/my-project` then `facial-cli get_state`.
2. List what features exist: `facial-cli list_features`.
3. Ensure a copy/output folder is configured, then start a run end to end (normalizes
   inputs, copies by default, runs the passes, writes `results.json`, prints the
   receipt):
   `facial-cli set_copy_location --path C:/facial-output`
   `facial-cli start_run --project demo --image C:/photos --feature facet:quality_pass --feature deepface:detect`
4. Read the run id from the printed receipt (`result.run_id`), then read the summary:
   `facial-cli get_run_summary --run-id <run_id>`.
5. List and read artifacts:
   `facial-cli list_artifacts --run-id <run_id>` then
   `facial-cli read_artifact --path <one path from the list>`.

### Examples

- `facial-cli list_features` — print every plugin + feature as a receipt.
- `facial-cli get_state` — print and persist the AppStateSnapshot, including active
  `workspace_root`, `api_root`, and `worktrees_root`.
- `facial-cli set_workspace_root --path C:/my-project` — select another project's runtime
  root before queue or pipeline work.
- `facial-cli start_run --project demo --image C:/photos --feature facet:quality_pass --feature deepface:detect`
- `facial-cli get_run_summary --run-id 20260608_120000_ab12cd34`
- `facial-cli list_artifacts --run-id 20260608_120000_ab12cd34`
- `facial-cli read_artifact --path <worktree>/runs/<run_id>/results.json`
- `facial-cli command --json '{"action_id":"","kind":"list_models"}'` (blank action_id
  auto-fills a uuid).
- Drain a producer-fed queue once: `facial run-queue --once` (prints one receipt JSON
  line per processed command).
- Long-running drainer: `facial run-queue --watch --poll-ms 250` (loops until you
  create the file `<api_root>/stop`).

</topic>

<topic id="ref-command-api" summary="Reference — the file-based command + receipt protocol" ingestable="true">

## Reference: File-based command + receipt API

There is no socket and no window interaction. Backend models drive the app by dropping
command files into `<api_root>/commands/` and reading the resulting receipts, or by
calling the headless CLI. The GUI applies ui-intents from `<api_root>/intents/` on its
own frames.

### On-disk directory layout

`<api_root>` defaults to `<workspace_root>/.facial/data/api` (override with
`FACIAL_DATA_ROOT`). `ApiPaths::ensure_dirs()` creates:

```
<api_root>/
  commands/            # producers drop <action_id>.json here (input queue)
  processing/          # a command is atomically renamed here while running
  receipts/            # <action_id>.json terminal receipt written here (output)
  intents/             # ui-intents persisted here, awaiting live GUI apply
  intents/applied/     # applied ui-intent receipts archived here (audit)
  dead/                # unparseable/quarantined commands moved here
  state/state.json     # latest AppStateSnapshot (written by get_state/capture)
  stop                 # sentinel file: create it to stop `run-queue --watch`
```

Queue rules: files mid-write must use a `.tmp` suffix (the queue skips `*.tmp` and any
non-`.json`). A command is claimed by atomic rename into `processing/`, dispatched, its
receipt written to `receipts/<action_id>.json`, then the processing file is removed.
Idempotent: if `receipts/<id>.json` already exists the command is dropped without
reprocessing. On startup, `recover_processing` moves any orphaned
`processing/<id>.json` (no matching receipt) back to `commands/`.

For UI intents, the `accepted` receipt is durable before the intent becomes visible to
the GUI. Terminal `applied`/`rejected` replacement uses writer-unique temporary files
and bounded Windows sharing-violation retries, so a concurrent receipt poller cannot
downgrade, collide with, or strand completion.

### Command envelope

`protocol_version` is currently `1`. The variant is selected by a flat `kind`
discriminator flattened into the object alongside its fields.

```json
{
  "action_id": "11111111-1111-1111-1111-111111111111",
  "protocol_version": 1,
  "actor": "swarm-model-7",
  "issued_at": "2026-06-08T12:00:00Z",
  "kind": "start_run",
  "project_name": "demo",
  "image_paths": ["C:/photos/a.jpg", "C:/photos"],
  "feature_keys": ["facet:quality_pass", "deepface:detect"],
  "worktree_path": null,
  "in_place": false
}
```

Fields: `action_id` (required join key across command/receipt/intent/events; if blank,
a uuid is generated), `protocol_version` (defaults to 1), `actor` (optional
attribution), `issued_at` (optional rfc3339), and the flattened `kind` + variant
fields.

### Receipt schema (always written, never panics)

```json
{
  "action_id": "11111111-1111-1111-1111-111111111111",
  "kind": "start_run",
  "status": "ok",
  "actor": "swarm-model-7",
  "protocol_version": 1,
  "started_at": "2026-06-08T12:00:00.100Z",
  "finished_at": "2026-06-08T12:00:01.250Z",
  "result": { "run_id": "...", "status": "completed", "...": "..." },
  "error": null,
  "note": null
}
```

`status` is one of: `ok` (backend command completed), `error` (backend command
failed), `accepted` (ui-intent validated + persisted, awaiting GUI apply), `applied`
(ui-intent applied by a live GUI frame), `rejected` (refused: bad vocab, path escape,
run already active, unparseable). `result` is omitted when null; `error` and `note`
are omitted when absent. Every receipt is also mirrored to `events.jsonl` (source
attribution `api`); `ok`/`accepted`/`applied` map to `applied=true`.

### Backend-executable commands (terminal receipt, run fully headless)

- `list_features` — `result` = array of plugin manifests (each with nested
  `features`). Status `ok`.
- `list_models` — `result` = array of model records. Status `ok`.
- `match_status` — lazily starts and waits for owned Match-store initialization on first
  use, then returns privacy-redacted schema/generation, database-side counts, job/hold,
  and resource state or a stable initialization error code.
- `list_worktrees` — `result` = object `{ "<project>": ["<run dir>", ...] }`. Status
  `ok`.
- `get_state` — `result` = full `AppStateSnapshot` (also persisted to
  `state/state.json`). Status `ok`.
- `set_workspace_root` — field `path`. Creates/persists the runtime root used for
  `.facial/data`, `.facial/worktrees`, API queues, receipts, and debug events.
- `start_run` — fields `project_name` (req), `image_paths`, `feature_keys` (req,
  non-empty or `error`), `worktree_path` (optional; created if null/blank/"no worktree
  yet"), `in_place`. `result` = `RunSummary`. Status `ok` on success, `error` on
  failure (e.g. "no features selected", "No images available").
- `get_run_status` — field `run_id`. `result` = `{ "status":
  "completed"|"unknown", "found": bool }`. Status `ok`.
- `get_run_summary` — field `run_id`. `result` = the parsed `results.json`. Status
  `ok`, or `error` if the run is not found / unreadable.
- `list_artifacts` — field `run_id`. `result` = sorted array of every file path under
  the run dir. Status `ok`, `error` if not found, `rejected` if the run dir escapes
  the allowed artifact roots (`worktrees_root`, `api_root`, copy output root, or
  current in-place run roots).
- `read_artifact` — field `path`. Path is canonicalized and must live under an allowed
  artifact root or it is `rejected`. `result` = parsed JSON if parseable, else the raw
  string. Status `ok`/`error`/`rejected`.
- `list_lanes` — `result` = array of lane records. Creates the default lane registry
  when `<workspace_root>/.facial/lanes/lanes.json` does not exist.
- `set_lane` — fields `lane_id`, `name`, `mode` (`compare|review|batch`), `folder`,
  `recursive` (default `true`), `steal`, and `feature_keys`. Sets lane metadata
  without scanning. If the lane is claimed, the command's top-level `actor` must own
  the claim unless `steal=true`.
- `scan_lane` — fields `lane_id` and `steal`. Inventories supported image paths for
  that lane, records sorted paths/count, and returns `{ lane_id, item_count, files,
  dir_errors, last_error }`. If the lane is claimed, the command's top-level `actor`
  must own the claim unless `steal=true`.
- `scan_all_lanes` — optional field `steal`; scans every configured lane and returns
  one result per lane, including failed lanes with `last_error`. Owned claimed lanes
  are scanned when the command's top-level `actor` matches the lane claim; other
  owners remain lane-local errors unless `steal=true`.
- `claim_lane` / `release_lane` — fields `lane_id` and `steal`; ownership uses the
  command's top-level `actor` field. The CLI convenience form also accepts `--actor`.
  Claims are actor-attributed and persisted under
  `<workspace_root>/.facial/lanes/claims/`.
- `lane_status` — optional field `lane_id`; returns one lane or all lanes with claim,
  count, file list, last-error state, and latest batch metadata:
  `batch_status`, `batch_action_id`, `batch_updated_at`, `last_run_id`, and
  `last_batch_error`.
- `start_lane_batch` — fields `lane_id`, optional `project_name`, optional
  `feature_keys`, `in_place`, and `steal`. Runs the lane's scanned inventory through
  the existing pipeline; if `feature_keys` is empty, the lane's stored feature keys
  are used. The lane's `batch_action_id` is the command `action_id`, so
  `lane_status` joins back to the normal command receipt.
- `start_all_lane_batches` — fields `project_name`, optional `feature_keys`,
  `concurrency_limit` (default `2`), `in_place`, and `steal`. Runs every `batch` mode
  lane and returns an aggregate result with per-lane status, run id, count, output
  path, and error. Lane failures are isolated in the aggregate receipt, and each
  aggregate child `action_id` is also written as a normal `start_lane_batch` receipt
  under `receipts/<action_id>.json`.

### UI-intent commands (persisted to intents/; applied by a live GUI)

These return `accepted` from the backend (persisted to `intents/<id>.json`), then
`applied` or `rejected` when a live GUI frame consumes them. They require a running GUI
to take effect.

- `set_project` — field `project_name`. Sets the GUI project name.
- `set_worktree` — field `worktree_path`. Selects an existing worktree.
- `select_tab` — field `tab`, vocab one of `media | project | quality_iq |
  identity | duplicates | run_debug | manual | lanes | options`; `compare` is
  accepted as a backward-compatible alias. Unknown vocab is `rejected` at
  validation time.
- `set_features` — field `feature_keys`. Unknown keys are dropped (noted).
- `set_in_place` — field `in_place` (bool).
- `import_paths` — fields `project_name`, `paths`, `in_place`. Ingests into the live
  GUI worktree (copy or in-place).
- `start_run_ui` — asks the live GUI to press "Run selected features". `rejected` if a
  run is already active or no features are selected.
- `ui_snapshot` — captures the exact live GUI to a PNG without activating, focusing,
  raising, or clicking the window. `--out` is a single filename (the legacy explicit
  `.facial/ui-snapshots/live-ui/FILE.png` spelling is also accepted); absolute paths,
  traversal, nested output directories, symlinks, and reparse-point parents reject.
  Every output stays below the non-reparse `.facial/ui-snapshots/live-ui/` root. If the exact framebuffer contains the Match
  tab, a Match Person gallery, or Settings → Match, the ordinary command rejects with
  `sensitive_capture_authorization_required` and writes no image. Repeat with
  `--include-sensitive-match` only for that requested exact surface; the receipt and
  capture are marked `privacy_sensitive: true` and the pixels are not altered. The app
  writes a schema-v2 `<capture>.privacy-sensitive.json` transition marker before
  publishing visible outputs. Its `current` and `pending` versions bind the action ID
  and SHA-256 of the main PNG plus any action/version-specific decoded-video sidecar.
  The built-in verifier denies unknown fields and accepts only one exact framebuffer role,
  at most one correctly named video-sidecar role, unique filenames/roles, bounded marker
  and string sizes, and lowercase SHA-256 values whose files all hash-match. Successful
  sensitive-video replacement retires the prior action/version sidecar while the transition
  marker still binds both generations, leaving no detached sensitive artifact. Ordinary
  capture cannot overwrite a filename
  owned by an adjacent sensitive marker. Publication temporaries live under the classified
  `.privacy-staging` directory; startup/next-capture reconciliation removes only strict
  app-owned temporary names. The marker finalizes to `current` after all files commit. If
  only that final marker replacement fails, the receipt reports the independently verified
  `pending_complete` set instead of falsely rejecting already committed files. A complete
  `pending` generation is always newer than `current`, is preferred during recovery, and must
  exactly match the generation named by a `pending_complete` receipt—even when both generations
  have byte-identical framebuffer PNGs. The marker
  path, marker state, and main PNG hash are returned in the terminal receipt so detached,
  mixed-version, or mismatched captures are detectable.
  A first sensitive publication that fails before its framebuffer commits conditionally removes
  only the exact app-created `current: null` transition and an absent or hash-matching pending
  sidecar, so a later retry is not poisoned. Restart recovery requires the framebuffer path to be
  absent; any existing entry is ambiguous and preserves the marker, framebuffer, and sidecar.
  Recovery also refuses cleanup if marker bytes changed or any sidecar is reparse-backed or mismatched.
  Every marker-referenced artifact hash rejects all Windows reparse points, not only symlinks.

### Driving the frontend through intents

A model controls the live GUI without touching the screen, mouse, or keyboard:

1. Issue a ui-intent — either `facial <intent> ...`, `facial command --json '...'`, or
   drop `<api_root>/commands/<id>.json` and run `facial run-queue --once`. The backend
   validates it and writes it to `intents/<id>.json`, returning an `accepted` receipt.
2. The running GUI polls `intents/` every ~250 ms and applies at most ONE intent per
   frame (FIFO by modified time). It then writes a follow-up receipt (`applied` or
   `rejected`) to `receipts/<id>.json`, archives the intent to
   `intents/applied/<id>.json`, and records a model-action event.
3. Observe the result: read `receipts/<id>.json`, re-read `get_state` (or the
   AppStateSnapshot panel under Settings → App → Advanced / Debug), and read the event stream.
   The Settings → App → Advanced / Debug sub-tab also shows "Last applied model action" and
   "Last receipt".
4. When visual proof is needed, issue `ui_snapshot --out FILE.png` and inspect the
   applied receipt's `capture_path`. If a video is active, the app captures its decoded
   frame and composites it into the live GUI framebuffer at the diagnosed native-surface
   bounds. The `-video-<action>-<hash>.png` sidecar is either the LibVLC snapshot or, for vouts that
   reject that call, the exact visible framebuffer crop at those bounds.

Typical drive sequence to run features through the GUI:

1. `select_tab --tab quality_iq` (or whichever tab holds the features).
2. `select_tab --tab compare` for manual review and loading independent folders in
   compare panes (`lanes` remains accepted as a temporary alias only).
3. `set_project --project demo`.
4. `import_paths --project demo --image C:/photos` (copy) or add `--in-place`.
5. `set_features --feature facet:quality_pass --feature python-ofiq:scalar_quality`.
6. `start_run_ui` — the GUI presses "Run selected features".
7. Poll `get_state` until `running_pipeline` is false, then read `get_run_summary` /
   `list_artifacts`.

All ui-intents require a running GUI to reach `applied`; until then they sit in
`intents/` as `accepted`. For fully headless runs, prefer the backend `start_run`
command instead of the `start_run_ui` intent.

</topic>

<topic id="ref-appstatesnapshot" summary="Reference — the AppStateSnapshot schema returned by get_state" ingestable="true">

## Reference: AppStateSnapshot schema

The direct `get_state` command returns headless service state and persists it to
`<api_root>/state/state.json`; its GUI fields are empty. For the running GUI, correlate
an applied UI-intent receipt with its `ModelAction` event in `.facial/data/events.jsonl`
using `payload.command_id`; `payload.state` is the GUI-produced snapshot. Its
`media_tabs.match_runtime_admission` reports same-process lifetime counters and build
identity without querying Match. Worker/model/index admissions and source-geometry
preparation are separate from permitted committed-metadata database requests. Verify
the GUI PID and runtime ID; a CLI process cannot prove the GUI's admission counts.

For selected media, `media_tabs.match_presentation.metadata_outcome` distinguishes
`loading`, `not_requested`, `error`, and `ready`; `metadata_configured` is a Boolean
only for ready metadata. `metadata_canonical_resolved` is a Boolean only for ready
metadata and proves whether that cached read has a canonical Match asset. An empty
People row alone does not prove a successful query or source resolution.
Media navigation uses the original path and Media key; canonical Match commands and
corrections use the snapshot's canonical `media_key`. Plain relative sources resolve
lexically in the background. Unsupported aliases, ambiguous roots, and stale sources
fail explicitly; they never select an arbitrary canonical assignment.

```json
{
  "protocol_version": 1,
  "captured_at": "2026-06-08T12:00:00Z",
  "repo_root": "D:/Projects/LLM projects/facial",
  "workspace_root": "D:/Projects/other-project",
  "worktrees_root": "D:/Projects/other-project/.facial/worktrees",
  "api_root": "D:/Projects/other-project/.facial/data/api",
  "ingest_in_place_default": false,
  "models": [ /* ModelRecord */ ],
  "plugins": [ /* PluginManifest with nested features */ ],
  "worktrees": { "<project>": ["<run dir>", "..."] },
  "lanes": [ /* LaneRecord */ ],
  "active_tab": "manual",
  "project_name": "default-project",
  "worktree_path": "no worktree yet",
  "in_place": false,
  "selected_features": ["facet:quality_pass"],
  "running_pipeline": false,
  "run_output": "no run yet"
}
```

In a headless `get_state` the live-GUI fields (`active_tab`, `project_name`,
`worktree_path`, `selected_features`, `running_pipeline`, `run_output`) are defaults;
only a running GUI populates them with real session state.

### Feature keys and GUI tab grouping

Feature keys use the format `plugin_id:feature_id`. The five bundled source families
are `facet`, `python-ofiq`, `deepface`, `imagededup`, and `ediffiqa` (spec name
`eDifFIQA`). Run `facial-cli list_features` for the authoritative list and each feature's
output contract.

The GUI groups feature checkboxes by tab: `deepface:*` → Identity; `imagededup:*` and
`facet:duplicate_pass`/`facet:burst_blink_pass` → Duplicates; `facet:diagnostics_pass`
→ Run; all other `facet:*`, all `python-ofiq:*`, all `ediffiqa:*` → Quality &
IQ. Any unknown prefix falls back to Run so nothing is hidden.

</topic>

<topic id="ref-outputs" summary="Reference — where artifacts, summaries, state, and events live on disk">

## Reference: Output & artifact paths

- Worktree: `worktrees/<slug>/<timestamp_id>/` (internal workspace surface).
- Imported images in copy mode: `<copy/output folder>/images/`.
- In-place images: original source paths, unchanged.
- Copy-mode run root: `<copy/output folder>/runs/<run_id>/`.
- In-place run root: `<source parent>/.facial/runs/<run_id>/`.
- Per-feature artifact: `<run root>/<plugin_id>/<feature_id>/<feature_id>.json`.
- Per-run summary: `<run root>/results.json` (this path is the
  `output_path`/`run_output` shown in the GUI and returned by `start_run`). A per-run
  `results.json` aggregates every plugin result; its `totals` count ok/skipped/failed
  and run `status` is `completed` when nothing failed, else `partial`.
- Latest captured state: `<api_root>/state/state.json`.
- Lane registry: `<workspace_root>/.facial/lanes/lanes.json`.
- Lane claims: `<workspace_root>/.facial/lanes/claims/<lane_id>.json`.
- Receipts: `<api_root>/receipts/<action_id>.json`.
- Event log (append-only): `<workspace_root>/.facial/data/events.jsonl`.

`repo_root` is the app install root. `workspace_root` is the selectable runtime root
for the external project being processed. `worktrees_root` defaults to
`<workspace_root>/.facial/worktrees`; `<api_root>` and the data root default under
`<workspace_root>/.facial/data`. The copy/output folder is set by the GUI, `facial
set_copy_location --path DIR`, config `copy_location`, or `FACIAL_COPY_LOCATION`.
Internal roots are relocatable via `FACIAL_WORKSPACE_ROOT`, `FACIAL_DATA_ROOT`,
`FACIAL_WORKTREES_ROOT`, and `FACIAL_REPO_ROOT`.

### Copy vs in-place

- **Copy (default, non-destructive):** each source file is copied into `<copy/output
  folder>/images/`. Source files are never mutated. Name collisions get a uuid suffix.
  Runs write to `<copy/output folder>/runs/<run_id>/`.
- **In-place:** opt-in. The app keeps the original source paths and does not create
  symlink/hardlink surrogates. Runs write to `<source parent>/.facial/runs/<run_id>/`.

Toggle copy vs in-place: GUI "Work in place" checkbox (Project tab); headless
`--in-place` on `import_paths` / `start_run`, or the `facial-cli set_in_place [--in-place]`
ui-intent. Default is controlled by `ingest_in_place_default` (config `default.json` /
env `FACIAL_INGEST_IN_PLACE`); ships `false` (copy).

### Copy-location gate and sort-into-folders

No run, sort, or task may start until a **copy/output location** is set. Set it in the
GUI **Settings → App**, via `facial-cli set_copy_location --path DIR`, or via config
`copy_location` / `FACIAL_COPY_LOCATION`. Until set, the Run button is disabled and
both `run_pipeline` and `sort_run` refuse with "Set a copy/output location before
starting any task".

`sort_run` deterministically sorts a completed run's images into **keep / review /
cull** from the run's on-disk verdicts (copy-only, non-destructive):

- **cull**: in `imagededup:remove_candidates` remove list, `keep: false`, a blink
  frame, or `quality_band: reject`.
- **review**: `quality_band: weak` (and not already cull).
- **keep**: everything else in the run's per-image universe.

Default mode copies into `<copy location>/keep | review | cull`. With work-in-parent
on, you supply an explicit folder per bucket. Headless: `facial-cli sort_run --run-id ID
[--in-parent --keep-dir DIR --review-dir DIR --cull-dir DIR]`. Result JSON: `run_id,
mode, total, keep, review, cull, keep_dir, review_dir, cull_dir, errors`.

</topic>

<topic id="ref-errors-events" summary="Reference — where errors, events, and quarantined commands surface">

## Reference: Where errors & events appear

- **Event stream**: the Settings → App → Advanced / Debug "Events" panel, mirrored to
  `<workspace_root>/.facial/data/events.jsonl` (`[ts] LEVEL source - message`). Levels
  include INFO, WARN, ERROR. Sources include Service, Pipeline, Ingest, ModelRegistry,
  plugin_host, and `api` (command receipts).
- **Run summary**: failed features appear immediately as `plugin::feature -> failed
  (message)` lines in the Run "Run summary" panel and inside `results.json`
  (`totals` counts ok/skipped/failed; run `status` is `completed` when nothing failed,
  else `partial`).
- **Receipts**: backend command failures are `error`; refusals are `rejected`, each
  carrying an `error` and/or `note` string explaining why.
- **Quarantine**: unparseable commands are moved to `<api_root>/dead/<id>.json` with a
  paired `rejected` receipt (kind `unparseable`).

</topic>

<topic id="ref-recovery-rerun" summary="Reference — failure recovery and rerun behavior">

## Reference: Failure recovery & rerun

- **Orphaned in-flight command**: a file left in `processing/` with no matching receipt
  is automatically moved back to `commands/` at startup (`recover_processing`), so it
  is retried on the next queue drain.
- **Quarantined command**: inspect `<api_root>/dead/<id>.json`, fix the JSON, and
  re-drop it into `commands/` with a fresh `action_id` (the same id is treated as
  already-processed and dropped).
- **Invalid feature key** (`plugin:feature` malformed or unknown): the pipeline emits a
  failure event, records the reason in the run summary, and continues the remaining
  features where possible.
- **No valid images**: the run is refused with `No images available`; correct the
  paths/extensions and rerun.
- **Pipeline failure**: the current run stops, partial outputs are preserved under the
  run dir, and an explicit rerun is required after correction.
- **Run already active**: a new `start_run_ui` intent is `rejected`; wait for
  `running_pipeline` to clear (poll `get_state`) then retry.
- **Missing plugin manifest**: the result surfaces a missing-plugin failure that
  includes the `plugins_root` and the list of loaded plugin ids for diagnosis.
- **Reruns are idempotent at the queue level**: reusing an `action_id` that already has
  a receipt is dropped without reprocessing; use a new id to force a rerun.

</topic>

<topic id="ref-no-window-safety" summary="Reference — the no-window safety rule the whole app enforces">

## Reference: No-window safety rule

No plugin, pipeline, GUI control, or debug action may launch an external OS window or
grab focus. There are NO file pickers (paths are typed/pasted as text), NO
Explorer/Finder/Browser launches from app controls, and NO UI-spawning subprocesses.
All model and backend navigation is file-based (commands/receipts/intents) or via the
headless CLI. Every execution and model action emits an event to
`<workspace_root>/.facial/data/events.jsonl` so activity is observable without any
foreground interruption.

Models must also never activate, raise, focus, foreground, or temporarily make Facial
always-on-top for navigation or inspection. Start automated live instances with
`facial.exe --background`, navigate them only with receipt-backed intents, use
`ui-inspect` for deterministic fixtures, and use `ui_snapshot` for the exact live UI.
If either navigation or visual proof is unavailable through those routes, treat that as
missing product tooling and add the required intent/capture/diagnostic/Manual coverage;
do not compensate by taking over the operator's desktop.

The app is one self-contained Rust binary with no external API serving layer (no HTTP,
no sockets). The feature key format is always `plugin_id:feature_id`, and the default
run path contract is `<copy/output folder>/runs/<run_id>/<plugin>/<feature>/` in copy
mode or `<source parent>/.facial/runs/<run_id>/<plugin>/<feature>/` in in-place mode.

</topic>

<topic id="ref-identity-provisioning" summary="Reference — provisioning the YuNet + ArcFace identity engine and its outputs" ingestable="true">

## Reference: Identity model provisioning

Optional, pure-Rust ONNX face identity (Phase 2). DISABLED unless an embedder model is
provisioned; when disabled the app reports `identity: unavailable` and never fakes a
verdict. Provision via:

- `product/config/default.json` keys:
  - `identity_manifest_path` (trusted startup input)
  - `identity_model_path` / `identity_detector_path` (explicit import history only)
  - optional `identity_reference_dir` / `identity_negative_dir`
  - optional `identity_threshold` / `identity_margin`
- environment variables at launch:
  - `FACIAL_IDENTITY_MANIFEST`
  - `FACIAL_IDENTITY_REF_DIR`
  - `FACIAL_IDENTITY_NEG_DIR`
  - `FACIAL_IDENTITY_THRESHOLD`
  - `FACIAL_IDENTITY_MARGIN`

Detector (WP-020/WP-080): **YuNet ships built into the binary** (OpenCV Zoo 2023mar float
model, MIT — license at `product/assets/models/YuNet-LICENSE.txt`), so face detection
needs zero provisioning. A valid detector path can be selected during explicit
`identity_provision`; an invalid override is rejected instead of silently falling
back. Blank selects bundled YuNet. Every load runs a startup self-check (blank-frame inference must
expose the 12-output 2023mar layout) so a wrong export can never silently produce wrong
geometry. `identity_status` reports `detector_origin` (`override|bundled`),
`detector_sha256`, the exact tract runtime, declared dimensions, provenance/license,
and the immutable model generation; the model
registry carries a `yunet-detector` record with the same provenance. Only the ArcFace
**embedder** (~166 MB) still needs explicit provisioning — without an accepted
hash-pinned manifest the whole identity engine stays disabled.

Example (PowerShell):

```powershell
# Import, validate, and hash-pin both identity dependencies.
facial-cli identity_provision --model "D:/models/w600k_r50.onnx" --detector "D:/models/yunet_2023mar.onnx"
facial-cli identity_status
```

Subsequent startup reads only the generated manifest. It can be selected explicitly
in the config file or environment:

```json
{
  "identity_manifest_path": "D:/workspace/.facial/models/match-inference-manifest-v1.json"
}
```

`FACIAL_IDENTITY_MANIFEST` is the environment equivalent. Legacy raw model-path
settings are never trusted at startup; status returns `manifest_required` until the
operator explicitly reprovisions them. Imported artifacts are copied under the
manifest's app-owned root, restricted to relative normal paths, and their declared
byte lengths and SHA-256 values are checked before ONNX parsing.

Alignment is mandatory. Bundled or explicitly overridden YuNet detects every face,
then each finite, non-degenerate five-point shape is aligned to the canonical ArcFace
112x112 template. Missing faces and invalid alignment return structured failures;
Facial never substitutes a whole-image embedding.

Method (deterministic): decode once → detect once → validate and align every face →
112x112 embed through tract 0.23.5's explicit CPU runtime → reject malformed,
non-finite, zero-norm, or non-512 output → L2-normalize. Comparison requires equal
dimensions and the exact same model generation; it never truncates vectors. The legacy
identity gate selects the strongest valid face through this strict multi-face adapter.

Face geometry (same YuNet pass, no external `cv2`): every gate row also carries
`face_count` (faces at/above `identity_count_threshold`, default 0.9, after IoU NMS 0.3
— use it to reject collages / group shots), `face_box` (`{x,y,w,h}` original px of the
strongest face), `face_frac` (face area / image area — scale-bucket hint), `face_score`,
and `framing` (`close-up` | `three-quarter` | `full-body` | `none`, derived from
`face_frac` via `framing_closeup_min`/`framing_threequarter_min`). This lets a model do
scale-bucketing, framing-bucketing, and collage-rejection in one tool.

Trust: every face/quality output carries `source` = `real` (the YuNet+ArcFace engine:
the identity gate and deepface represent/verify/find when a model is provisioned) or
`proxy` (heuristic plugins: deepface detect/analyze, facet, ofiq, ediffiqa, imagededup).
Trust-weight `proxy` outputs accordingly — they look authoritative but are heuristics.

Curation metadata (WP-019, every gate row + CSV): `face_crop_sharpness` (laplacian
variance over the face box — face-region focus, not whole-frame), `yaw_estimate`
(`frontal|quarter|profile` bucket from the 5-point landmark geometry, with `yaw_ratio`;
buckets only — 5 points cannot give degrees), and `hair_color` (+`hair_confidence`,
`hair_source: "proxy"` — an HSV heuristic over the strip above the face box; a triage
hint for wig/dye outliers, never a gate). These columns join into review sessions via
`review_init --gate-manifest` and drive `--filter` terms.

Eyes-open (WP-021, wave 2 — `source: real`): provision the PIPNet 98-pt landmark model
(`pipnet_r18_wflw_98.onnx`, ~47 MB, MIT — license beside it in `product/models/`) via
`landmark_model_path` in the config, `FACIAL_LANDMARK_MODEL`, or simply by placing it
at `product/models/pipnet_r18_wflw_98.onnx` (auto-detected). It lazy-loads on the first
gate call. Every gate row then adds `eyes_open` (`open|closed`), raw
`ear_left`/`ear_right` (simplified WFLW EAR: mid-lid vertical / eye width; open eyes
measure ~0.32-0.42, the bucket threshold `ear_open_min` 0.15 and `ear_method` are
stamped per row so you can re-bucket downstream), and `landmark_conf_min`. Filter
reviews with e.g. `--filter eyes_open=closed`. Without the model the fields are null and
everything else works unchanged.

Occlusion: deliberately NOT emitted. The landmark-confidence occlusion proxy failed its
validation gate (painted eye/mouth occlusions produced no confidence separation, while
EAR separated cleanly), so per the WP-021 contract the flag is withheld rather than
shipped as a misleading signal. Honest occlusion detection needs a face-parsing
segmentation model — a future packet if field feedback demands it.

Commands:
- `facial-cli identity_provision --model PATH [--detector PATH]` — explicitly import
  artifacts, run exact startup tensor-contract probes, and write the accepted manifest.
- `facial-cli identity_status` — redacted runtime, manifest, generation, dimensions,
  artifact hashes, license/provenance, and structured load status. It contains no crop
  pixels or embedding values.
- `facial-cli match_faces --image PATH` — normalized box/landmarks, quality inputs,
  dimension, generation, and per-face structured rejections for every valid detection;
  embedding values and aligned crops are deliberately absent from the receipt.
- `facial-cli identity_gate --image PATH` — one image, returns the row JSON.
- `facial-cli identity_gate_dir --dir DIR` — gate every top-level image in `DIR` in one
  call. Writes `runs/<run_id>/identity_gate.csv` + `manifest.json` (schema_version 2)
  under the copy-root (else `<DIR>/.facial/runs/<run_id>/`); the receipt returns
  `run_id`, the artifact paths, and a per-verdict `summary`. Per-image errors are
  isolated to their row (the batch never aborts); output is deterministic (sorted
  inputs, stable NMS tiebreak). Tune `identity_count_threshold` /
  `FACIAL_IDENTITY_COUNT_THRESHOLD` to change the face-count cutoff.
- `facial-cli identity_dedup --dir DIR [--threshold 0.90]` — ArcFace-cosine near-dup groups
  + recommended keeper per group (see the command API reference).
- `facial render_eval --dir DIR` / `facial calibrate_threshold` / `facial
  anchor_montage --image PATH` — train→eval loop tools (command API reference).

</topic>

<topic id="ref-media-automation" summary="Reference — media browser storage, CLI commands, intents, and CLIP provisioning" ingestable="true">

## Reference: Media browser automation

Everything the Media tab does is drivable by a no-context model.

### Storage (workspace-relative, survives relocation)

```text
<workspace_root>/.facial/media/surrealdb         # embedded SurrealDB: metadata, settings, inventory, CLIP rows
<workspace_root>/.facial/media/engine.json       # engine/namespace/database/schema marker
<workspace_root>/.facial/media/thumbs/<xx>/<sha256>.jpg   # thumbnail disk cache (256/512-edge JPEGs)
```

Keys are casefolded, slash-normalized, and workspace-relative when the file
lives under the workspace root. Media metadata, inventory, settings, and CLIP
embeddings share the application SurrealDB root while remaining table-isolated.
Historical JSON/REDB filenames are outside runtime discovery. Drive a live GUI
through ui-intents, or run headless commands with the GUI closed.

### Headless commands (terminal receipts)

```text
facial-cli media_meta_get  --path PATH
facial-cli media_meta_set  --path PATH [--notes TEXT] [--tags "a,b"] [--label ID_OR_NAME]  # legacy exclusive-label setter
facial-cli media_meta_list [--tag TAG] [--label LABEL]        # all rows + tag vocabulary
facial-cli media_db_status                                    # exact clean-baseline counts + engine marker
facial-cli media_labels_list                                  # stable IDs + names + backend hex
facial-cli media_label_create --name NAME --hex "#12ABEF" [--path PATH]
facial-cli media_label_update --label ID [--name NAME] [--hex "#12ABEF"]
facial-cli media_label_delete --label ID --confirm
facial-cli media_label_assign --path PATH --action add|remove|clear [--label ID_OR_NAME]
facial-cli media_fav_add   --path PATH | media_fav_remove --path PATH | media_fav_list
facial-cli thumbs_gc [--cap-mb N]                             # sweep the thumbnail cache
facial-cli media_index_build --dir DIR [--recursive]          # embed images into the CLIP index
facial-cli media_semantic_search --query "red dress" --dir DIR [--concurrency-limit N]
```

`media_semantic_search` ranks by cosine over CACHED embeddings and reports how
many files were skipped as unindexed — run `media_index_build` first.

**Headless without CLIP models:** `media_index_build` and
`media_semantic_search` return `status: "error"` (exit 1) with the
"semantic search: local fallback (missing …)" message and produce NO results —
the local name/tags/notes fallback ranking is a GUI behavior only. Provision
the models for headless semantic work.

Receipt details: `media_meta_set` echoes tags normalized (trimmed, lowercased,
deduped, sorted); `media_meta_get` / `media_meta_list` / `media_fav_list`
include a `db_status` field (null when healthy, otherwise the degradation
reason). Metadata receipts expose `labels` as an array and retain singular `label`
as a first-item compatibility alias. Catalog delete refuses an in-use label without
`--confirm` and reports both usage and removed-assignment counts.

### UI-intents (applied by a live GUI)

```text
facial-cli media_set_folder --dir DIR         # point the active tab at a folder and scan
facial-cli media_tabs --action list|labels|select|open|close|open_collection|remove_from_view|set_scope|set_sort|navigate_grid|set_chrome|set_split|set_names|set_tile_size|delete_selected|set_meta_height|set_select_mode|set_sheet|export_sheet|move_to|copy_to|open_receiving_pane|close_receiving_pane [--tab-id ID] [--path VALUE]
#   list            no flags. Reports every tab and the active tab's grid state.
#   labels          no flags. Colour-label catalog.
#   select --tab-id ID          make that tab active.
#   close  --tab-id ID          close that tab (the last tab resets instead).
#   open   --path DIR           open DIR in a NEW tab and select it. This is the
#                               model equivalent of the folder browser's
#                               "Open in new tab"; media_folder_navigate
#                               --action open_new_tab uses the browser's staged
#                               folder and takes no path of its own.
#   open_collection --path VIEW
#   set_scope --path folder|tab
#   set_sort  --path KEY[:asc|:desc]
#   navigate_grid --path left|right|up|down|page_up|page_down|home|end
#   set_chrome --path hidden|visible
#   Passing a flag an action does not use is refused, not ignored.
#
#   labels lists the colour-label catalog. The receipt carries it BOTH as a
#     readable note and as a structured `label_catalog` array (id, name, hex,
#     usage) — use the array; never parse the note. Use this rather than the
#     backend media_labels_list while the GUI is running, since the GUI holds
#     the media database open.
#   open_collection --path fav_videos|fav_images|labels[:LABEL_ID] opens (or
#     focuses) the ★ Favorites tab without any filesystem scan. To show one
#     label's files, pass its stable ID (not its name) after a colon — get the
#     ID from `media_tabs --action labels`.
#   set_scope --path folder|tab sets this tab's search scope. Its receipt reports
#     last_scope_change.scan_unchanged and .inventory_unchanged as structured
#     fields, so you can prove scope never rescans without parsing text.
#   set_sort --path name|modified|size|created[:asc|:desc] sets this tab's order.
#     The ★ Favorites tab accepts only `name`; the stat-based keys are refused
#     there because a collection carries no file metadata.
#   navigate_grid moves the virtual-grid cursor and reveals it without activating,
#     raising, or focusing Facial. Repeated page_down/page_up intents are the
#     background-safe scroll driver for rolling frame-p95 measurement. The receipt's
#     grid_navigation object proves scan/inventory generations did not change.
#   set_chrome hides or restores only the in-app Media chrome. It never emits a
#     native fullscreen command and never activates or raises Facial. Receipts
#     expose chrome_hidden and the explicit native_fullscreen_changed=false proof.
#   media_set_folder is refused on the ★ Favorites tab, which has no folder.
#   set_scope is refused there too: a collection has no folder to scope to.
#   remove_from_view takes no flags and acts on the CURRENT SELECTION in the open
#     collection tab — select rows first with `media_select --file PATH`. On the
#     favourite sub-views it unstars; on Color labels it removes the shown label.
#     This is the model equivalent of the toolbar's "Remove from view", and it is
#     the way to clear a favourite whose file is gone: the backend
#     media_fav_remove is refused while the GUI holds the media-database lock.
#     Membership only — the file is never touched — and no disk access, so it
#     works while the share holding the media is offline. With nothing selected
#     it is REJECTED, never silently applied.
#   set_names --path on|off toggles filename captions under thumbnails.
#   set_tile_size --path POINTS sets thumbnail size (64..512). Out-of-range values
#     are clamped, and the receipt reports the value actually applied, so it never
#     claims a size the grid is not using.
#   set_split --path RATIO sets the Library / Viewer width split. The persisted
#     range is 0.25..0.80; finite out-of-range values are clamped and the receipt
#     reports requested_path plus the applied split_ratio. It never changes native
#     fullscreen or foreground activation. Poll video status and use ui_snapshot
#     after the render frame when proving native Viewer bounds at the new split.
#   set_meta_height --path POINTS sets the Viewer metadata band height per tab
#     (96..1200 static clamp; the render clamps to the panel so the image stays
#     dominant). The receipt reports requested and applied values, and the state
#     snapshot reports viewer_meta_height per tab plus its bounds.
#   open_receiving_pane --path TAB_ID shows that tab's folder in the right panel as a
#     receiving folder (the tab must not be the active one); close_receiving_pane takes
#     no fields. The pointer drag itself cannot be driven headlessly - use move_to /
#     copy_to, which is exactly what a drop dispatches. list reports
#     receiving_pane_tab, receiving_pane_folder, and drag_active.
#   set_select_mode --path on|off turns click-to-toggle batch selection on for the tab.
#   set_sheet --path on|off|names_on|names_off shows only the selected files as a
#     contact sheet (needs 2+ selected; it is REJECTED below that rather than
#     silently doing nothing) and controls that sheet's captions only.
#   export_sheet takes no fields and writes a PNG contact sheet of the CURRENT
#     SELECTION beside its folder; poll media_tabs --action list sheet_export until
#     settled=true for the output path, rendered/failed tile counts, and any error.
#   move_to / copy_to --path DESTINATION_FOLDER file the CURRENT SELECTION into that
#     folder. They act on the canonical selection, not the rows on screen, so a
#     filtered or sheet view still files everything selected. Copies are
#     length-verified and collision-safe; only a tab already showing the destination
#     rescans.
#   delete_selected --path recycle|permanent deletes the CURRENT SELECTION (select
#     first with `media_select --file PATH`). The path token is the EXPLICIT
#     confirmation a model cannot click; without it (or with any other value) the
#     intent is REJECTED and nothing is deleted. `recycle` uses the Windows
#     Recycle Bin where the file's root has one; files on network/UNC roots have
#     no bin and are PERMANENTLY deleted, reported as such. `permanent` skips the
#     bin everywhere. Folders are never deleted (skipped_folder). The dispatch
#     receipt reports the job id and split counts; per-file outcomes
#     (recycled | permanently_deleted | skipped_folder | failed:<reason>) appear
#     in `media_tabs --action list` under delete_diagnostics once settled=true —
#     unsettled values are withheld, never guessed. Metadata rows are kept so a
#     restored file finds its notes/tags/labels again.
#   list receipts report, PER TAB: kind, collection view, collection label id,
#   search query, search scope, sort key/direction, view mode and split ratio. They
#   also report, ONCE at
#   the top level for the ACTIVE tab: display_count and display_provenance
#   (empty | provisional | settled). Provenance tells you whether the grid is
#   showing a renderable provisional order or the final one.
#   chrome_hidden and native_fullscreen_changed report in-app presentation state
#   and prove model chrome actions did not mutate the native viewport.
#   display_head_paths carries the first ten exact full paths in painted order;
#   selected_path and cursor_path expose the current exact identities. Use these
#   rather than re-enumerating a recursive NAS tree merely to obtain a video path.
#   list also carries media_io_diagnostics, thumbnail_diagnostics,
#   query_diagnostics, scan_diagnostics, sort_diagnostics, activation_restore,
#   reconciliation, media_load_timing/history, ui_frame_diagnostics, and
#   ui_filesystem_diagnostics, so the
#   polling loop you already run is enough to
#   watch a large folder load — no second command needed.
#   scan_active covers the WHOLE scan including the inventory write, which on a
#   very large folder runs far longer than the enumeration. Read scan_phase
#   instead: "enumerating" (rows still arriving), "persisting_inventory" (rows are
#   all renderable; only the durable write is left), or "idle". Waiting for
#   scan_active == false means waiting on the write, not on the rows.
#   scan_diagnostics reports first_batch_items and batch_count alongside
#   first_batch_ms, so the batching described above is checkable from a receipt.
#   ui_frame_diagnostics.max_us is SESSION-CUMULATIVE (max_window says so): it is
#   the worst frame since launch, including startup, so one large value is not by
#   itself evidence of a current stall. Compare last_us for that.
facial-cli media_search --query Q [--mode name|fuzzy|semantic|tags|notes]
#   The receipt reports matched_count/excluded_count ONLY when counts_settled is
#   true. Ranking is asynchronous, so immediately after a query change the counts
#   are null and counts_settled is false — poll `media_tabs --action list` and
#   read display_count once display_provenance is "settled". query_diagnostics
#   and search_status are withheld on the same condition, so no field in the
#   receipt ever describes a different query than the one you sent.
facial-cli media_select --file PATH [--file PATH ...]
facial-cli media_open_selected
facial-cli media_folder_navigate --action open|close|toggle|up|down|page_up|page_down|home|end|enter|parent|refresh|commit|open_new_tab
# Actions are accepted while the navigator's blurred backdrop is still being
# captured; they settle that capture instead of being rejected (WP-064).
facial-cli media_video_control --action status|play_pause|play|play_library|pause|stop|seek_ms|volume|audio_track|subtitle_track|loop|capture_frame [--value N] [--out FILE.png]
facial-cli media_label_mutation --action create|update|delete|add|remove|clear [--path PATH] [--label ID_OR_NAME] [--name NAME] [--hex "#12ABEF"] [--confirm]
#   --label takes a name OR an id for add|remove, but update|delete require the
#   stable ID. Get IDs from `media_tabs --action labels`.
facial-cli select_tab --tab media
facial-cli ui_snapshot [--out FILE.png]
```

`--mode tags` / `--mode notes` rewrite the query into `tag:<q>` / `note:<q>`
filter chips. Accepted intents echo their payload in the receipt.
`media_video_control` targets the selected video. `status` returns structured live
time/length/volume and audio/subtitle track IDs in the applied receipt. `seek_ms` uses milliseconds,
`volume` uses 0–125 percent, and track actions use the IDs exposed by LibVLC.
`play` targets the Viewer panel. `play_library` remains in the compatibility vocabulary
but is rejected because the exact NAS matched p95 gate failed; video-tile Play selects
the file and routes the same one player to Viewer instead.
An applied Play receipt may intentionally report `status=preparing_surface`,
`playing=false`, `pending_path`, and `pending_surface_owner`; poll `status` until it
reports confirmed playback. During an owner handoff, `surface_owner` remains the
physically placed old owner until the reconciler moves the child.
Facial warms LibVLC's plugin/instance cache on a bounded background startup worker while
the normal service and model initialization runs; the first explicit Play action never
performs that one-time plugin warm-up on the UI frame.
`loop --value 1` enables the default repeat behavior; `loop --value 0` disables it.
Changing loop while paused preserves the current player and picture. The next explicit
Play applies the preference and restores the latest position and track/volume settings;
Pause during restoration remains pending until native transport confirms it. A restoration
failure stays visible and unconfirmed until successful reload/rebuild or Stop.
`media_label_mutation` is the live-GUI label path; it uses the already-open database and
returns the applied catalog/assignment state through the GUI's already-open store.

`capture_frame` asks the embedded player itself to export the currently decoded frame.
Its applied receipt includes `capture_path`, `capture_exists`, and the same live player
state. Relative `--out` paths resolve from the configured workspace root; omitting
`--out` writes a unique PNG below `.facial/ui-snapshots/live-video/`. Use this together
with `ui-inspect --tab media`: the SVG/layout artifacts prove deterministic egui chrome
and the LibVLC PNG proves decoded pixels. For exact live composition, launch with
`facial.exe --background`, navigate using `media_*` intents, then run `ui_snapshot`.
Its receipt reports `foreground_activation: false`, the output dimensions, native
surface diagnostics, `video_capture_source` (`libvlc` or `live_framebuffer_crop`), and
whether an active decoded frame needed compositing at the live Viewer bounds. Library
tiles remain static under the measured NAS fallback and cannot own the decoder.
No model workflow should bring the window forward.
Automated playback diagnostics must set `FACIAL_TEST_SILENT=1`; this passes
`--no-audio` to LibVLC so a test can never play through the operator's headset.

### CLIP model provisioning (semantic search)

Drop TWO ONNX exports into `product/models/` (or point
`FACIAL_CLIP_IMAGE_MODEL` / `FACIAL_CLIP_TEXT_MODEL` at them):

```text
product/models/clip-vit-b32-visual.onnx    # image encoder WITH projection head -> [1, 512]
product/models/clip-vit-b32-textual.onnx   # text encoder WITH projection head  -> [1, 512]
```

Use CLIPVisionModelWithProjection / CLIPTextModelWithProjection exports of
`openai/clip-vit-base-patch32` (the projection-head variants; plain
`last_hidden_state` exports are rejected by the load-time self-check). The text
encoder takes `input_ids` (int64, [1,77]) and optionally `attention_mask`; the
image encoder takes `pixel_values` (float32, [1,3,224,224]). The BPE
vocabulary is vendored at `product/assets/clip/bpe_simple_vocab_16e6.txt`
(MIT, from openai/CLIP). Runtime is the app's own tract engine — no Python, no
onnxruntime, CPU only. Load failures and absent models degrade to the local
metadata scorer with the reason in the toolbar status line.

### Failure modes

- "media db is unavailable" — use ui-intents against a running GUI or close the
  GUI and retry the headless command. Backend metadata commands (`media_fav_list`,
  `media_labels_list`, `media_meta_*`) fail this way by design rather than
  returning an empty result. Their live-GUI equivalents are
  `media_tabs --action labels` and `media_label_mutation`.
- A receipt whose note ends `WARNING intent applied but finalization failed`
  means the command DID take effect but its bookkeeping (archiving the intent,
  recording the action) did not. The state change is real; the intent file may
  remain in `intents/`. Re-issuing the command is safe for the read-only and
  set-style intents.
- `inventory_error: "inventory manifest table ... does not exist"` in scan
  diagnostics on the **first** scan in a brand-new workspace is expected: the
  last-good inventory table is created by that first write. It disappears on the
  next scan and never affects the row count. Persisting across later scans means
  the workspace database is not writable.
- "semantic search: local fallback (missing …)" — provision the CLIP models.
- "skipped N unindexed" — run `media_index_build` for that folder.
- Deleting `.facial/media/thumbs/` is safe; it rebuilds on demand. The shared
  `.facial/media/surrealdb/` store contains irreplaceable tags, notes, labels,
  favorites, label definitions, and settings as well as regenerable cache rows;
  back up the complete store with the workspace.

</topic>

<topic id="ref-gui-inspector" summary="Reference — the headless GUI inspector for layout review and visual regression" updated_at="2026-10-08">

## Reference: GUI inspector

### Native Media multi-label predecessor benchmark (WP-087)

Use the version-matched packaged portable executable with `--background --media-label-benchmark` and `FACIAL_MATCH_BENCHMARK_CONFIG` naming a bounded JSON capture config outside the fixture workspace. Capture config schema 1 retains `run_id`, `git_commit`, `model_generation`, `schema_generation`, `fixture_generation`, `cache_state`, `input_script_sha256`, `hardware_manifest_sha256`, `display_profile_sha256`, and `power_mode`; add `state` (`media_labels_baseline` or `media_labels_candidate`) and `media_labels_workspace` (absolute path to an existing empty dedicated directory). Optional declared admission values never prove runtime admission. Each run requires a different empty workspace; configured operator/repository roots, nonempty directories, and reparse ancestors are rejected before service startup.

The native fixture reuses the 50,000-key empty-vector/five-ordered-label Media caches and names-off virtualized view. It forces Inter 19, 1920×1080, egui scale 1, background nonactivation, no persisted window geometry or controller acquisition, and unconfigured identity. Capture samples every native CPU frame over 30-second warmup plus 120-second measurement, excluding vsync. Raw JSONL lives in the dedicated workspace `.facial/benchmarks/<run_id>.jsonl`; source/executable/relative-fixture hashes, measured display assertions, paired previous-frame tile work, and process-lifetime Match worker/model/index admission counters plus conservative Match database-handle request counts accompany the samples. A unique fixture application ID isolates eframe application-data memory from operator state; the fixture may create its own application-data directory. Any admission, display drift, loss, or insufficient sample/window coverage invalidates proof. UI intents are withheld during capture and resume after its terminal deadline, so exact background `ui_snapshot` inspection can run outside timing without changing the fixture during measurement.

Acquire baseline/candidate/candidate/baseline using the same packaged binary and hardware/display/cache/input protocol. `analyze-match-render-samples.py --media-label-ab-manifest FILE` independently reconciles the four streams and named artifact hashes. Timing remains untrimmed: candidate p50/p95 overhead is at most 10 percent and candidate p95 is below 16.7 ms; equal per-measured-frame visible work is required. This native route supplements the unchanged canonical headless Media inspector gate; its result alone cannot hide a historical red gate or supply the independent attribution/release verdict.

For repeated native label-budget failures, the harness explicit `-DiagnosticPhaseProfile` mode normally accepts only the guard-owned `build-artifacts/cargo/release/facial.exe`. The explicit alternative `-DiagnosticPhaseProfile -PackagedPhaseProfile -ExtractionProof PATH` accepts the current canonical versioned portable after validating a bounded non-reparse FACIALVERIFY minimal-extraction proof: exact version/root, GUI/CLI/setup hashes, all six payload hashes, typed successful 38-field receipt checks, and fourteen unchanged package/source inputs. Supply the retained extraction JSON, not the installer receipt alone. Each lane rechecks the original proof and inputs before launch and after capture, including rejected lanes; actual raw headers must match the supplied compiled Git/lock/UI/library/collector identities. Packaged mode forbids Puffin and graph inputs, records the matched extracted snapshot-CLI provenance in successful and rejected receipts, and remains diagnostic-only; it never invokes the acceptance analyzer. It sets exact `FACIAL_MEDIA_LABEL_PHASE_PROFILE=1`; ordinary acquisitions clear that flag and require the canonical portable artifact. The diagnostic buffers at most 20,000 records pairing previous native CPU with update, render, tile-label and Viewer-label timings, then exports `.facial/benchmarks/media-label-phase-profile.json` only after a sealed terminal capture. Five nonoverlapping subphases separate chrome/grain, Media preparation, Library, Viewer panel and completion; checked subtraction records remaining render time. On Windows, cumulative kernel/user CPU counters cover only the current GUI thread during update. Interpret CPU accounting across time bins because submillisecond resolution is not guaranteed; a zero short-frame delta does not prove descheduling. Counter errors/regressions or inconsistent phase nesting reject the diagnostic. The outside-update residual includes eframe/egui/backend/OS work; it is not exact GL timing. Timers can perturb results. Profiled headers are marked diagnostic-only and rejected by the acceptance analyzer; diagnostic harness output cannot accept a release. In the default guarded mode, the separately verified payload CLI serves only the compatible snapshot route and is explicitly recorded as an unmatched source build; the packaged alternative binds the matched CLI through the extraction proof.

The diagnostic sidecar alone is bounded to 32 MiB; canonical raw capture remains 20 MiB. Each paired row also contains `between_updates`: update-end to Debug-layer CPU paint-primitives marker, that marker to next root input, and root input to update entry, with checked elapsed times and own-thread kernel/user counter deltas. The fixed marker triplet rejects missing/duplicate/order/thread/read/poison failures through `frame_marker_inconsistent`. The Debug marker is not guaranteed last among other Debug layers; it executes before backend cleanup, texture frees and swap, and is never GPU completion. Its callback changes backend state and can perturb timing. All markers are disabled outside the explicit diagnostic mode.

Optional phase sidecars retain one immutable first-invalid-input record: capture-origin microseconds, hover presence, event-kind bits and viewport focus, without text, keys or coordinates. Harness receipts retain first sampled own-GUI foreground UTC and elapsed milliseconds; sampled evidence does not prove continuous focus or database-request causality.

The same optional supported-scope diagnostic aggregates the first of exactly two root context changes per recorded row, including nested make_not_current/make_current wall and own-thread CPU totals/maxima. One-shot root-frame arms require the completed reporter before export; paired count must equal every raw/profile row. Its same-pair paint-to-input denominator permits bounded attribution of the pre-input context only, with no GPU or full-gap claim.

The repo-owned eframe 0.27.2 backend at product/vendor/eframe backports upstream PR8461 viewport identity tracking. It skips a context switch only when both the tracked viewport and actual current surface match, and invalidates identity on surface recreation, GC and suspend. Its ignored Windows wp087_hidden_context_lifecycle test uses actual hidden/inactive windows and pixel readbacks for root/deferred/immediate switching, size change, recreate, GC and explicit suspend/reinitialize. Quiet checks sample visibility/foreground at each phase; this is not continuous focus proof or OS suspend coverage. Base archive, ordinal file-tree hashes, patch identity and licenses are recorded in provenance.json. Existing Puffin line/mandatory-child scope assumptions are incompatible with this backend change; candidate diagnosis uses phase-only profiling, followed by unchanged packaged canonical gates.

A separate swap diagnostic requires the default-off build feature `media-label-puffin-profile`, exact `FACIAL_MEDIA_LABEL_PUFFIN_SWAP_PROFILE=1`, and harness `-DiagnosticPhaseProfile -PuffinSwapProfile -ResolvedFeatureGraph <actual-cargo-metadata.json> -ResolvedFeatureGraphReceipt <source-bound-receipt.json>`. Missing build support or graph proof rejects startup. The actual locked Cargo metadata command selects that feature and verified `x86_64-pc-windows-msvc`; its receipt binds exact graph, Cargo manifest/lock and embedded UI/lib/collector hashes. Both harness and runtime reject multiple/different puffin versions, nonempty features except its empty default, uninspected puffin consumers, different pinned GUI dependencies, or epaint/rayon. The harness retains proof under fresh run evidence; runtime checks original reparse components and creates exact copies inside the already validated isolated workspace before enabling scopes. Public puffin 0.19.1 own-thread callbacks retain only bounded numeric endpoints and the exact root Glow swap scope. Each previous-frame row carries one swap wall interval and cumulative own-thread CPU endpoints, bounded by that frame's paint marker and next root input. This measures CPU-side `swap_buffers`, never GPU completion or the whole between-update gap; context switching and event-loop work remain unattributed. Every enabled GUI scope incurs additional clock/CPU calls, so this remains noncanonical. The first bounded failure code distinguishes clock/read/regression/thread/limits/metadata/parser/missing/duplicate/frame/interval failures; failure disables new scopes and rejects the diagnostic. Capture completion freezes required scope proof before terminal export. Swap sidecars alone use a 40-MiB bound (phase-only sidecars stay 32 MiB; canonical raw stays 20 MiB), with 20,000 records unchanged.

The GUI inspector renders every tab **headlessly** — egui computes each widget's
rectangle on the CPU, so **no window appears** — and writes, per tab, a directly
viewable PNG, a vector wireframe, and a structured layout a model can read. Use it to keep the GUI
clean, focused, and organised: review it whenever you add or move panels, buttons, or
fields, and as part of testing a GUI change.

Run:

```
facial-cli ui-inspect [--out DIR] [--tab VOCAB ...]
```

- No flags → captures the default tabs and their forced-state
  presets (Media alone contributes settings, scrollbar, video, label, tab,
  folder-navigator, international-name and collection states). Do not work from
  a memorised list: **read `index.json`** in the output directory. It is the
  authoritative inventory, one entry per capture, each with its `png`, `svg`,
  `layout` filenames and an `enforcement_gate` flag (see below).
  `--tab` (repeatable) limits to specific tabs (`media | project | quality_iq |
  identity | duplicates | run_debug | manual | match | lanes | options`; `compare`
  remains accepted as an alias). `options` renders only when you ask for it by
  name; it is not part of the no-flag sweep.
- Output (default `<workspace_root>/.facial/ui-snapshots/<timestamp>/`):
  - `<tab>.svg` — a labelled wireframe of panels/buttons/fields. **Open it in
    a vector viewer** when vector inspection is useful.
  - `<tab>.png` — the same wireframe rasterized in-process with pure-Rust `resvg`;
    models can open it directly without browser automation or an external converter.
  - `<tab>.layout.json` — `screen` size, and `texts` / `rects` each with `x,y,w,h`. A
    model reads this to detect problems precisely.
  - `index.html` (links every tab PNG, SVG, and layout) + `index.json`.
- Output is deterministic **for a fixed `--out`**: rerunning into the same
  directory with an unchanged GUI produces a byte-identical `layout.json`.
  Compare a before and after that way — run, save a copy, change the GUI, run
  again into the same `--out`, diff.
  Two runs into *different* `--out` directories are **not** byte-identical, and
  this is not a regression: the fixtures live under the output directory, so its
  name appears in the breadcrumb text and shifts the x coordinates of everything
  after it. Diffing `snapshot-a/` against `snapshot-b/` produces dozens of
  meaningless differences.
- The inspector keeps its media metadata database inside the snapshot directory. You can
  run it while Facial is open: it does not lock or modify the live workspace metadata and
  should not display a database-lock warning merely because the GUI is running.
- The inspector disables both controller acquisition routes before rendering. This keeps
  headless inspection device-neutral and prevents a connected pad from navigating or
  synthesizing Start/Menu Alt+Tab. Use `facial-cli controller-probe` for controller
  acquisition and state instead.

How to read it (find issues without opening the app). **These are leads to look
at, not a pass/fail test** — run them against a known-good build first and treat
only the *new* entries as findings. Applied blindly to a healthy build they
report hundreds of items, because a scrolled-past widget and a broken one look
the same in the geometry:

- **Off-canvas**: any text/rect where `x + w > screen.w` or `y + h > screen.h`.
  Read `screen` from that preset's own `layout.json` — presets render at
  different sizes (900x900, 620x640, 1920x1080 and 3840x2160 all occur), so a
  hardcoded 1280x800 misjudges them. Content inside a `ScrollArea` legitimately
  extends past the viewport; the `clipped` flag marks geometry the renderer
  actually cropped, which is the stronger signal.
- **Overlap**: two texts at nearly the same `y` whose `x` ranges intersect.
  Widgets in separate scroll areas or popups can overlap legitimately.
- **Cramped / wasted space**: many single-line rows with tiny or uneven `y` gaps;
  zero-width text rows are empty placeholders eating vertical space.
- **Duplicates**: the same label text appearing twice usually means a redundant
  control.

When you add a GUI widget, keep it inspectable: render through `FacialApp::render_ui`
(both the live app and the inspector call it), so new widgets appear in the next
snapshot automatically.

**Some presets are gates.** They also write a normal PNG/SVG/layout — the point
is that they additionally *assert* something, and a broken assertion fails the
whole `ui-inspect` run with a specific message. A non-zero exit from
`ui-inspect` is therefore a real regression, not a rendering hiccup. They are
marked **GATE** in `index.html` and carry `"enforcement_gate": true` plus an
`"invariant"` string in `index.json`, so you never have to recognise them by
name:

- `media_folders_opaque_backdrop` — the Folders window must paint after its own
  full-screen blurred backdrop. If the backdrop paints last it covers the window
  and the app looks frozen behind a blur.
- `media_render_txn_free` — a settled media frame must open **no new** storage
  transactions. A database read inside the paint loop is what makes a large
  folder stutter. Its label reports a running total ("stayed at 26"): that total
  is cumulative since launch, so a non-zero number is expected and only a
  *change* across the measured frames fails.
- `media_collection_remove_row` — the ★ Favorites tab must offer **Remove from
  view** for a row whose file does not exist.
- `media_international_names` — no two tile captions on the same baseline may
  overlap, and every script fixture must render (so the check cannot pass by
  rendering nothing).

If one fails, read its message: it names the exact invariant and the observed
values, and the failing render is written before the gate runs, so the artifact
is still on disk to inspect.

</topic>
