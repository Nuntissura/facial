# facial specification

## 1) Purpose and intended use
`facial` is a local Rust desktop app that combines headshot-quality, identity, dedupe, and face-IQ behaviors from five source families:
- `facet`
- `python-ofiq`
- `deepface`
- `imagededup`
- `eDifFIQA`

The app is designed for high-volume headshot preselection workflows and model/operator testing workflows with deterministic, local, non-destructive defaults.

## 2) Runtime model and constraints
- Runtime language is Rust.
- Plugin execution uses `product/src/plugins/*.rs`; no Python runtime is used for primary feature execution.
- Plugin manifests in `product/plugins/**/metadata.json` are source-of-truth for discoverable features.
- App install root and runtime workspace root are separate.
- Runtime events must be emitted to `<workspace_root>/.facial/data/events.jsonl` unless `FACIAL_DATA_ROOT` overrides the data root.
- `set_copy_location` is required before running pipeline or sort actions.
- `set_workspace_root` selects the runtime root for `.facial/data`, `.facial/worktrees`, API queues, receipts, and debug events.
- **WP-077/WP-078 timeline ledger:** `facial-cli timeline-ledger` is a provider-neutral, anchor-discovered research-intake module. It runs an embedded SurrealDB ledger below `<timeline-project-root>/.facial/timeline-ledger/`; all other Facial persistence uses the separate application store below `<workspace-root>/.facial/media/surrealdb`. Workers provide bounded observations only; the engine fetches sources and creates source captures, IDs, proposal records, and rejection audits. Canonical facts, coverage records, and Obsidian projections remain coordinator-owned. Shared locations resolve from `timeline-maintenance.yaml`, never an absolute vault path. Release packaging compiles SurrealDB into both executables and independently initializes a fresh ledger from the extracted installer payload; no separate database service is installed or required.
- Default ingest mode is `copy`; `in_place` is explicit and surfaced in state.
- No plugin, pipeline, or debug action may launch external windows.

## 3) Source-app behavior to copy

### 3.1 `facet` behavior contracts
`facet` provides lightweight quality and cleanup behaviors used as the first-pass culling layer.

- `quality_pass`
  - Output file: `runs/<run_id>/facet/quality_pass/quality_pass.json`
  - Payload: per-image scoring with:
    - `path`, `file_size`, `width`, `height`
    - `quality`, `technical_sharpness`, `eyes_sharpness`
    - `exposure`, `color_balance`, `dynamic_range`, `noise_estimate`
    - `quality_band` (`excellent|good|usable|weak|reject`)
    - `headshot_candidate` (quality>=68)
    - `source: facet_native`
- `composition_pass`
  - Output file: `runs/<run_id>/facet/composition_pass/composition_pass.json`
  - Payload:
    - `composition_score`, `center_bias`, `entropy`, `dynamic_range`, `noise`
- `faces_pass`
  - Output file: `runs/<run_id>/facet/faces_pass/faces_pass.json`
  - Payload:
    - `face_count`, `face_confidence`, `face_region`, `eye_open`, `region_score`
- `duplicate_pass`
  - Output file: `runs/<run_id>/facet/duplicate_pass/duplicate_pass.json`
  - Output summary:
    - `feature`, `method`, `count`, `policy`, `groups`, `total_members_in_duplicate_groups`, `coverage_percent`
    - per-group fields: `group_key`, `member_count`, `member_files`, `avg_similarity`, `min_similarity`, `max_similarity`, `avg_quality`, `total_file_size`, `representative`, `signature`, `matches_threshold`
  - Policy: `min_group_size` = 2, `min_avg_hash_similarity` = 98.0, similarity units = percent
- `burst_blink_pass`
  - Output file: `runs/<run_id>/facet/burst_blink_pass/burst_blink_pass.json`
  - Output payload:
    - `count`, `mean_embedding_similarity`, `policy`, `blocks`
    - per-block fields: `burst_key`, `count`, `blink_frames`, `blink_ratio`, `mean_embedding_similarity`, `recommended_keep`, `items`, `burst_contains_blink`
    - per-item fields: `path`, `face_count`, `capture_unix_ms`, `eye_open`, `quality`, `blink_like`, `headshot_ready`
  - Policy: `min_burst_size` = 2, `blink_closed_threshold` = 35.0
- `diagnostics_pass`
  - Output file: `runs/<run_id>/facet/diagnostics_pass/diagnostics_pass.json`
  - Payload: run root plus per-image `sha256`, `ahash`, `dhash`, `phash`, `capture_unix_ms`, `quality`

Use cases:
- Build an initial headshot shortlist and reject duplicates/near-duplicates.
- Stabilize burst sessions by selecting a deterministic keep candidate per burst group.
- Keep reproducible diagnostics for visual review.

### 3.2 `python-ofiq` behavior contracts
`python-ofiq` contributes deterministic face-quality scoring with explicit scalar and vector outputs.

- `setup_data`
  - Output file: `runs/<run_id>/python-ofiq/setup_data/setup_data.json`
  - Payload:
    - `status`, `engine`, `version`, `dimensions`, `dimension_count`, `score_0_100`
    - `thresholds`: `scalar_quality_headshot_min` (68.0), `vector_quality_gap_tolerance` (25.0), `quality_score_range`
- `scalar_quality`
  - Output file: `runs/<run_id>/python-ofiq/scalar_quality/scalar_quality.json`
  - Payload:
    - per-image `path`, `scalar_quality`, `quality_band`, `dimension_sum`, `dimension_count`
    - `face_count`, `face_confidence`, `face_eye_open`, `face_region`, `source`
  - Contract: values are deterministic per input image.
- `vector_quality`
  - Output file: `runs/<run_id>/python-ofiq/vector_quality/vector_quality.json`
  - Payload:
    - `schema`: versioned dimension list (`version: 0.2-native`, `dimension_count`, `dimensions`)
    - per-image `scalar_quality`, `quality_band`, `quality_vector`, `dimensions`
    - `quality_gap_vs_dimension_mean`, `quality_band_summary`, `metadata`, `vector_cells`

Use cases:
- Headshot rank filtering by deterministic scalar thresholds.
- Audit fine-grained quality dimensions before final pruning.
- Derive calibration from shared dimension schema.

### 3.3 `deepface` behavior contracts
`deepface` contributes identity-style workflows and face-region/embedding proxies.

- `detect`
  - Output file: `runs/<run_id>/deepface/detect/detect.json`
  - Payload:
    - `feature`, `count`, `policy` and per-row fields:
    - `path`, `skin_region_proxy`, `face_confidence`, `detection_score`, `passed`,
      `quality_band`, `face_quality`, `regions`
  - Policy: face considered valid when `detection_score >= 25.0`
- `analyze`
  - Output file: `runs/<run_id>/deepface/analyze/analyze.json`
  - Payload:
    - `feature`, `count`, `policy` and per-row fields:
    - `path`, `mean_luma_proxy`, `luma_std_proxy`, `contrast_proxy`,
      `exposure_proxy`, `noise_proxy`, `skin_ratio_proxy`, `eye_open_proxy`,
      `face_confidence`, `skin_region_proxy`, `face_quality`, `quality_band`, `region`,
      `vector_hint`
  - Policy: no age/gender/emotion prediction; measured image proxies only.
- `represent`
  - Output file: `runs/<run_id>/deepface/represent/represent.json`
  - Payload:
    - `feature`, `count`, `items`, `notes`
    - per-row: `id` (sha256), `path`, `embedding_dim`, `embedding_sum`, `embedding_norm`,
      `embedding_unit` (`head`, `max_component`, `min_component`)
    - identity-engine mode: with provisioned embedder, output switches to ArcFace ONNX path
      and includes `engine`, `model_sha256`.
- `register`
  - Output file: `runs/<run_id>/deepface/register/register.json`
  - Payload:
    - `index` list items with `id`, `path`, `quality_score`, `face_count`, `face_confidence`
    - `index_size`, `index_quality.avg_quality`
- `find`
  - Output file: `runs/<run_id>/deepface/find/find.json`
  - Payload:
    - top-level: `feature`, `count`, `rows`, `top_k` (5), `accepted_queries`, `threshold`
    - per-row:
      - `query`, `query_quality`, `query_face_count`, `candidates`, `candidates_found`,
        `best_similarity`, `top_gap`, `threshold`, `decision`
- `verify`
  - Output file: `runs/<run_id>/deepface/verify/verify.json`
  - Payload:
    - `feature`, `count`, `pairs`, `threshold` (0.86), `soft_threshold` (0.76), `verified_pairs`
    - per-pair fields: `a`, `b`, `similarity`, `similarity_percent`, `distance`,
      `verified`, `decision`, `decision_confidence`, `quality_gap`, `quality_a`,
      `quality_b`, `face_count_delta`, `explain`

Use cases:
- Build quick face-index checkpoints for a model campaign.
- Run nearest-neighbor checks and pairwise verification for identity consistency.
- Keep all identity decisions transparent via structured decision fields.

### 3.4 `imagededup` behavior contracts
`imagededup` contributes dedupe grouping and candidate removal.

- `hash_duplicates`
  - Output file: `runs/<run_id>/imagededup/hash_duplicates/hash_duplicates.json`
  - Payload:
    - `count`, `duplicates_found`, `total_candidate_pairs`, `coverage_percent`, `groups`
    - per-group fields: `group_key`, `type`, `paths`, `count`, `type_size_total`, `best_keep`, `method`
- `cnn_duplicates`
  - Output file: `runs/<run_id>/imagededup/cnn_duplicates/cnn_duplicates.json`
  - Payload:
    - `count`, `pairs`, `threshold` (75.0), `pairs_selected`, `pairs_considered`, `method`
    - per-pair fields: `a`, `b`, `similarity`, `a_quality`, `b_quality`, `method`, `units`
- `remove_candidates`
  - Output file: `runs/<run_id>/imagededup/remove_candidates/remove_candidates.json`
  - Payload:
    - `count`, `remove_list`, `pairs_threshold` (78.0), `policy`, `images_scanned`
    - per-action fields: `path`, `action`, `keep`, `component_id`, `similarity_to_keep`, `decision` (`keep_score`, `remove_score`, `score_delta`, `reason`)

Use cases:
- Generate conservative removal candidates from hash/CNN dedupe evidence.
- Preserve traceability by storing keeper/removal rationale.
- Review component-level duplicate connectivity before deleting anything.

### 3.5 `eDifFIQA` behavior contracts
`eDifFIQA` contributes multiple deterministic quality profiles and a batch consensus mode.

- `model_t`, `model_m`, `model_s`, `model_l`
  - Output files:
    - `runs/<run_id>/ediffiqa/<model_id>/<model_id>.json`
  - Payload:
    - `feature`, `count`, `model`, `model_profile`, `items`
    - per-image fields: `path`, `model`, `score`, `score_components`, `dims`, `pass_quality`, `face_count`, `face_confidence`, `eye_open`, `quality_delta`, `best_model_for_image`, `status`
- `batch_inference`
  - Output file: `runs/<run_id>/ediffiqa/batch_inference/batch_inference.json`
  - Payload:
    - `matrix` rows with per-model scores and winning model info
    - `model_summary`, `winner_counts`, `winner_score_stats`

Use cases:
- Compare profile sensitivity under one pass across five quality variants.
- Export comparative scoring for manual calibration by campaign type.

## 4) Unified feature registry and overlap handling
- Runtime features are exposed as `plugin_id:feature_id` keys from manifests.
- No-context model or operator can consume outputs from:
  - `quality` features (`facet`, `python-ofiq`, `ediffiqa`)
  - `identity` features (`deepface`)
  - `dedupe` features (`facet`, `imagededup`)
- Overlap is handled by:
  - explicit source attribution in each payload,
  - deterministic feature ordering,
  - operator-selectable feature selection.
- Plugin run status is surfaced immediately in UI and debug log, then in `results.json`.

## 5) Navigation and state surfaces
### 5.1 UI surfaces
The GUI is a single window organized as a header strip, nine tabs, and a status bar
(layout per WP-009/013/014, identity per WP-015). 

- Header strip (one row, every tab)
  - logomark + `facial` wordmark,
  - text tab strip (`Media | Timeline | Project | Quality & IQ | Identity | Duplicates |
    Run | Compare | Manual`) with an underline on the active tab,
  - right-aligned unified Settings and Global Refresh controls (F5 refresh).
- Status bar (one row, every tab)
  - workspace root (elided, hover for full), copy/output-folder readiness,
  - last run state; accent "working…" while a scan/decode/pipeline is in flight.
- Project tab
  - project name input, `work in place` toggle, `new worktree`,
  - worktree selector (per project), import-images paths box + import action,
  - model registry list + add-model form.
- Quality & IQ / Identity / Duplicates tabs
  - feature checkboxes for the plugins mapped to that tab
    (mapping: deepface->Identity; imagededup + facet duplicate/burst->Duplicates;
    facet diagnostics->Run & Debug; remaining facet + python-ofiq + ediffiqa->Quality & IQ),
  - Identity tab additionally holds the identity-engine setup (ArcFace/YuNet paths).
- Run tab
  - selected-feature summary, run controls, run output + run summary,
  - sort-run-into-folders controls (keep/review/cull; optional in-parent dirs).
- Manual tab
  - rendered MANUAL.md with quick-link section jumps.
- Compare tab (operator-facing side-by-side visual compare tool; see below)
- Unified Settings window
  - header-adjacent entry with Media, Playback, Controls, and App categories; WP-083 adds
    the fifth Match processing-policy category without duplicating Match -> People,
  - App contains workspace root + copy/output folder, theme/font controls, and the
    Advanced / Debug surface (last model action/receipt, events, snapshot, artifacts).
- Parallel lane model/headless workflow (WP-028/WP-029/WP-030; distinct from the Compare tab)
  - primary purpose: make large-folder work parallel, explicit, attributable, and recoverable.
  - target scale: multiple project folders with 10,000+ images each; 40,000+ image sessions must not
    require one serial lane or one model guessing from a screenshot.
  - each lane is a durable work unit with a stable `lane_id`, `name`, `mode`, `folder`,
    `recursive` flag, scan status, item count, current cursor, optional selected features,
    optional claim owner, and last receipt/action.
  - lane modes:
    - `compare`: visual folder review and side-by-side navigation for the operator.
    - `review`: model/human review over a lane-bound folder or review session.
    - `batch`: headless processing over a lane-bound folder with selected features.
  - lane layout presets: `2`, `4`, `8`, and `custom` lanes, with add/remove controls capped by
    runtime configuration. The default visible workspace remains two lanes for readability, but
    expanding lanes must be obvious from the UI and manual.
  - lane setup helpers: name lane, clone lane settings, clear lane, scan lane, scan all lanes,
    optional sync navigation for compare mode, and explicit per-lane status.
  - model workflow helpers: lanes are listable, claimable, releasable, and inspectable through
    command/receipt APIs; no model should infer lane state from screenshots alone.
  - processing helpers: batch lanes run through the file-based queue with bounded concurrency;
    each lane writes receipts and run outputs separately, so failures isolate to one lane.
  - data safety: lane scans do not mutate source images; batch processing keeps existing copy/in-place
    semantics and must not delete source assets.
  - Lanes are a model/automation concept and command/receipt surface. They must not rename,
    hide, or replace the operator's Compare tool.
- Compare tab (WP-013 base behavior, WP-014 presentation + interaction)
  - one card per compare pane combining folder controls, an image-dominant viewport, and a
    navigation footer (prev/next, current/total, numeric jump, current filename);
  - per-pane folder path, recursive scan flag, current image cursor, scan/decode status;
  - folder selection through an in-app egui folder browser (drive buttons, up, descend,
    confirm) — never a native OS dialog (no-window rule applies to folder picking);
  - navigation inputs: footer buttons, numeric jump + Enter, mouse wheel over the image,
    and arrow keys when no widget holds focus (arrows act on the hovered compare pane, or the
    only pane);
  - optional "Sync panes" toggle (default off) that applies relative navigation to all
    compare panes by the same step; with it off, panes are fully independent (WP-013 contract);
  - the previously decoded image stays visible while the next decodes (no blank flash);
  - disabled controls (e.g. prev/next before a scan) are grayed out, never hidden.
- Manual panel (right panel)
  - startup and run flow instructions,
  - safety rules,
  - common failures + recovery.

### 5.1.1 Flat GUI theme and visual identity (WP-014 layout, WP-015 identity)
- Two palettes, one structure (`theme_mode` config, `FACIAL_THEME` env, Settings → App toggle):
  - Paper (light, default): warm paper desk (`#F0EDE4`), sheet cards (`#FBF9F3`),
    recessed wells (`#E5E0D3`), denim ink text (`#263859`), quiet rules (`#CDC7B8`).
  - Ink (dark): slate desk (`#1B212E`), ink sheets (`#242C3D`), dark wells (`#141924`),
    paper text (`#E9E4D6`), dark rules (`#3A4358`).
- One vermilion accent (`#D6452A`) in both modes, reserved for: active tab underline,
  at most one primary button per surface, focus/busy state. Never inside data surfaces
  (images, logs, event streams). Semantic inks: ok green, warn amber, error brick.
- Typography: Inter (vendored TTF, SIL OFL, `product/assets/fonts/`) as the UI face,
  Inter SemiBold for headings (~1.35x), monospace reserved for code/log/event text;
  egui default fonts remain in the fallback chain for glyph coverage. Counts render
  with thousands separators.
- Flat means flat: no background texture, no grid overlay, no shadows, no gradients;
  small uniform corner rounding (3-4 px).
- Identity: painted logomark (face-detection corner brackets + accent dot) beside the
  wordmark; Phosphor icon set on tabs and key buttons; OS window icon from the same
  motif; minimum window 980x640; window geometry persists (user app-data store).
- Single-row header (logomark, wordmark, icon+label tab strip with accent underline,
  right-aligned refresh) and a slim bottom status bar (workspace root, output-folder
  state, last run state / accent "working…" while busy) on every tab.
- Compare light-table: each photo sits on a white mat with a hairline edge, filename
  caption under the print (hover the image for the full path); designed empty/loading/
  error states (large faint icon + one line) centered in the well.
- Every non-Compare tab body scrolls vertically so content can never sit unreachable
  below the window edge; Compare sizes itself to the viewport instead.
- Theme guardrail: `Visuals.widgets.noninteractive.weak_bg_fill` must stay opaque —
  egui fades disabled widgets toward this color, and a transparent value makes every
  disabled widget invisible app-wide instead of grayed out.

### 5.2 State model
- `project_name`: current campaign bucket.
- `worktree_path`: selected project worktree.
- `selected_features`: chosen `plugin:feature` keys.
- `run_output`: latest `results.json` path (latest completed run summary).
- `run_summary`: not stored inline in state; derive from `run_output`.
- `debug_lines`: event stream from runtime bus.
- `workspace_root` / `copy_location`: runtime roots (Settings → App; gate on copy_location).
- `in_place`: explicit ingest mode flag, surfaced in state and snapshots.
- sort fields: `sort_run_id`, `sort_in_parent`, keep/review/cull dirs, sort status.
- identity engine: model/detector paths + load status.
- lanes: per-lane id, name, mode, folder, recursive flag, file list/count, cursor, scan/decode
  state, claim owner/status, selected features, last action/receipt, errors; `compare_sync` toggle;
  folder-picker open state.
- display: `font_size_pt`, `theme_mode` (persisted to config).

## 6) Built-in manual requirement
The app must expose an in-UI manual suitable for no-context model use.

Must include:
1. how to start and select a project
2. how to ingest assets
3. how to toggle copy vs in-place
4. how to run each source-app feature
5. where outputs are written
6. where errors and event traces appear
7. how to recover and re-run

Manual must remain visible/accessible in UI and include:
- no-window rule (`no Explorer/Browser launch from app controls`)
- explicit feature key format (`plugin_id:feature_id`)
- default copy-mode path contract (`<copy_output_folder>/runs/<run_id>/<plugin>/<feature>/`)
- in-place path contract (`<source_parent>/.facial/runs/<run_id>/<plugin>/<feature>/`)

Spec must also include:
- identity configuration paths/vars:
  - `identity_manifest_path` / `FACIAL_IDENTITY_MANIFEST` (only trusted startup input)
  - `identity_model_path` and `identity_detector_path` are explicit-provisioning import history only; raw paths are never trusted at startup
  - `identity_reference_dir` / `FACIAL_IDENTITY_REF_DIR`
  - `identity_negative_dir` / `FACIAL_IDENTITY_NEG_DIR`
  - `identity_threshold` / `FACIAL_IDENTITY_THRESHOLD` (match cutoff, default 0.5)
  - `identity_margin` / `FACIAL_IDENTITY_MARGIN` (required ref-vs-neg margin, default 0.1)
  - `identity_count_threshold` / `FACIAL_IDENTITY_COUNT_THRESHOLD` (min YuNet score for a face to be *counted* in gate output, default 0.9; separate from the lower internal alignment floor)
- the copy/output location gate (`set_copy_location`) required before running any pipeline or sort action.
- general configuration matrix (file `product/config/default.json` + env overrides):
  - `workspace_root` / `FACIAL_WORKSPACE_ROOT`; `FACIAL_REPO_ROOT` (install-root override)
  - `FACIAL_DATA_ROOT` (relocate `.facial/data`), `FACIAL_WORKTREES_ROOT`
  - `copy_location` / `FACIAL_COPY_LOCATION`
  - `ingest_in_place_default` / `FACIAL_INGEST_IN_PLACE`
  - `max_debug_events` / `FACIAL_MAX_DEBUG_EVENTS`
  - `font_size_pt` / `FACIAL_FONT_SIZE` (10-48, default 19)
  - `theme_mode` / `FACIAL_THEME` ("paper" | "ink", default "paper")
  - `framing_closeup_min` / `FACIAL_FRAMING_CLOSEUP_MIN`;
    `framing_threequarter_min` / `FACIAL_FRAMING_THREEQUARTER_MIN`

### 6.2) Headless CLI and file-based command/receipt protocol
The app is fully model-drivable without a window or socket. Detailed reference lives in
MANUAL topic `swarm-command-api`; the contract:

- Directory protocol under `<api_root>` (= `<workspace_root>/.facial/data/api`, or
  `FACIAL_DATA_ROOT/api`): `commands/` (input queue, `<action_id>.json`), `processing/`
  (atomic rename while running), `receipts/` (terminal receipt per action),
  `intents/` (ui-intents the live GUI applies on its own frames, one per frame).
- Executable entry points: GUI-subsystem `facial.exe [--background]`; console-subsystem
  `facial-cli ui-inspect [...]`, `facial-cli run-queue [--once | --watch [--poll-ms N]]` (drains `commands/`; `--watch`
  loops until `<api_root>/stop` exists), `facial-cli command <path>`,
  `facial-cli command --json '<json>'`, and convenience builders for single commands.
- Backend command kinds: `list_features | list_models | list_worktrees | get_state |
  start_run | get_run_status | get_run_summary | list_artifacts | read_artifact |
  set_workspace_root | set_copy_location | sort_run | identity_status | match_status | match_faces | identity_gate |
  identity_gate_dir | identity_dedup | render_eval | calibrate_threshold |
  anchor_montage | review_init | review_claim | review_decide | review_status |
  review_montage | review_export` (review queue per section 14.1, identity tooling
  per sections 14.2/14.3; full reference in MANUAL topic `swarm-command-api`).
- UI-intent kinds (applied by the live GUI, receipt on apply): `set_project |
  set_worktree | select_tab | set_features | set_in_place | import_paths | start_run_ui`.
- Receipts carry `action_id`, kind, status (`applied|rejected|ok|error`), actor,
  protocol_version, timestamps, result, error/note. Exit codes: 0 = ok/accepted/applied;
  1 = error/rejected/parse failure.
- On startup the CLI path recovers stranded `processing/` entries before draining.
- `sort_run` contract: sorts a completed run's images into `keep | review | cull`
  buckets (copy, non-destructive, into `<copy_output_folder>/keep|review|cull`), or — with
  `--in-parent` and explicit per-bucket dirs — into operator-chosen folders; returns
  per-bucket counts + total in the receipt.

### 6.3) Lanes command/receipt protocol (WP-029/WP-030)
Lanes are the broad parallel-work unit for model/headless processing and recovery.
WP-031 restores the visible operator tool as Compare; WP-029 implements the durable
headless lane registry and scan/claim/status commands. WP-030 implements bounded
per-lane batch execution through headless command/receipt verbs.

- Lane state root: `<workspace_root>/.facial/lanes/`.
- Canonical lane registry: `<workspace_root>/.facial/lanes/lanes.json`.
- Lane claim files: `<workspace_root>/.facial/lanes/claims/<lane_id>.json`; claim-by-create,
  release-by-owner, steal only when explicitly requested and recorded.
- Lane receipts: regular API receipts plus lane-specific result payloads; aggregate batch
  commands also write normal child receipts at `receipts/<lane_action_id>.json` for each
  lane result.
- Lane IDs are stable strings (`lane-001`, `lane-002`, ... or persisted equivalents), never
  positional UI labels.
- Implemented WP-029 lane command kinds:
  - `list_lanes`
  - `set_lane`
  - `scan_lane`
  - `scan_all_lanes`
  - `claim_lane`
  - `release_lane`
  - `lane_status`
- Implemented WP-030 lane batch command kinds:
  - `start_lane_batch`
  - `start_all_lane_batches`
- Planned lane UI-intent kinds:
  - `set_lane_ui`
  - `scan_lane_ui`
  - `select_lane`
  - `set_lane_preset`
- `list_lanes` returns every lane's id, name, mode, folder, recursive flag, feature keys,
  file list/count, claim owner/timestamp, and last error.
- `set_lane` sets lane name/mode/folder/recursive/features without scanning.
- `scan_lane` recursively inventories supported images for one lane and records deterministic
  sorted paths plus count; it must not decode every image or allocate UI textures.
- `scan_all_lanes` scans every configured lane and returns per-lane counts/errors, including
  failed lanes rather than hiding them. The command honors the top-level actor for owned
  claimed lanes and reports other-owner claim conflicts as lane-local errors unless `steal=true`.
- `claim_lane` atomically claims one lane for an actor. A claimed lane can still be viewed, but
  mutation and batch execution by another actor are rejected unless `steal=true`.
- `release_lane` releases a lane only for the owning actor unless `steal=true`.
- `lane_status` returns one lane or all lanes with claim, scan, last error, and latest
  batch state (`batch_status`, `batch_action_id`, `batch_updated_at`, `last_run_id`,
  `last_batch_error`).
- `start_lane_batch` runs selected features over that lane's current inventory using existing
  pipeline semantics and returns a normal run summary plus lane id. Direct `start_lane_batch`
  records `lane_status.batch_action_id` as the command `action_id`, so the status entry joins
  to the normal command receipt.
- `start_all_lane_batches` runs batch-mode lanes with bounded concurrency and returns one receipt
  summarizing per-lane child action ids, statuses, run ids, counts, and errors. Each child
  action id is also written as a normal `start_lane_batch` receipt for independent audit.
- Concurrency default is conservative and configurable; the first implementation must not launch
  unbounded threads for 40,000+ image sessions.
- Failure isolation: one lane scan or batch failure must not abort unrelated lanes; the all-lanes
  receipt reports mixed success.
- Recovery: stranded lane claims and in-progress lane batches must be visible in `lane_status`;
  recovery should prefer explicit operator/model release over silent mutation.
- Backward compatibility: existing `compare` tab vocab remains accepted as an alias during the
  transition; new documentation and UI use `lanes`.
- Research basis for the lanes design:
  - Rayon official docs: data parallelism should be bounded by a thread pool rather than ad-hoc
    unbounded worker creation.
  - Rust filesystem docs: coordination should use atomic operations such as create-new/rename-style
    claims instead of check-then-write races.
  - egui documentation and issue discussions: large scrollable views can be expensive when every row
    is laid out each frame, so lane UI must summarize large folders and render bounded visible state.

### 6.1) Identity gate output (single + batch)
The identity gate embeds an image (ArcFace ONNX), compares it to the reference/negative
sets, and reports face geometry decoded from the same bundled-or-overridden YuNet pass
(no second model run, no external `cv2`). WP-080 makes alignment mandatory.

- `facial identity_gate --image PATH` returns one row; `facial identity_gate_dir --dir DIR`
  gates every top-level image in `DIR` in one call.
- Shared per-image fields: `verdict`, `source` (`real` — YuNet+ArcFace), `reference_similarity`,
  `negative_similarity`, `margin`, `threshold`, `required_margin`, `reference_count`,
  `negative_count`, `face_count`, `face_box` (`{x,y,w,h}` original px of the strongest face),
  `face_frac` (face area / image area — scale-bucket hint), `face_score`,
  `framing` (`close-up` | `three-quarter` | `full-body` | `none`, from `face_frac`),
  `image_w`, `image_h`, `align` (`yunet_112`), `model_sha256`, `model_generation`,
  `embedding_dim`,
  `count_threshold`, `error`.
- `framing` thresholds are config/env driven (`framing_closeup_min` default 0.09,
  `framing_threequarter_min` default 0.03; calibrated on real buckets) and stamped in the
  manifest. `source` distinguishes the real engine path from the heuristic proxy plugins
  (deepface detect/analyze, facet, ofiq, ediffiqa, imagededup emit `source: "proxy"`).
- `verdict` vocab: `match` | `no_match` | `unsure` | `no_reference`, plus
  `no_face` (detector found no valid face; no embedding is produced) and `error`
  (decode/inference failed; in batch this is isolated to the one row, never aborts the run).
- `face_count` counts faces at/above `identity_count_threshold` (collage signal); the
  bounding boxes are de-duplicated by greedy IoU NMS (0.3) so overlapping anchors of one
  face are not double-counted. Decode matches OpenCV `FaceDetectorYN`.
- Curation metadata columns (WP-019 wave 1, on every gate row): `face_crop_sharpness`
  (laplacian variance over the face box; `source: real` geometry), `yaw_estimate`
  (`frontal|quarter|profile` from 5-point landmark geometry, plus `yaw_ratio`; buckets
  only), `hair_color` + `hair_confidence` (`hair_source: "proxy"` — HSV strip heuristic,
  triage-only).
- Wave 2 (WP-021, SHIPPED): when the PIPNet 98-pt landmark engine is provisioned
  (`landmark_model_path` / `FACIAL_LANDMARK_MODEL` / conventional
  `product/models/pipnet_r18_wflw_98.onnx`; lazy-loaded at first gate), every gate row
  adds `eyes_open` (`open|closed`, `source: real`), raw `ear_left`/`ear_right`
  (simplified WFLW EAR; `ear_method`/`ear_open_min` stamped so consumers can
  re-bucket), and `landmark_conf_min` (cls-map localization confidence). The decode is
  graph-external Rust (1.2x crop, ImageNet norm, argmax+offset+reverse-neighbor merge
  from the vendored WFLW meanface). **Occlusion is deliberately NOT emitted**: the
  cls-confidence proxy failed its validation gate (conf_min 0.565-0.580 across clean,
  black-eye-band, and mouth-band manipulations — no separation — while EAR separated
  0.39 clean vs 0.25-0.27 eye-banded); per the spike contract the flag is withheld,
  and honest occlusion requires a segmentation model (future packet).
  `identity_status` reports the landmark engine block.
- Detector provisioning (WP-020, hardened by WP-080): YuNet 2023mar (float, MIT) is
  compiled into the binary as the default detector. Blank configuration uses bundled
  YuNet; a configured override must load and self-check or the generation is rejected.
  Every detector load self-checks the exact 12-output 2023mar layout
  on a blank frame before use. `identity_status` reports `detector_origin` +
  `detector_sha256`, runtime, manifest, generation, and embedding dimension; the model
  registry holds an actuated `yunet-detector` record.
  Only the ArcFace embedder remains operator-provisioned.
- **Batch artifacts** (written to `<copy_output_folder>/runs/<run_id>/`, else the gated
  dir's `.facial/runs/<run_id>/`):
  - `identity_gate.csv` — header: `path,verdict,source,reference_similarity,negative_similarity,margin,face_count,face_box_x,face_box_y,face_box_w,face_box_h,face_frac,face_score,framing,face_crop_sharpness,yaw_estimate,yaw_ratio,hair_color,hair_confidence,eyes_open,ear_left,ear_right,landmark_conf_min,image_w,image_h,align,error`
  - `manifest.json` (`schema_version: 2`) — run metadata, `summary` (per-verdict counts),
    stamped `count_threshold`, `nms_threshold`, `model_sha256`, and the full per-image rows.
  - The receipt carries `run_id`, `run_dir`, `csv_path`, `manifest_path`, and `summary`.
- Batch output is deterministic: inputs are sorted, NMS ties break by anchor index, so two
  runs over the same directory produce a byte-identical CSV.

## 7) Visual debugger behavior
- Must show chronological events with timestamps and source tags.
- Must show failed feature messages immediately after pipeline errors.
- Must expose run summary links and artifact locations.
- Must preserve recent event context for replay and model recovery.

## 7.1) GUI inspector
A built-in, self-contained GUI inspector renders every tab **headlessly** (egui computes
widget rects on the CPU; no window opens) for layout review and visual-regression checks.

- Command: `facial-cli ui-inspect [--out DIR] [--tab VOCAB ...]` (no flags = all 9 tabs).
- Per tab under `<workspace_root>/.facial/ui-snapshots/<timestamp>/`:
  - `<tab>.png` — directly viewable raster produced in-process by pure-Rust `resvg`.
  - `<tab>.svg` — labelled vector wireframe of panels/buttons/fields.
  - `<tab>.layout.json` — `screen` size + `texts`/`rects` with `x,y,w,h` and a `clipped`
    flag (geometry cropped by a ScrollArea/TextEdit clip — designed cropping vs real
    overflow) for machine review. Right/center-aligned galleys are normalized to
    top-left geometry.
  - Compare uses canonical `compare.svg` / `compare.layout.json`; `--tab lanes` may remain
    accepted temporarily as a compatibility alias but must not rename the operator-facing
    Compare tool.
  - `index.html` + `index.json`, with PNG, SVG, and layout links.
- Layout settles over 3 passes per tab (ScrollArea content memory needs the extra frame).
- When Compare mode is captured, the in-app folder browser is additionally force-opened and
  captured as `compare_dialog.svg/.layout.json` using 10 passes, so any window auto-size
  feedback loop shows up as pass-over-pass growth.
- Deterministic: an unchanged GUI yields a byte-identical `layout.json` (the
  `compare_dialog` capture lists real drive letters/folders, so it is deterministic per
  machine, not cross-machine).
- Uses egui/eframe for layout and pure-Rust `resvg` for rasterization; no browser,
  ImageMagick, desktop automation, or external converter is required.
- The inspector opens its media metadata database under the snapshot directory, not the
  configured workspace database. It can therefore run beside a live GUI without a false
  lock banner, without mutating operator metadata, and without weakening the visible
  configured-path fixtures.
- The live app and the inspector share `ui::FacialApp::render_ui`, so new widgets are
  captured automatically. Per the GUI inspection contract (CODEX 7.1), run it when GUI
  items are added/moved and as part of testing GUI changes.
- Exact live-state inspection is receipt-backed and background-safe: `facial.exe
  --background` starts without requesting activation, UI intents navigate without input
  injection, and `facial-cli ui_snapshot [--out FILE.png]` captures the live framebuffer.
  When native video is active, its diagnosed region is preserved as a sidecar: use a
  LibVLC snapshot when available, otherwise the exact visible framebuffer crop. Models must never raise or focus the
  app to inspect it; missing background coverage is a tooling defect to implement first.

## 8) Data policy and safety
- Copy mode default:
  - source files are not mutated.
  - images are copied into `<copy_output_folder>/images`.
  - processing writes into `<copy_output_folder>/runs`.
- In-place mode:
  - explicit opt-in only,
  - shown in status and run parameters.
  - source image paths are used directly.
  - processing writes into `<source_parent>/.facial/runs`.
- On ingest/import:
  - validate path set,
  - normalize directory/image list,
  - drop unsupported extensions.

## 9) Error behavior and recovery
- If feature key is invalid:
  - emit failure event,
  - show reason in run summary,
  - continue remaining features where possible.
- If no valid images:
  - emit `No images available` failure and refuse run start.
- If pipeline fails:
  - stop current run,
  - preserve partial outputs,
  - require explicit rerun after correction.
- If plugin manifest missing:
  - surface missing-manifest failure and include manifest discovery paths.

## 10) Artifact contract
- Worktree path:
  - `worktrees/<slug>/<timestamp_id>/`
- Copy-mode imported images:
  - `<copy_output_folder>/images/<image>`
- Copy-mode run path:
  - `<copy_output_folder>/runs/<run_id>/<plugin_id>/<feature_id>/<artifact>.json`
- In-place run path:
  - `<source_parent>/.facial/runs/<run_id>/<plugin_id>/<feature_id>/<artifact>.json`
- Per-run summary:
  - `<run_path>/results.json`
- Event log:
  - `<workspace_root>/.facial/data/events.jsonl`
- API root:
  - `<workspace_root>/.facial/data/api`

## 11) Extensibility
Each source-app domain remains an integration module and manifest:
- `metadata.json` defines features
- Rust module implements feature execution and artifacts

When adding a new feature:
- add manifest feature entry,
- add UI discoverability via `run_feature`,
- add deterministic schema fields in Rust output,
- add governance notes in `existing_app_audit.md`.

## 12) Out-of-scope
- direct model re-training (facial stops at the training-ready dataset + manifest;
  launching/monitoring kohya or any trainer belongs to the training host),
- GPU/process fleet management (ComfyUI lane registries, VRAM ownership, PID
  authorization belong to the orchestration repo, not this app),
- external API serving layer,
- non-debug model evaluation automation outside the local GUI pipeline.

## 13) Minimal acceptance criteria
- all five source-app feature groups are discoverable in UI
- copy and in-place mode are both observable
- no external windows/focus grabs are initiated by UI actions
- each selected feature produces JSON artifacts in run paths
- manual panel is populated and usable by first-time model/operators
- artifact paths and payload fields match the contracts in section 3

## 14) Feature contracts from field feedback (recorded + SHIPPED 2026-06-11)
Adopted from field-model feedback (second field session; see
`governance/backlog_field_feedback.md` reconciliation). Status: **14.1-14.4 wave 1 and
14.5 are implemented and runtime-validated** (WP-016..WP-020 packets carry the
evidence); 14.4 wave 2 remains research-gated. The contracts below are the live
behavior; sections 6.1/6.2 carry the integrated reference.

### 14.1 Review queue with persisted decisions + dataset lineage (WP-016)
- Every reviewable image gets a stable ID (content hash based, not positional).
- A review session is initialized from a gate run, a pipeline run, or a folder; state
  lives in a per-session machine-readable store (JSONL ledger + manifest), not chat.
- Programmatic verbs (headless command/receipt kinds): init session, claim a shard
  (parallel agents review disjoint slices), decide `accept|reject|hold` with reason,
  status/progress, export.
- Review montages are served as artifacts with stable per-tile IDs mapped to image IDs
  (no positional inference).
- Lineage: the session ledger records every stage transition
  (source -> candidates -> decided -> deduped -> exported dataset) with counts, reasons,
  and exact invocations, queryable by a no-context agent.
- Export tail: reviewed set -> deduped -> kohya-ready folder tree + manifest
  (composes the STUB-C dataset builder; facial stops at the dataset per section 12).
- GUI: a Review surface is a later slice over the same store; headless-first.

### 14.2 Anchor comparison + render-eval report (WP-017)
- Anchor set (identity_reference_dir) becomes a first-class view: anchor-paired montage
  artifact for any candidate set; GUI Compare mode gains a pinned anchor strip.
- Batch render-eval: score a folder of generated renders vs anchors, grouped by a
  config key parsed from filename/subfolder, emit per-group mean/min/max + explicit
  failure taxonomy (`no_face`/`error` are never counted as passes) (STUB-J).
- Threshold calibration: anchor pairwise self-consistency + negative-set distribution
  -> recommended gate threshold, reported not silently applied (STUB-I).

### 14.3 Embedding-based near-dup grouping (WP-018)
- `deepface:identity_dedup`-class feature: ArcFace cosine clustering so "same look,
  different crop/filter" collapses while pose/expression variety survives (STUB-B).
- Cluster IDs surface in the review-queue manifest so review groups near-dups up front
  ("these N are the same moment — pick one").

### 14.4 Per-image curation metadata, wave 1 + landmark spike (WP-019)
- Wave 1 (current 5-point landmarks suffice): face-crop sharpness (STUB-E),
  coarse yaw from landmark geometry (STUB-G), hair-color heuristic flag (HSV over the
  above-face region; labeled `source: proxy`).
- Wave 2 (research gate, do NOT build on 5-point data): eyes-open (EAR needs >=6 pts/eye)
  and occlusion detection require a landmark-model upgrade; research spike decides the
  model + tract compatibility before any contract is written.

### 14.5 Bundled default face detector, swappable (WP-020 — SHIPPED)
- YuNet 2023mar (float, MIT; license vendored at `product/assets/models/YuNet-LICENSE.txt`,
  research basis in `governance/research_bundled_detector.md`) is embedded in the binary
  (`include_bytes`, ~232 KB) as the default detector: face detection works out of the box
  with `source: real`.
- The detector remains swappable through explicit `identity_provision`. WP-080
  supersedes the historical fallback: a failing explicit override rejects the
  generation, and startup accepts only the pinned manifest. `identity_status` and the
  actuated `yunet-detector` registry record carry origin + sha256.
- Startup self-check: every detector load must execute a blank frame and expose the
  12-output 2023mar layout, or the load is rejected — wrong exports can never silently
  produce wrong geometry.
- Scope note vs the original ask: bundling covers the DETECTOR (the operator ask). The
  ArcFace embedder (~166 MB) stays operator-provisioned; the full identity gate (verdicts)
  therefore still requires the embedder. A zero-provisioning gate would require bundling
  or auto-pulling the embedder (STUB-Q) — explicitly out of this packet.

## 15) Media browser front surface — redo contract (WP-042..WP-049, 2026-08-06)

Operator directive: the first media-browser pass (WP-033..WP-041) was produced by a
low-reasoning, non-multimodal model and is assumed failed; multimodal baseline
inspection confirmed the core asks were not delivered (no thumbnails anywhere,
compare-lane vocabulary leaking into the front surface, placeholder controller and
remap surfaces, token-overlap "semantic" search, per-tab overlap/clipping defects).
The redo re-founds the front surface on eight packets:

- **WP-042/WP-078/WP-079** media metadata database: embedded SurrealDB store at `<workspace_root>/.facial/media/surrealdb`
  (notes, tags, the original seven-color single-label schema, favorites, settings), no historical JSON/REDB discovery
  or import, workspace-relative keys, and headless `media_meta_*`, `media_db_status`, and `media_fav_*`
  receipt commands so models drive and diagnose metadata without the GUI. WP-061 supersedes only
  that original fixed-seven/single-label schema with the dynamic multi-label contract.
- **WP-043** thumbnail engine: off-thread decode workers, sharded disk cache under
  `.facial/media/thumbs/`, RAM/texture LRUs with eviction, Exif orientation, error-tile
  memoization, bounded per-frame texture uploads.
- **WP-044** book-style explorer rebuild: dedicated `media_explorer.rs` surface — two
  canonical panels (**Library panel** left, **Viewer panel** right) with a draggable gutter, full-window grid
  mode, folder strip pinned at the top of the grid scroll (scrolls away), chrome-hide
  shortcut, minimalist single-row toolbar, clickable favorites overlay, empty-state
  Browse affordance. Compare-lane file-op plumbing is reused through an adapter;
  Compare tab itself is untouched.
- **WP-045** Explorer action parity: cut/move, rename (F2, collision-safe), new folder,
  refresh (F5), sort; one unified themed context menu on every media surface, including
  color-label and favorite actions. Windows reserved-name validation.
- **WP-046** input layer: action-mapped keyboard + full controller navigation (d-pad
  grid moves, stick scroll, folder up/down and sibling jumps, R3 favorites default,
  zoom triggers), real rebind-by-capture UI with persisted bindings and conflict
  detection, repaint liveness only while a pad is connected (WP-010 idle guarantee kept).
- **WP-047** search v2: fzf-style fuzzy scorer, keyboard-navigable autocomplete
  dropdown, tag/label/kind filter chips, and real vector-semantic search — CLIP ONNX
  image+text encoders (operator-provisioned under `product/models/`, tract runtime)
  feeding a SurrealDB embedding table with cosine ranking; graceful labeled fallback to the
  local metadata scorer when models are absent; headless `media_index_build` /
  `media_search` receipts.
- **WP-048** app-wide visual overhaul to the operator's brutalist design language
  (refined 2026-08-06): flat white paper with a deterministic rough-grain texture,
  near-black ink at high contrast, thin SOLID BLACK 1px rules for panels/tabs/windows,
  sharp corners everywhere (rounding 0), no cards (structure from rules + whitespace),
  monochrome controls (black primary buttons, black active-tab underline) with
  vermilion demoted to functional signals only, Space Grotesk display headings +
  Inter body + IBM Plex Mono data faces (vendored, OFL). Ink mode inverts the same
  structure. Every baseline defect enumerated in the packet (tab-row collisions,
  Options/Identity field overlaps, Manual sidebar overflow, Compare duplicate action
  row + on-screen duplicate widget-ID warnings) is repaired with no functional
  redesign of legacy tabs.
- **WP-049** documentation + model-surface sync: Manual media chapter rewrite,
  reference CLI/intents, spec/topology/taskboard consistency, final visual + packaging
  validation sweep.

Acceptance for the front surface as a whole: an operator can browse a 5k-image folder
as a book (or full-window wall) with live thumbnails, drive everything from the
attached game controller alone, search by name/fuzzy/tags/notes/semantic, and a
no-context model can operate every new feature headlessly from the Manual.

### WP-050 operator presentation and scale correction (2026-08-09)

- Media remains the launch/front tab and fresh state defaults to recursive **All**
  media, 500-point thumbnails, and hidden filenames with a persisted **Names** toggle.
- The folder strip remains at the top of the scrolling **Library panel**. Its divider and
  the center book divider paint only short minimal handles while retaining practical
  drag hit targets.
- Ctrl+F replaces the former default favorites binding and toggles native borderless
  fullscreen with only the Library and Viewer panels visible; Ctrl+B opens Favorites and Escape
  always restores the normal window.
- Settings is a large, centered, resizable, vertically scrollable in-app window.
- Recursive scans publish bounded batches before final sorting; display-index work is
  cached by relevant state generations; each frame clones/requests only visible and
  overscan paths; thumbnail workers discard stale viewport generations.
- Scrollbars use a large 24-point floating grab region and a minimum 64-point handle.
  They are fully hidden at rest and appear/disappear on hover/interaction with a short
  animation, preserving both accessibility and the minimal visual surface.
- Thumbnail images and the full **Viewer panel** have no black frame. Tags and notes
  have no border and use a slightly darker recessed fill as their input affordance.
- The headless inspector must cover filename-on, settings-popup, fullscreen-book, and
  hovered-scrollbar states in addition to the existing Media presets.

### WP-051 couch-distance controller folder navigator (2026-08-09)

- Preserve the compact folder strip and its desktop interaction density.
- The compact strip and both in-app folder browsers expose assigned filesystem roots;
  Windows roots come from `GetLogicalDrives` rather than probing every letter.
- A visible **Folders** toolbar button, Ctrl+G, and the remappable controller
  Select/Back action open a large centered in-app folder navigator; no external
  Explorer window is launched.
- The window uses a stable 1800×1360 preferred size clamped to the current viewport;
  content must not cause it to grow between frames. Its non-interactive frosted veil
  slightly softens the Media surface underneath without hiding browsing context.
- Folder names and icons use 52-point text in 112-point rows.
  Controller focus uses a whole-row fill plus a vermilion marker and is always scrolled
  into view.
- Assigned disks use a fixed horizontal controller-focus rail above the virtual folder
  rows, so many drive letters never displace the current folder's children. Left/Right
  traverses the rail and Down returns directly to the first folder row.
- D-pad and left stick navigate, A/Right enters, B/Left moves to the parent (focusing
  the current drive instead of closing at a filesystem root), and Select/Back or Escape closes. Input is trapped by the
  navigator while open so hidden thumbnail actions cannot fire.
- Select/Back migrates only from the exact legacy Open-location default; custom
  bindings are preserved and Open file location remains keyboard/remap accessible.
- Facial must not steal Steam's Guide+Start/Menu Alt+Tab chord: Start/Menu is reserved
  outside the remappable table for Facial's built-in Alt+Tab fallback, the exact legacy
  Start->Settings default migrates away, controller actions are suppressed while Guide
  is held, and background Facial windows ignore controller input. Before switching,
  Facial releases simulated pointer buttons and disables pointer mode. Settings remains
  clickable, Ctrl+P accessible, and remappable.
- Child-folder enumeration reuses the cache and the large list virtualizes visible rows.
  Existing scan IDs reject stale results during rapid controller navigation.
- The receipt-backed `media_folder_navigate --action ACTION` UI-intent exposes
  open/close/toggle/move/page/home/end/enter/parent/refresh transitions to models and
  invokes the same navigator state changes without fragile foreground input injection.
- Inspector coverage includes normal, long-list, deep-path, empty-folder, and
  fullscreen navigator states.

### WP-052 video thumbnails and embedded playback (2026-08-09)

- Visible and overscan video paths enter the existing generation-cancelled thumbnail
  queue, but one dedicated video worker runs FFmpeg so video extraction can never
  consume image decoder workers. Extracted frames use the same sharded 256/512 JPEG
  cache; each attempt is capped at five seconds and failures are memoized.
- Resolve FFmpeg from `FACIAL_FFMPEG` or PATH. Absence/failure retains a film-strip
  fallback without blocking folder scans, selection, or scrolling.
- The **Viewer panel** loads LibVLC only after Play/Enter/controller A on the selected
  video. It embeds a native VLC surface and exposes large couch-readable play/pause,
  timeline scrub, volume, audio-track, and subtitle-track controls.
- Resolve VLC from `FACIAL_VLC_DIR`, a portable `vlc` folder beside Facial, standard
  Windows Program Files locations, or PATH. VLC absence is a local playback error and
  does not weaken media browsing or video thumbnails.
- **Open in VLC** explicitly launches VLC; **Choose app…** explicitly opens the Windows
  app selector. No external player or selector launches during scanning, selection,
  thumbnail generation, automated inspection, or model diagnostics.
- Native video is hidden behind in-app overlays and stopped when leaving Media or
  selecting another item so it cannot cover controls or leak audio into another view.
- `media_video_control --action ACTION [--value N] [--out FILE.png]` provides receipt-backed
  status/play/pause/stop/seek/volume/audio-track/subtitle-track control for no-context
  models; applied status/control receipts return structured live player and track state.
- The `capture_frame` action exports the current native LibVLC frame to a PNG and returns
  its resolved path/existence in the applied receipt. Together with the deterministic
  `media_video` inspector preset, this makes both the egui controls and otherwise
  uncapturable native video surface inspectable without desktop automation.
- `FACIAL_TEST_SILENT=1` adds LibVLC `--no-audio` for automated diagnostics; routine
  scan, thumbnail, and inspector tests never start playback.

### WP-053 playback, navigation, search scope, and unified settings (2026-08-09)

- Embedded video looping defaults on and is persisted in Media settings. The Playback
  category can toggle it; changing an active video recreates its in-app player at the
  current timestamp so the preference applies immediately.
- Controller video defaults preserve grid navigation: A/Enter plays or pauses, the right
  stick seeks left/right and changes volume up/down. The responsive Controls grid exposes
  every keyboard/controller binding and supports persisted remapping.
- The former Options tab is absorbed by one header-adjacent Settings surface with Media,
  Playback, Controls, and App categories. Ctrl+F is called **Fullscreen** everywhere.
- Media Refresh/F5 rescans only the selected folder using its media-kind dropdown and Tree
  setting. Search ranks only that selected scan; it never silently searches the whole PC.
  Header Global Refresh remains the separate reload of models, worktrees, features, manual,
  and retryable thumbnail failures.
- The folder navigator shows mapped network drives and accepts direct UNC input such as
  `\\server\share` in-app. It validates the target and reports unavailable shares without
  opening Explorer or creating a network mapping.
- Media context menus copy absolute file paths and portable paths. Portable means
  workspace-relative when possible and otherwise relative to the selected media root.
- `media_video_control --action loop --value 0|1` exposes the same persisted loop setting
  for no-context models.

### WP-055 NAS media responsiveness and Settings stability (2026-08-09)

- Recursive media discovery minimizes NAS round trips by using directory-entry metadata,
  preserving exact traversal semantics, publishing a small first batch, and sending
  efficient bounded follow-up batches that stale scan IDs can cancel.
- The embedded SurrealDB store retains a generation-tagged last-good media inventory. The UI
  can present that inventory immediately while a background reconciliation runs; an
  incomplete, cancelled, or unavailable-root scan never commits deletions and instead
  leaves the inventory visibly stale/offline.
- Safely proven mapped-drive and UNC aliases for the same configured root share a stable
  media-root/cache identity. Unrelated shares must never be merged by hostname, IP, or
  path-string heuristics alone.
- When a proven UNC identity replaces the former lexical drive-letter key, the existing
  last-good inventory manifest is promoted atomically to the proven key without copying
  its item rows; upgrade must not turn that cache transition into an empty cold start.
- The hot Media draw path performs no synchronous filesystem existence, metadata, or
  directory-enumeration calls. Selected-root validity and child folders are cached in
  background state, and long child-folder lists render only visible rows.
- Active video interaction repaints at 30-60 FPS and updates visible command state
  immediately; LibVLC state reconciliation is bounded and idle/paused polling remains
  low-frequency. Any remote-file caching is bounded/configurable and selected from
  measured start/seek behavior rather than a guessed constant.
- Settings uses one stable viewport-clamped outer rectangle independent of category
  content, with fixed title/footer controls and one explicit inner scroll region. The
  Close control remains visible across categories, font scales, and supported viewport
  sizes.
- Settings reuses the folder navigator's translucent softened-background veil. Clicking
  the veil or pressing Escape closes Settings, consumes the interaction before hidden
  Media controls receive it, and flushes the existing live auto-save path. There is no
  generic Apply/Save prompt or transactional Settings redesign.
- Structured diagnostics expose scan first-batch/total timing, errors, inventory state,
  filesystem stalls, thumbnail work, player polling, and input-to-command latency. The
  visual inspector covers long settling, category-switch sequences, constrained
  viewports, high font scale, backdrop close, and click-through prevention.

### WP-056 media query, sort, and stat responsiveness (2026-08-09)

- The Media UI performs no complete-collection search preparation, relevance ranking,
  final sorting, stat traversal, or cached child-folder preparation during a render
  frame.
- Normalized search rows are immutable per inventory generation. Query work is
  debounced, coalesced, cancellable, and computed off-thread; results publish atomically
  only when root identity, inventory generation, and query ID still match.
- Final sort and Size/Modified metadata work is off-thread, bounded, cancellable, and
  failure-aware. Unknown metadata is not presented or persisted as a valid zero value.
- Cached child-folder display entries are shared immutably and only the visible range is
  allocated and laid out during paint.
- Structured diagnostics expose query/index/sort/stat duration, queue depth,
  cancellations, stale-result drops, and UI-frame stalls.

### WP-057 remote media I/O arbitration and playback priority (2026-08-09)

- Remote media work uses one root-aware coordinator with bounded classes for visible,
  playback, interactive metadata, prefetch, and bulk reconciliation work.
- Visible requests have reserved capacity. Playback and direct interaction throttle
  prefetch and bulk work with bounded hysteresis while bulk reconciliation continues at
  reduced capacity and resumes normally afterward.
- Remote-root concurrency is independent of logical CPU count and is tuned separately
  from local-root concurrency.
- Mapped-drive/UNC proof is cached once per configured root generation; thumbnail cache
  identity derivation does not repeatedly call mapped-drive resolution and never merges
  unrelated roots.
- Coordinator permits are ownership-bound and return on success, error, cancellation,
  stale generations, and worker shutdown.
- Diagnostics attribute queue wait/depth, active work class, cache hits, filesystem
  latency, player command/poll latency, and UI-frame stalls. VLC caching remains bounded
  and configurable and is changed only from measured start/seek/stall evidence.

### WP-058 Media Settings interaction and immersive viewer correction (2026-08-09)

- The only Settings entry is beside header Global Refresh. Settings remains one in-app
  window with Media, Playback, Controls, and App categories; WP-083 adds Match as the
  fifth processing-policy category and routes People administration to Match -> People.
  The obsolete Media-toolbar Settings toggle is absent.
- Settings captures the unobscured Media viewport before opening and presents it as a
  soft Gaussian-blurred, untinted backdrop. The backdrop never shifts global exposure or
  saturation, never blocks Settings controls, consumes outside clicks, and has a neutral
  usable fallback when capture is unavailable.
- Ctrl+F fullscreen allocates the complete **Viewer panel** to the selected image/video and
  hides tags, notes, favorite/rating-like star, color labels, the Match People row, face
  boxes, names, and face editors. Entering this metadata-free immersive Viewer adds the
  transient Match `immersive_fullscreen` execution inhibitor without changing operator
  pause intent. Normal viewing reduces fixed metadata/control reservations and fits media
  to the maximum intentional area.
- Fullscreen playback controls occupy a transparent bottom strip, appear only while the
  video/control region is hovered, and hide without stopping playback.
- WP-058 color-label definitions use stable IDs plus editable operator-facing names and opaque
  backend `#RRGGBB` values. Existing per-asset label IDs survive rename/recolor. The UI
  shows swatch pickers and names without hex; structured receipts expose all fields.
  WP-061 supersedes the fixed seven-slot/single-assignment limit while preserving those IDs.
- Video tiles retain a play affordance and cached static thumbnail. The exact hardwired-NAS
  matched gate failed (median p95 6,106 us stopped versus 6,955 us inline-playing, +13.9%),
  so tile Play selects the file and routes the single lazy LibVLC player to Viewer. No
  decoder may be hosted in the virtualized Library grid; `play_library` is a rejected
  compatibility intent, and no per-tile decoder pool or hover autoplay is allowed.

### WP-059 installer-root delivery artifact and versioning contract (2026-08-09)

- `installer/` contains exactly one current versioned portable executable and one current
  versioned setup executable: `facial-portable-<version>.exe` and
  `facial-setup-<version>.exe`.
- Every superseded delivery executable is preserved under
  `installer/installer-portable-archive/`; legacy delivery paths are migrated there and
  are not valid steady-state artifact surfaces.
- Each successful packaging run increments the Cargo patch version exactly once and uses
  that same version in Cargo, topology, and both root artifact names. A failure before
  publication restores the prior version authority and leaves the current delivery pair
  untouched.
- Setup offers explicit Desktop and Windows Start-menu/All-apps shortcut choices and a
  checked completion-page action to launch Facial as the installing user. It does not
  claim or attempt unsupported forced placement in the user's Start pinned grid.
- The delivery-layout guard rejects missing, extra, mismatched-version, legacy, transient,
  or out-of-repository executable surfaces.

### WP-060 embedded video visibility and canonical Media panels (2026-08-09)

- Canonical terminology is **Library panel** for the left folder/thumbnail overview and
  **Viewer panel** for the right selected-media/playback/metadata surface. UI copy, code,
  diagnostics, manual, topology, and model/operator handoffs use those exact terms.
- The layout setting is **Library / Viewer split**. Persisted `two_panel` / `full_grid`
  values remain compatible.
- The one lazy LibVLC player visibly renders in Viewer only. Library video tiles remain
  cached/static and their Play affordance selects the file and starts Viewer playback.
- Embedded Windows playback defaults to VLC `wingdi`, which composes into the verified
  child HWND instead of relying on Direct3D overlay behavior that can leave affected
  DPI/driver combinations with audio and a visually blank host. `FACIAL_VLC_VOUT` is a
  validated expert override for accelerated renderers after machine-specific visual proof.
- `media_video_control --action play_library` is retained only as a receipt-backed
  compatibility rejection naming the failed NAS p95 gate; ordinary `play` targets Viewer.
- The native video child binds to the authoritative eframe Win32 parent handle rather
  than a focus-derived active window. Diagnostics expose parent/child handles, requested
  and observed bounds, visibility, and LibVLC HWND attachment.
- Live native-surface proof is required for Viewer placement. The background-safe
  `ui_snapshot` route combines the exact renderer framebuffer with a LibVLC snapshot or
  exact visible-region sidecar at the diagnosed native bounds, so models can prove Viewer
  placement without activating, raising, focusing, or clicking the app. The inspector must
  also prove that disabled Library playback cannot be manufactured through a debug-only route.
- `media_tabs --action set_split --path RATIO` provides a background-safe live route to
  the per-tab Library / Viewer split. Finite values clamp to 0.25–0.80; receipts expose
  requested and applied ratios and assert no native-fullscreen change. Native child bounds
  are verified from a later video-status receipt and `ui_snapshot`, after rendering applies
  the new geometry.

### WP-061 dynamic multi-label catalog and assignments (2026-08-09)

- A label definition has an immutable stable ID, unique case-insensitive operator name,
  unique canonical opaque `#RRGGBB` color, and stable order. Catalog size is dynamic;
  create, rename, recolor, and confirmed remove are supported.
- Existing red/orange/yellow/green/blue/purple/gray IDs migrate intact. Per-file values
  migrate from one legacy ID to an ordered, deduplicated list of zero or more IDs.
- The Viewer label manager creates a label, adds existing labels, and removes assigned
  labels through one dropdown. Settings → Media lists the complete catalog with CRUD and
  usage counts; deleting an in-use label requires explicit confirmation and atomically
  removes its assignments.
- Library thumbnails show bounded top-right color badges plus `+N` overflow. Favorite and
  playback affordances occupy separate lanes and never overlap label badges.
- Render frames use in-memory path-to-small-vector and ID-to-definition maps only. No
  label database or filesystem work occurs while painting visible tiles.
- Current `label:` search resolves dynamic names or stable IDs and tests membership.
  This compatibility change is not the broader search overhaul.
- Live intent/receipt commands provide catalog and assignment operations while the GUI
  owns the live embedded store handle.

### WP-062 compact Controls and couch-fullscreen Settings (2026-08-09)

- Normal Controls uses one centered, width-capped mapping table rather than inheriting
  the Media panel split or stretching across the complete Settings width.
- Action, Keyboard, and Controller headings remain explicit. Every mapping cell contains
  its binding or the word **Unassigned**; workflow groups and controller status/guidance
  remain visible.
- Narrow layouts use labeled stacked binding rows rather than clipping the Controller
  column.
- Settings offers a transient couch-fullscreen mode with a viewport-inset fixed surface,
  local 28–32 point typography, and 44–52 point hit targets. It does not mutate the
  persisted global font preference.
- Normal and couch modes use separate stable window identities and retain one content
  ScrollArea plus fixed header/footer allocation. Category content cannot grow the outer
  Settings bounds.
- Exiting couch mode restores the exact prior app fullscreen state. The first Escape
  leaves couch mode while keeping Settings open; normal Settings Escape then closes.

### WP-063 true GUI/CLI split, transactional folder navigation, Media tabs, and regression recovery (2026-08-10)

- The installed and portable `facial.exe` uses PE subsystem `WINDOWS_GUI` and starts the
  egui application without a console allocation or batch-file intermediary. Terminal,
  automation, inspection, and probe commands run through console-subsystem
  `facial-cli.exe`; both binaries call the same Rust library command implementation.
- Installer shortcuts and completion launch target `facial.exe` directly. The installed
  GUI derives writable configuration and its default workspace below
  `%LOCALAPPDATA%\Facial` internally; explicit environment overrides remain supported.
- Media hierarchy is **Media → persistent folder tabs → Library panel + Viewer panel**.
  Tabs share the media database, thumbnail/CLIP caches, and single LibVLC player but
  preserve independent folder, selection set, cursor, query/filter, sort, thumbnail
  layout, Library scroll, and staged folder-navigator state. The versioned tab document
  is written before any visible tab mutation; corrupt/duplicate state falls back safely
  while preserving the complete rejected raw value under `media_tabs_v1_rejected` for
  recovery. If the recovery write fails, the primary value remains untouched and tab
  persistence is blocked for that session rather than overwriting the only recoverable
  record.
- Tab commands cover list/select/open/close; keyboard access is Ctrl+T, Ctrl+Tab,
  Ctrl+Shift+Tab, and Ctrl+W. Opening a folder in a new tab preserves the old tab and
  selects the exact requested path. Activating a recently used large-folder tab restores
  a bounded last-good runtime inventory before background reconciliation.
- The Folders window uses the same captured, downsampled Gaussian backdrop lifecycle,
  neutral fallback, outside-click dismissal, and viewport clamping as Settings. Browse,
  Parent, drive selection, and Go mutate only the staged path. Only **Open folder**
  commits and scans the current tab; **Open in new tab** creates/selects another tab.
- Controller acquisition is Steam-independent: a Windows joystick route acquires
  supported HID/DirectInput-compatible pads directly before WGI initialization, while
  gilrs/WGI remains available for controllers absent from that direct route.
  Start/Menu performs one balanced Alt+Tab on its focused rising edge, releases pointer
  state, and cannot repeat while held. `facial-cli controller-probe` exposes both routes.
- Headless `ui-inspect` disables both acquisition routes before the first render so a
  connected controller cannot navigate the fixture or synthesize application switching.
- Playback has one reachable owner, `viewer`. Library tile Play selects the file and routes
  it to Viewer; `play_library` rejects with the measured NAS-gate reason and acquires no
  playback lease. Playback work throttles lower-priority thumbnail/scan work, and an
  exact requested video remains pending for ten seconds during ordinary display
  publication or for a bounded maximum of 120 seconds while its same large-folder scan
  is still reconciling. Terminal publication relocates the exact canonical file and
  restores the ordinary ten-second cutoff. External open hands the exact UTF-16 path to
  the Windows registered application instead of spawning an assumed `vlc.exe` binary.
- LibVLC's one-time plugin/instance initialization is warmed on a bounded background
  startup worker while normal service/model startup runs; explicit Play never performs
  that warm-up on the UI thread.
- Verification includes native visible child-surface bounds and advancing Viewer playback
  on the operator's exact available media, zero-lease `play_library` rejection, constrained
  folder-modal screenshots, full `ui-inspect`, complete
  Rust tests, package subsystem assertions, and the canonical installer layout guard,
  which independently extracts both binaries from the compiled setup and rejects shell
  wrapper shortcut targets.

### WP-064..WP-071 operator field-report correction (2026-08-12)

Corrections raised from operator testing of the WP-063 build. Each item below
supersedes the corresponding statement in the WP-050..WP-063 sections.

- **Folder-navigator command window (WP-064).** The navigator is logically active
  from the moment it is requested, including the pre-open backdrop-capture window
  during which its visible flag is deliberately false. Commands arriving in that
  window are accepted and settle the capture rather than being rejected with
  "folder navigator is closed". Every terminal outcome of `Open in new tab`,
  including a persistence failure or the 256-tab refusal, closes the navigator and
  states the reason. A backdrop request never overlaps a receipt-backed model
  capture, and a modal capture can no longer consume a model snapshot reply.
- **Tab restore (WP-064).** A tab's runtime inventory is cached whenever it has
  rows, no longer requiring a committed inventory generation, so a folder whose
  scan was interrupted or contained one unreadable subdirectory still restores.
  Activation republishes the tab's last display order in the activation frame; the
  authoritative order still recomputes and replaces it. A cache-hit activation does
  not launch the recursive directory walk in its apply frame: it returns structured
  restore proof, then starts mandatory reconciliation after a bounded 750 ms quiet
  window. A superseding tab/folder/refresh action cancels that pending reconciliation.
- **Video surface placement (WP-065).** The native child is clipped to the panel
  that owns it and hidden when that intersection is empty. Under the WP-058 measured
  fallback the reachable owner is Viewer; Library tiles are static and cannot create a
  native-child claim. `hide` is authoritative
  against live window visibility, clears the cached bounds, and invalidates the
  vacated parent rectangle. The Viewer yields the child to the Library only when
  the Library tile actually rendered in that frame. A folder change makes an
  explicit decision about active playback: media outside the incoming folder is
  stopped and released. Placement is traced (`vlc.show_at`, `vlc.clip`,
  `vlc.hide`, `vlc.stop`, `ui.folder_change.stop_playback`).
- **Single-writer video surface (WP-065).** Draw sites do not touch the native
  child. Each records a placement claim while painting, and one reconciler at the
  end of the frame applies exactly one decision: show at the claimed clipped
  bounds, or hide when no site claimed it. Viewer is the only reachable product
  claimant; retained Library arbitration is defensive compatibility code. Two draw
  sites can no longer move the same window within a frame, which
  is the mechanism behind a stranded or smeared previous frame. The invariant is
  enforced by a source-level guard, because without LibVLC loaded there is no
  child window to place and a headless behavioural test cannot reach the call.
- **Surface-first playback start (WP-065).** A Play command records a pending
  Viewer owner and remains `preparing_surface`, `playing=false` until
  painting supplies current visible clipped geometry. The native child is placed
  at that geometry before `libvlc_media_player_play` is invoked. A decoder therefore
  never starts against the hidden bootstrap 16x16 child or stale bounds from the
  other panel. `play_library` is rejected before a decoder or playback lease starts.
- **Live split proof (WP-065).** A model may set the Library / Viewer split through the
  receipt-backed `set_split` Media-tab action without focusing, raising, resizing, or
  full-screening the native window. Per-tab receipts expose view mode and split ratio;
  subsequent video status and `ui_snapshot` prove the Viewer child remains clipped to the
  rendered panel at both narrow and wide split boundaries.
- **Shell dialog ownership (WP-065).** The Windows "Open with" chooser is owned by
  the eframe parent handle, re-validated with `IsWindow`, rather than
  `GetActiveWindow()` — which returns the calling thread's active window and is
  null whenever no window of that thread is active, leaving the modal ownerless.
- **Search results are activatable (WP-066).** A file suggestion carries its
  canonical path, source index, and index generation, because a file name is not
  unique across a recursive inventory. Activation resolves within the producing
  generation, falls back to an exact-path relocation, and reports an explicit
  unavailable state rather than opening a different file. Plain activation selects
  and reveals in the current tab; Ctrl-activation opens a new tab rooted at the
  file's folder with that file selected.
- **Search scope and subtractive filters (WP-066).** A per-tab folder-only scope
  filters the loaded inventory by direct-child membership and never triggers a
  rescan, so the recursive inventory is retained. The chip grammar gains a leading
  `!` or `-` negation marker across `tag:`, `label:`, `kind:`, `note:`, the new
  `fav:` term, and bare words; quoted terms remain literal so hyphen-leading
  filenames are unaffected. All terms AND together, with subtraction applied after
  additive selection. Every recognized additive or subtractive filter is rendered
  as the exact token the operator typed, including its negation marker, with an
  explicit remove control. Contradictory favorite requirements produce an empty
  result instead of using last-token-wins. Grouping and OR remain out of scope.
- **Favorites and labels as a collection tab (WP-067).** The tab record carries a
  kind discriminant (`folder` default, `collection`) plus a sub-view and a stable
  label ID. A collection tab renders through the same Library/Viewer viewport but
  builds rows from the in-memory metadata cache, never the filesystem, and
  publishes rows and a display order without starting a scan. Sub-views are
  favorite videos, favorite images, and the created color labels. Label CRUD
  remains solely in Settings. Records written before the discriminant existed load
  as folder tabs. A collection row can outlive its file, so the collection
  toolbar offers an explicit removal of the selected rows' membership — unstar on
  the favourite sub-views, label removal on the label sub-view. It performs no
  filesystem access and never touches the file, so it works while the share
  holding the media is offline, and the tab republishes in the same frame.
- **Per-tab ordering (WP-068).** Sort keys are Name, Modified, Size, and Created,
  each ascending or descending, held per tab. Creation time comes from the same
  single metadata call that yields size and modified time; values the volume does
  not record sort last in both directions. A stat completion carries a unique
  request generation so a cancelled-then-restarted identical sort cannot accept an
  old worker (ABA). A sort is settled only when the current stat sidecar is complete,
  no matching sweep is active, and the displayed key uses the current stat generation.
  Receipts expose that state plus the unavailable-creation-time count, and the UI
  keeps current rows usable under a visible ordering notice while it converges. An
  unknown/newer persisted sort token falls back to Name without rejecting the tab
  document.
- **Thumbnail-first load order (WP-069).** Every scan batch publishes an
  immediately renderable display order regardless of active query or sort key, and
  a published order is never blanked while a cached inventory reconciles. The
  canonical key for a visible tile is cached rather than recomputed per frame.
  A bounded per-tab/per-lane/per-scan diagnostic records first row, first thumbnail
  actually painted, first scrollable frame, and settled order. Media frame receipts
  also expose a rolling two-second p50/p95/max window, distinct from the
  session-cumulative maximum. `media_tabs --action navigate_grid` moves and reveals
  the virtual-grid cursor by display-coordinate arithmetic, giving models a
  background-safe scroll driver for that rolling measurement without an O(collection)
  UI-thread path lookup.
- **Layer priority (WP-069).** Whole-folder sweeps no visible row is waiting on —
  the stat sweep behind a size/date sort, and the semantic index query — occupy a
  work class below thumbnail prefetch, not above it. Previously they shared the
  interactive-metadata class and could take I/O permits ahead of overscan
  thumbnails, so sorting a very large root by size starved the thumbnails that
  sort reorders. The lowest class inherits the coordinator's fairness turn, so it
  is throttled rather than starved and a stat-dependent sort still settles.
- **Render-path storage invariant (WP-069).** The media store counts every
  storage transaction it opens across both its databases, so "no database calls
  during render" is asserted rather than declared: a settled frame must open
  none, checked by the headless inspector.
- **Model-operability corrections (WP-071 audit).** Found by running the
  built-in Manual's own acceptance check: a fresh-context model, permitted to
  read only the Manual, driving the changed surfaces.
  - An intent must never report success while doing nothing. `media_set_folder`
    and stat-based `set_sort` are refused on the Favorites collection tab, which
    has no folder and no file metadata, with a message naming the way forward.
  - A receipt must not report a value the app has not yet computed. Search
    `matched_count` / `excluded_count` are emitted only when the published order
    belongs to the current query, flagged by `counts_settled`; otherwise they are
    null. Ranking is asynchronous, so reporting the live display length in the
    apply frame returned the *previous* query's numbers.
  - A receipt must describe the state after its own command. Tab viewports are
    snapshotted before the receipt payload is built.
  - Every state a model must reach needs a route that works while the GUI holds
    the exclusive media-database lock: `media_tabs --action labels` lists the
    label catalog read-only, and `open_collection --path labels:LABEL_ID`
    selects one.
  - Proof fields are structured, not prose: a scope change reports
    `last_scope_change.scan_unchanged` and `.inventory_unchanged`.
  - Every affordance the Manual tells a model to use needs an intent. Removing a
    collection row was documented and reachable only by mouse, while the backend
    unstar is refused under the GUI's exclusive database lock — so an orphaned
    favourite was visible and unclearable. `remove_from_view` shares one code
    path with the toolbar button. Filename captions and thumbnail size gained
    intents for the same reason.
  - An intent whose effect the tab record cannot express is refused, not
    applied: search scope on a collection tab has no folder to scope to.
  - A tab record must not omit state that is actually in force. The collection
    snapshot returned early to protect folder-specific fields and dropped the
    active query with them, so a filter that really shortened the grid was
    invisible in the record and unclearable on a surface with no search box.
  - Diagnostics belong on the command a model actually polls. `media_tabs list`
    carries the I/O, query, scan, and frame snapshots; `scan_phase` separates
    enumeration from the inventory write, which outruns it by two orders of
    magnitude on a large root; `max_us` declares its window.
- **Presentation corrections (WP-070).** A scrollable folder strip nested inside
  the scrollable Library grid reserves its own scrollbar lane, and only while it
  actually scrolls, so the two bars no longer share an x band. Both Viewer
  scrubbers derive their width from the row's measured trailing widgets instead of
  a fixed reserve or egui's 100-point slider default. Japanese, Korean, Thai,
  Chinese, Cyrillic, Hebrew, Arabic, and emoji coverage is provided by optional
  Windows system faces resolved through the platform font directory; each load is
  independently fallible and absence degrades silently. Emoji render monochrome.
  Right-to-left scripts are legible but not reordered: the renderer performs no
  bidirectional layout, so visual character order for those names is approximate.
  Tile captions are elided against the measured galley width and clipped to the
  tile, not against a fixed characters-per-pixel budget, because that budget
  assumed Latin glyph widths and let a wide-glyph name overrun into the caption
  beside it at small thumbnail sizes.

### WP-073 confirmed delete to the Recycle Bin and Open-file-location reveal (2026-08-15)

- **No unconfirmed delete exists.** Every delete trigger — the context-menu Delete,
  the Delete key, Shift+Delete, the Compare-tab delete keys, and the model intent —
  arms one shared confirmation surface. Nothing is deleted before an explicit
  confirmation; Escape cancels; grid actions and tab shortcuts cannot leak beneath
  the open modal. The previous behavior (synchronous, unconfirmed, permanent
  `remove_file` on the render thread) is retired, and a structural test pins the
  single confirmed worker as the only delete call site.
- **Recycle Bin destination with per-root honesty.** Confirmed deletes on local
  volumes move files to the Windows Recycle Bin (trash crate over the modern shell
  operation API) and are restorable. Network/UNC roots have no Recycle Bin: those
  files are classified at arm time, the modal states in error ink that they will be
  PERMANENTLY deleted and why, and mixed selections split their counts truthfully.
  Shift+Delete (or the context "Delete permanently", or the `permanent` intent
  token) makes every file permanent behind the same modal. Backspace remains
  parent-folder navigation on the Media surface (Explorer parity).
- **Off-thread execution and per-file outcomes.** The confirmed worker deletes off
  the render thread and reports per-file outcomes
  (`recycled | permanently_deleted | skipped_folder | failed:<reason>`) sourced
  from the executed branch, never inferred from the request. Folders are never
  deleted. Partial failure is reported as partial with exact names. Removed rows
  leave the lane and the published display order through a one-step remap — the
  order is never blanked and never maps a stale index — and the runtime tab
  inventory refreshes without a rescan. Metadata rows (notes/tags/labels/
  favorites) are kept so a Recycle Bin restore finds them again.
- **Model route.** `media_tabs --action delete_selected --path recycle|permanent`
  acts on the current selection; the explicit token is the confirmation a model
  cannot click, and any other value rejects with the vocabulary while deleting
  nothing. The dispatch receipt reports the job id and split counts; per-file
  outcomes appear in `media_tabs --action list` under `delete_diagnostics` only
  once `settled=true`. Live proof on this workstation: a local probe file landed
  in the Windows Recycle Bin with its origin recorded, and a `\\mir\home` UNC
  probe requested with the `recycle` token was honestly reported
  `permanently_deleted`.
- **Open file location reveals the file (operator report).** The
  Windows reveal previously passed `/select,` and the path to Explorer as two
  separate arguments, which Explorer ignores — a window opened but the file was
  never selected. The reveal now calls `SHOpenFolderAndSelectItems` with the exact
  UTF-16 path (COM-initialized worker thread, PIDL freed), falling back to a
  single-argument `/select,` spawn. Deterministic inspector presets
  (`media_delete_confirm`, `media_delete_confirm_permanent`) render both modal
  wordings and fail the run if any required sentence is missing or clipped.
- Timeline tab (WP-077)
  - anchor-discovered project root; no hardcoded vault path,
  - stable group/member navigation rail plus Overview, Events, Planned, Sources, and Coverage views,
  - chronological collapsible cards whose expanded Summary, People, Media, and Evidence views retain time kind, precision, status, and location semantics,
  - cached event filtering and ordering with at most 25 rendered cards per page,
  - canonical sources and SurrealDB intake captures remain visually and semantically separate.

### WP-072 Viewer metadata band usability (2026-08-16)

- **The band is operator-resizable per tab.** The previous hard 142pt cap is now only
  the default (`META_DEFAULT`), so untouched layouts render identically at standard
  window sizes. A draggable divider sits between the image viewport and the metadata
  band (double-click resets, cursor feedback, same interaction family as the
  folder-strip handle), and Settings -> Media carries a matching "Viewer info height"
  slider. The live value clamps per frame through `viewer_meta_band_height`: never
  below 96pt on panels that can honor it, never above 60 percent of the panel, and the
  existing 60pt image floor survives on tiny panels. The image viewport always takes
  the remainder, preserving the photo-first design intent.
- **The height is per tab and durable.** It persists through the settings chain
  (`media_viewer_meta_height`) and mirrors into the per-tab viewport record with a
  sanitize clamp; legacy records without the field load the default through the
  container serde default. Snapshot and materialize carry it across tab switches and
  restarts exactly like split ratio and strip height.
- **Metadata content scrolls instead of clipping.** Everything below the fixed file-identity
  row and optional compact Match People row (label chips, Labels menu, label creator,
  tags, notes, read-only status) lives in a
  per-tab vertical ScrollArea, so a growing notes editor and long label rows stay
  reachable at any band height and font size. The notes editor keeps its natural
  growth inside the scroll. The Labels menu's internal catalog list may now use up to
  half the screen height before scrolling (egui menus are window-constrained, so the
  popup itself can never leave the app window).
- **Model route and proof.** `media_tabs --action set_meta_height --path POINTS`
  applies the statically clamped value per tab with requested-vs-applied receipt
  honesty; the state snapshot reports `viewer_meta_height` per tab plus bounds. A
  deterministic inspector preset (`media_viewer_meta_high_font`) renders the band
  resized to 420pt at 32pt font on a tall window and fails the run if the Labels
  trigger, tags field, or notes field is missing or clipped — the guard the old hard
  cap never had.

### WP-074 batch selection, selection contact sheet, and destination-directed filing (2026-08-16)

- **Select mode.** A per-tab toolbar toggle makes a plain click add or remove a tile
  from the selection; Ctrl-click, Shift-range, Space, and Ctrl+A are unchanged, so the
  mode only removes the need to hold a modifier. The state persists in the tab
  viewport (legacy records default it off) and is reported as `select_mode`.
- **Selection sheet.** With two or more files selected, the toolbar shows the count and
  a Sheet affordance. The sheet is a pure view filter over the published display order
  - the same virtualized grid, tiles, and thumbnails - so entering and leaving it never
  rescans, never recomputes the order, and never mutates the cache. A caption toggle
  exists only while the sheet is showing and never writes the tab's own filename
  setting. Dropping below a batch leaves the sheet rather than stranding a one-tile
  view. The sheet is transient: it never survives a tab switch.
- **Destination-directed filing.** Move to folder, Copy to folder, and Copy into new
  folder resolve the **canonical selection** at action time, never the rendered display
  slice, so a filtered or sheet view still files every selected file. The armed job
  carries its own source list, so changing the selection while the picker is open
  cannot retarget it. Copy into new folder defaults its picker to the selection's own
  parent and then names and creates the folder before copying.
- **Purpose-tagged picker.** The in-app folder browser carries an explicit purpose
  (lane folder, move destination, copy destination, new-folder parent) that decides the
  title, the commit label, and the caller's handling. A destination pick can never
  reach the historical sink that assigns a lane folder and starts a scan; a source-level
  guard asserts the destination arm contains no folder assignment and no scan start.
- **Copy backend.** `media_fs::copy_files` copies per file with collision-safe naming
  and verifies the copied length, removing a short copy rather than keeping it; sources
  are never touched. Move continues to use the existing verified helper. Both run on
  workers with per-file outcomes, and only a tab already showing the destination
  rescans.
- **Contact-sheet export.** A worker composes a PNG of exactly the selected files
  (fixed tiles, centered thumbnails, an explicit failure tile for unreadable or
  non-image files) beside the selection's parent with a collision-safe name, burning in
  filenames through vendored Inter glyph rasterization when the sheet's caption toggle
  is on. The receipt surface `sheet_export` withholds results until `settled` is true.
- **Model routes.** `set_select_mode`, `set_sheet` (rejected below a batch rather than
  silently ignored), `export_sheet`, `move_to`, and `copy_to` cover every operator
  action headlessly; list receipts add `select_mode`, `sheet_mode`, `sheet_names`,
  `selected_count`, and `sheet_export`.

### WP-075 receiving-pane filing and Library drag-and-drop (2026-08-16)

- **Tab context menu.** The Media tab strip gains its first context menu. "Open in
  right panel" binds that tab's folder to the right panel as a receiving folder;
  the same entry closes it, and Close tab is offered alongside. The entry is disabled
  for the active tab, which is already shown on the left.
- **The pane never disturbs the active tab.** Binding a pane performs no activation,
  no scan, no selection or cursor mutation. The pane renders the bound tab's cached
  runtime inventory read-only through the shared path-keyed thumbnail cache, so it
  costs no extra decode; a tab never opened this session shows an explicit
  "contents not loaded" state and still accepts drops. A source-level guard asserts
  the pane body writes none of the singleton grid state (cursor, columns, scroll,
  scroll-to-cursor, search) and never starts a scan or activates a tab.
- **Playback authority.** The Viewer is the only reachable owner of the native video
  child, so opening the pane stops playback explicitly with a stated reason rather
  than letting the frame reconciler silently hide the surface (CODEX 8.2). The WP-065
  single-writer invariant is untouched: the pane records no placement claim.
- **Drag and drop.** Library tiles become drag sources only while a pane is open, so
  ordinary browsing keeps byte-identical click, double-click, and context behaviour.
  A drag on a selected tile carries the whole canonical selection; on an unselected
  tile it carries that one file. Drop moves by default and copies while Ctrl is held,
  stated in the pane's hint, and the pane highlights only while a drag is in flight.
- **Destination pinning.** The payload pins both the destination tab and its folder at
  drag start. On release the handler revalidates both; a pane rebound, closed, or
  pointing at a different folder rejects the drop with a stated reason instead of
  filing into the wrong place. Drops dispatch the WP-074 move/copy workers, so
  per-file outcomes, collision-safe naming, length verification, and the no-rescan
  row pruning all apply unchanged.
- **Lifecycle.** Closing the bound tab, or activating it, closes the pane with a
  stated reason rather than leaving it bound to a tab that is gone or duplicated on
  the left. The pane is session-transient by design and is not persisted in the tab
  record.
- **Model routes.** `open_receiving_pane --path TAB_ID` (rejected for the active tab
  or an unknown id) and `close_receiving_pane`; list receipts report
  `receiving_pane_tab`, `receiving_pane_folder`, and `drag_active`. The pointer
  gesture itself is not synthesizable headlessly; the backend it dispatches is
  `move_to`/`copy_to`, which is separately proven.

## 16) Fresh media database baseline (WP-079, completed 2026-08-22)

- **Operator data decision.** Legacy media notes, tags, labels, favorites, settings,
  inventory, and CLIP embeddings are not migrated. The first three were explicitly
  waived by the operator; the remaining media state is cheap or regenerable and does
  not justify a temporary conversion pipeline. One untouched cold legacy-media backup
  remains recoverable until a later exact deletion approval.
- **Boundary.** This decision applies only to Facial's legacy media database. It does
  not authorize modification, migration, retirement, or deletion of the separate
  Timeline ledger, raw media, or unrelated databases.
- **Clean baseline.** The live application uses one schema-marked embedded SurrealDB
  media root. Exact path/type/size/hash evidence distinguishes every legacy candidate;
  ambiguous targets are rejected. Exact targets, cold/quarantine copies, and anchored
  Timeline artifacts retain content-SHA-256 proof. Raw media, thumbnail cache, and
  unrelated state use a compact deterministic metadata-tree digest whose directory
  records contain relative path/type and whose file records additionally contain size,
  UTC creation/write ticks, and attributes; the Audit token and Execute
  before/after reconciliation bind that proof without protected-file content reads or
  per-file manifest rows. Every present or absent exact candidate is reconciled after
  each long scan and immediately before ready; quarantine moves the engine marker before
  the SurrealDB directory so a racing startup fails closed. New writes, restart, relocation, inventory rebuild, optional
  CLIP rebuild, and protected-inventory reconciliation prove the baseline.
- **Match predecessor.** No Match implementation packet may start until WP-079 proves
  the clean baseline and removes legacy media databases from live discovery. Keeping a
  cold backup is not live use.
- **Completion proof.** The bound
  `.facial-media-retirement/wp-079-fresh-baseline-20260822/manifest.json` has SHA-256
  `DDBA52FF6C013BA97994587909846994E7BAB608CAF756D52BD4B0C5C8890265`, status
  `ready-for-clean-initialization`, and `source_deletion=never`. Exact legacy targets,
  cold backup, and quarantine are content-equal; the replacement SurrealDB store reports
  `clean_user_state=true`, two internal settings, and zero user, inventory, staging, or
  CLIP rows across separate processes. Restart, relocation, GUI, full Rust, and packaged
  0.1.8 verifier gates passed. Match is unblocked but remains unimplemented backlog work.

## 17) Match person-identity module (WP-080..WP-087, planned 2026-08-22)

### 17.1 Product identity and trust policy

- The feature is named **Match**. Its primary sections are **People** (explicit manual
  assignments plus committed strict-automatic assignments, always with provenance),
  **Suggestions** (reviewable candidates), and **Unidentified**.
- Assignment truth uses three non-interchangeable states. `suggestion` is an uncommitted
  candidate. `committed_strict_automatic` is a model-derived, model-generation-bound
  assignment that may appear in People but is not operator-confirmed identity evidence.
  `operator_confirmed` is durable operator truth created only by an explicit Person choice
  or **Same** confirmation. Neither of the first two states may enter confirmed evidence or
  authorize a trusted reference without that explicit transition.
- **Strict matching** is the default and only initial automatic-assignment policy.
  The operator explicitly prefers any number of unidentified/failed faces over false
  positives. There is no minimum recall or coverage requirement.
- Automatic assignment remains disabled until WP-082 passes three distinct frozen gates:
  combined wrong `committed_strict_automatic` Person assignments, mated wrong-Person
  assignments, and empirical open-set 1:N FPIR through the complete shipped decision
  pipeline. Their aggregate one-sided 95-percent Clopper-Pearson upper bounds must each be
  at most 0.0003 and every automatic-eligible hard slice at most 0.001 using independent
  Person trials. Pairwise impostor FMR is non-substitute diagnostic context. WP-084 must
  also supply durable correction plus shadow review and WP-087 must accept the integrated
  gate. Similarity is not called confidence unless separately calibrated.
- Match proposes identity; the operator owns identity truth. Names, manual regions,
  operator-confirmed assignments, Same/Different decisions, and undo history survive
  reindex, reclustering, restart, relocation, and model-generation changes. A strict
  automatic assignment retains its generation and provenance across those operations and
  is revalidated or withdrawn rather than silently promoted to operator truth.
- Match is pull-only during ordinary Media browsing. Selecting media, opening folders,
  and receiving a background result never starts analysis, opens Match, shows a face box,
  suggestion badge, modal, or notification, requests text focus, or activates the app.
  Suggestions accumulate only in **Match -> Suggestions**.

### 17.2 Secure inference and model generations (WP-080)

- Before Match source changes, `governance/validation/wp-080-tract-runtime-decision-v1.yaml`
  compares the patched tract 0.21 backport line with the 0.23 facade/runtime line. One line
  must be accepted from current advisory, MSRV, source-API migration, current-model load,
  deterministic CPU parity, Windows package, WP-086 acceleration-feasibility, and rollback
  evidence; rejected alternatives and independent review are recorded. A pending decision
  blocks Match source implementation.
- Patch the Rust inference runtime beyond recorded ONNX/NNEF path-safety advisories.
  Every detector/embedder uses a hash-pinned manifest containing provenance/license,
  model files, preprocessing, input/output dimensions, normalization, runtime, and an
  immutable generation ID. Startup accepts only a persisted predeclared manifest,
  constrains artifact paths to its canonical app-owned root, verifies byte length and
  SHA-256 before parsing, and rejects external-data ONNX sidecars.
- Decode an asset once, detect every valid face, align from validated landmarks, and
  embed each aligned crop. A failed/missing face or invalid alignment never falls back
  to a whole-image embedding. Comparisons require finite equal-dimension vectors from
  the same generation.
- YuNet remains the bundled detector. An embedder is selected from exact local
  accuracy/runtime/license evidence; public InsightFace research-only weights are not
  a distributable default without separate authorization.

### 17.3 Durable identity domain and regenerable index (WP-081)

- Typed SurrealDB records cover stable people, face instances, model-generation
  embeddings, the three assignment/evidence states with provenance/lock state,
  cannot-link constraints, typed reversible operations, and persistent index jobs.
- Identity structure is an explicit graph: each Look belongs to exactly one Person, and
  a Person owns zero or more Looks. A FaceObservation has at most one committed Person
  assignment and exactly one for `committed_strict_automatic` or `operator_confirmed`;
  an assigned observation occupies exactly one of that Person's **Unsorted** pool or one
  Look owned by that same Person. Each TrustedTemplateSet belongs to exactly one Look and
  selects only explicitly authorized observations assigned to that same Look. Autocomplete
  assigns the stable Person; Looks represent known appearance families and
  remain visually hidden while only one exists. A Person-only assignment deterministically
  enters **Unsorted** unless the operator explicitly selects an existing Look. **Same
  person, new look** explicitly moves it into a new Look. Confirmed identity-pool membership
  is durable operator truth, while trusted-reference authorization is a separate explicit
  per-observation operator action that additionally requires Look membership and bounded
  quality/alignment/pose/diversity/generation gates. Passing technical gates never enrolls
  a trusted reference by itself.
- Operator-owned records are structurally separate from regenerable detections,
  embeddings, machine clusters, and materialized projections. A rebuild cannot write
  or delete locked/manual truth.
- Face vectors use typed fixed-dimension storage and a native vector index inside the
  shared application root, not the compatibility KV facade's hex encoding and not a
  second database engine. ANN generates candidates; exact F32 cosine reranks them.
- Indexing is an explicit persisted Background job with discover, detect, align,
  embed, persist, and suggest stages; per-asset work is idempotent and supports pause,
  cancel, resume, retry, restart recovery, partial results, and exact failure reasons.
  A Match-owned resource governor bounds admitted items/bytes, CPU/inference concurrency,
  decoded-image memory, optional GPU/VRAM use, SurrealDB write/index construction, and
  aggregate queued work; filesystem `WorkClass::Background` permits alone are insufficient.
- Persist `desired_mode` (`running | operator_paused`) separately from composable transient
  hold reasons and from job lifecycle (`queued | running | pausing | paused | blocked |
  cancelled | completed | failed | partial | retrying`). Work admission is derived from
  desired running, an empty hold set, a runnable job state, and available resource budget.
  The initial hold is `immersive_fullscreen`; later playback/resource holds compose without
  last-writer races. Removing a hold never changes operator intent or revives a terminal or
  failed job; cancel, complete, and failure are lifecycle outcomes, not pause reasons.
- Viewer, Match, and Settings consume immutable cached per-media People and catalog projections.
  Person/alias autocomplete resolves stable IDs and all mutation/job consumers reject
  stale media, model/schema, Person, Face, catalog, and operation revisions.
- The WP-081 storage/runtime foundation is implemented in `product/src/match_store.rs`
  against `MediaDb::db_path`. First-use schema creation runs on the named
  `facial-match-store-init` owned worker on first explicit Match use so launch,
  Match-disabled operation, and dormant fullscreen transitions do not trigger DDL or
  vector-index construction. Workspace switching cancels publication from superseded
  workers and retains their join handles; service shutdown joins every owned worker.
  The explicit one-shot `match_status` command joins its initialization worker and returns
  a deterministic ready result or stable redacted error code. Status counts execute as
  database-side aggregates outside the service runtime mutex; status never materializes
  embedding vectors. Bounded job lifecycle/progress/failure-code aggregates expose no
  media keys or failure messages. Failure writers accept a closed stable-code vocabulary,
  while unknown or tampered persisted codes collapse to `unknown`; the last actual HNSW planner verdict is cached as
  query-plan evidence. Paint consumes only the in-memory projection/autocomplete caches and
  the local `match_immersive_hold_applied` state.
- The People projection cache retains at most 4,096 current-revision rows. Startup uses a
  revision-filtered database-side `ORDER BY ... LIMIT 4096` query; misses are warmed only
  through an explicit off-render path. Every identity/catalog revision bump invalidates
  the cache, and cached reads reject revision mismatch without touching SurrealDB.
- Automatic-stage permits are one-use and store/job/asset/stage bound. Admission and each
  writer recheck the durable stage cursor, zero-valued accounting is rejected, serialized
  write payloads must fit the reserved byte lease, and a stage-use guard releases shared
  I/O and Match governor resources on every success or error. Already committed checkpoint
  retries remain idempotent without authorizing an out-of-order writer.

### 17.4 Strict recognition and scale (WP-082)

- The single calibration/evaluation protocol and result authority is
  `governance/validation/wp-082-match-calibration-v1.yaml`. Large evaluation media remains
  outside the repository under configurable `FACIAL_MATCH_EVAL_ROOT`; the artifact stores
  evaluation-root-relative manifest references and SHA-256 identities for fixtures, People,
  acquisition clusters, lineage roots, duplicate families, hard slices, partitions, the
  gallery envelope, exact gallery composition, selected probes, spent activation sets, and raw
  run records. Pairwise FMR is required diagnostic evidence but is excluded from the activation
  pass conjunction. The implemented
  independent route `facial-cli match_calibration_verify --contract FILE --eval-root DIR`
  reconstructs relationships, denominators, bounds, sufficiency, and verdicts rather than
  trusting self-authored result fields. Missing roots/hashes/review, overlap, spent-test reuse,
  undersized evidence, or incomplete required fields fails closed.
- The verifier accepts only bounded regular files under canonical evaluation-root-relative
  paths, rejects symlinks/traversal and mutable/hash-mismatched inputs, and opens/hashes each
  referenced fixture through a stable handle. It reconstructs the acquisition-cluster closure
  from source/session/burst/track/family/lineage dimensions, requires the exact frozen
  probe/pair outcome matrix, and derives effective/error state from immutable terminal shipped-
  pipeline outcomes instead of accepting candidate-authored metric labels. Duplicate, missing,
  or extra outcomes and any recorded-versus-reconstructed value mismatch fail closed. Receipts
  expose hashes and aggregate metrics but redact the evaluation root, fixture paths, raw rows,
  and non-canonical identifiers.
- Unnamed grouping and known-person assignment use distinct thresholds, top-K exact
  reranking, runner-up margin, quality/pose gates, bounded trusted references per Look,
  and persistent face-to-person cannot-links. Looks score independently and aggregate to
  one Person result; Match never averages all appearances into a global Person centroid.
- Automatically assigned faces remain model-derived and generation-bound until an explicit
  **Same** confirmation; they are neither confirmed identity evidence nor trusted exemplars.
  Filename, folder, caption, clothing, time, location, album, and co-occurrence cannot
  establish identity in the core image workflow.
- Operator-confirmed faces may order the Person naming list for an unnamed face group
  (17.10, WP-089). That ordering is display order only: it is never recognition evidence,
  a trusted exemplar, an assignment input, a suggestion, or a preselected choice, and
  strict recognition never reads it.
- Exact/perceptual duplicate families contribute at most one unit of clustering
  density while every physical asset remains visible in galleries.
- The frozen multi-label hard-slice registry uses stable IDs and predeclared ground-truth
  membership predicates for lookalike/twin impostors, nonfrontal pose, known-Look/age/time-
  gap appearance drift, styling/makeup, wigs/hair change, glasses, masks/partial occlusion,
  poor exposure, small/blurred faces, compression/resize, screenshots, collages/posters/
  multi-face media, synthetic media, duplicate/burst/video families, and predeclared
  demographic cohorts when ground truth exists without adding a product attribute classifier.
- The primary combined product error is a wrong-Person `committed_strict_automatic`
  assignment, including any assignment on a non-mated probe and a wrong enrolled Person on
  a mated probe, divided by all emitted strict-automatic assignments in the effective
  fixture. Mated wrong-Person assignments are also gated as their own stratum so the fixture
  mixture cannot dilute them. FPIR is an effective non-mated Person probe for which the full
  shipped pipeline accepts one or more Persons, divided by all effective non-mated probes.
- Every inferential aggregate statistic uses at most one predeclared duplicate-family-
  collapsed probe per ground-truth Person and at most one from each shared source-asset/
  capture-session/burst/video-track/duplicate-family acquisition cluster; every slice uses
  the same two caps. Combined, mated, and FPIR exact one-sided 95-percent Clopper-Pearson
  upper bounds must each be no greater than 0.0003 aggregate over at least 10,000 distinct
  People and acquisition clusters, and 0.001 in every automatic-eligible slice over at
  least 3,000 of each. Observed errors may require more trials. A smaller denominator, zero
  effective emissions for a conditional metric, or an unavailable bound is
  `insufficient_evidence`, never pass.
- Pairwise FMR reports its distinct-Person and distinct-acquisition-cluster counts,
  comparison count, Person reuse, acquisition-cluster reuse, and uncertainty method at the
  same threshold. It is descriptive unless each Person and each acquisition cluster appears
  in at most one predeclared impostor pair for an independent bound; combinatorial pairs
  never manufacture sample sufficiency. NIST's 0.00003 point is external context only and
  cannot substitute for any end-to-end gate.
- Calibration and test People are disjoint. No source asset, FaceObservation, capture
  session, exact/perceptual duplicate family, burst, video track, lineage root, derived crop,
  or synthetic variation crosses the split. Within test, mated gallery references and probes
  are also disjoint by asset, session, family, burst, track, lineage root, crop, and synthetic
  variation; non-mated probe People are absent
  from the gallery. Hard-slice membership is independently reconstructed by the verifier
  from typed frozen annotations and gallery relationships (yaw/pitch, Looks/dates, rival
  groups, exposure/blur/source/origin evidence, duplicate families, and separately named
  predeclared demographic cohorts); declared fixture/probe labels must match exactly.
  Ground truth, probe selection, slice registry/labels/overlap rules,
  thresholds, margins, quality gates, and candidate parameters freeze before test. After a
  candidate observes activation-test outcomes, those People and acquisition clusters are
  spent; later candidates require untouched evidence or a predeclared sequential-testing/
  alpha-spending design. Reuse is descriptive regression evidence only.
- The supported envelope hashes the exact gallery manifest/composition and records maximum
  People, Looks per Person, trusted templates per Look, total templates, trusted-template
  selection policy, automatic-commit threshold, ANN index type/version, algorithm, distance
  metric, quantization, build seed/order/tie-breaking, full index-build/query configuration
  (including HNSW M/efConstruction/efSearch where applicable), candidate K, exact-rerank
  K/configuration, aggregation, margin, quality, cannot-link, and generation fields. Any
  manifest-hash mismatch, overrun, or frozen-field change disables strict automatic commits until
  recalibration. Each automatic-eligible slice passes every applicable end-to-end bound.
  The lookalike/twin slice requires a different enrolled gallery Person in the same frozen
  rival group. For an excluded slice, router-miss rate is probes where the frozen router
  fails to invoke abstention divided by all effective slice probes; final auto-commit escape
  rate is probes emitting `committed_strict_automatic` divided by the same denominator.
  Each bound is at most 0.001 over at least 3,000 independent People and acquisition clusters.
  Both must pass: downstream abstention cannot hide router failure, and unavailable router
  evidence leaves the generation suggestion-only globally. WP-082 rejects excluded-slice
  activation evidence entirely until WP-084 ships the versioned runtime router from the same
  implementation. Zero emitted assignments alone is not proof.
- Calibration reproduces shipped 1:N Look/template multiplicity. Unsorted observations
  and automatic assignments cannot become trusted references. Enrollment requires all of:
  operator confirmation, explicit Look placement, a separate explicit trusted-reference
  authorization, and the technical quality/alignment/pose/diversity/generation gates.
- ANN recall-at-K, exact rerank parity, group purity, hard-slice false positives,
  throughput, memory, UI/playback impact, and projected full-library duration are
  measured independently; performance work may not relax identity gates.
- Runtime storage keeps a separate trusted-reference HNSW table populated only by explicit
  authorization, and removes a rejected reference from that search index atomically with
  the Different/cannot-link transition. Schema-v5 calibration registration accepts only a
  private, non-deserializable verifier claim bound to the contract, raw outcomes, independent-
  review digest and build-pinned Ed25519 reviewer signature, exact shipped runtime-configuration
  digest, model/configuration envelope, and exact trusted-gallery composition. The app-
  owned spent-set table consumes every observed Person/acquisition hash for signed passing and
  failing candidates before any later activation check, preventing replay independently of
  candidate-provided history. Trusted-index reconciliation replaces the complete sorted source,
  recreates HNSW under the pinned seed, and persists a content-bound build receipt which the
  activation and every strict write recheck. Every gallery/Look/template/model/rebuild/
  reassignment mutation invalidates calibration before changing search state, and restart
  reconciliation removes stale trusted-search rows. Registration remains inactive until
  explicit WP-084 plus WP-087 readiness; the sole production strict route performs trusted
  HNSW search, exact rerank, per-Look/per-Person aggregation, margin/quality/cannot-link gates,
  and revision-fenced persistence. Raw strict assignment is not a public production API.
- As of 2026-08-23 the verifier/runtime implementation and synthetic adversarial fixtures
  are present, but the canonical artifact remains `protocol-defined-results-pending`:
  no external `FACIAL_MATCH_EVAL_ROOT`, real 10,000/3,000 held-out evidence, or real scale
  benchmark was available. This state must remain fail-closed and cannot be represented as
  an accepted Match generation.

### 17.5 Match galleries and operations (WP-083)

- Indexing roots/exclusions and start are opt-in. Opening a folder or Match never
  silently starts whole-library analysis. Visible controls expose start, pause, resume,
  cancel, retry, progress, partial/settled state, and failed/skipped assets.
- The implemented quiet worker walks only the explicitly configured canonical root,
  does not follow directory symlinks, applies root-relative exclusions, and admits every
  discovery/inference/persistence stage through the shared Media I/O and Match resource
  governors. Durable retry resets incomplete non-skipped assets to `discover`, retains
  their canonical source evidence, and re-enters the deterministic stage pipeline.
  Oversized, unreadable, or unhashable individual sources become durable failed assets
  with an opaque media key, canonical private source evidence when available, and a
  closed failure code; discovery continues so other sources can complete and the job
  terminates `partial` when usable/skipped results coexist with failures. Root and directory
  walk errors are durable even when their path is not an image. Retry retains unresolved
  `unavailable:` placeholders until the exact entry is positively re-observed and reconciled,
  so an empty or incomplete retry cannot claim completion. Discovery success/failure commits
  accept an in-flight `pausing` job, after which the next admission boundary settles Paused;
  the Pause race never converts the job to Failed. Every directory-iterator advance,
  metadata probe, and owned snapshot is lifecycle-admitted immediately before it runs under
  a shared background filesystem permit. Its single-use observation may acquire a writer
  only after the filesystem operation, so traversal latency never holds a database writer;
  an admitted observation may settle while Pausing, while queued/new work cannot start.
  Asset processing never reopens pathname metadata before admission: size accounting comes
  from the bounded owned snapshot read under the same lifecycle/I/O boundary, and the
  snapshot resource lease reserves no SurrealDB-writer axis. That lease remains live for
  every owned encoded byte, shrinks atomically to the exact snapshot length, and transfers
  atomically into Detect accounting before inference admission; a resource-pressure retry
  retains the original authority, so the bytes are never unaccounted or double-counted.
  Every discovery success, failure, and
  positive-resolution write consumes a single-use permit bound to the store session, job,
  and media key; the permit authorizes the serialized payload, accounts a SurrealDB writer,
  rejects new admission while Pausing, and releases every resource axis on all exits.
- The identity runtime exposes one fused decode/detect/align/embed kernel. Before entering
  it, the worker acquires one physical Detect CPU/decode/I/O lease plus stage-scoped Align
  and Embed audit permits with bounded output budgets. This accounts for the fused kernel's
  physical work once without losing per-stage authorization. Face geometry,
  embeddings, and all three completed-stage markers publish in one transaction that moves
  the durable cursor directly from Detect to Persist. A restart therefore sees either the
  whole fused unit pending or the whole fused unit committed; it never replays a stage
  already claimed complete to reconstruct ephemeral vectors. Persist, Suggest, and Complete
  remain separate admitted writes. Schema-v9 migration resets legacy Align/Embed cursors to
  Detect before a worker resumes them. The owned encoded snapshot's dimensions are read
  before pixel allocation; checked width × height × 24-byte conservative working-memory
  accounting is charged to Detect with a 256 MiB per-image ceiling and the existing
  512 MiB aggregate ceiling. A header/dimension bomb is a durable per-asset `decode`
  failure, not an unaccounted allocation or whole-job abort.
- Stable people support names, aliases, cover selection, hidden/favorite state, counts,
  and scan-free dynamic galleries across indexed roots. Galleries reuse the Media
  collection viewport and copy no media.
- Catalog and gallery pages are selected and bounded in SurrealDB. Exact source paths are
  retained only on durable job assets for gallery/cover resolution; public Match status
  and ordinary snapshots redact them. Settings uses bounded job/failure projections and
  materializes zero Person rows. Previous/Next controls and receipt-backed `--offset`
  navigation make every bounded People, gallery, and processing-history page reachable,
  including the final row of the 10,000-People fixture. `open_person` defaults to offset
  zero and cannot inherit another Person's ambient gallery page. Person galleries select
  distinct media directly from `match_assignment` through the composite
  `(person_id, media_key)` index; they never materialize an unbounded intermediate face-ID
  vector. Schema v10 denormalizes the canonical face media key onto assignments, atomically
  updates it during media rekey, and migrates v9 rows by verified backfill before making the
  field required. Any assignment without its canonical face fails migration closed. Media
  rekey also updates every affected persisted Person cover, Person/catalog revision, job asset,
  and cached projection in the same transaction. Schema v11 adds the migration-backed
  `(media_key, updated_at, asset_id)` job-asset index used explicitly by gallery and cover
  source resolution, so the bounded page never scans unrelated historical jobs.
- **Match -> People** is the canonical People manager and gallery. **Settings -> Match**
  owns roots/exclusions, status, failures, Pause/Resume, and a **Manage people...** route;
  Settings does not duplicate the People catalog or gallery.
- Active Match remains silent. Operator pause persists across restart and stops automatic
  discovery/detection/embedding/clustering/assignment/suggestion work while cached People
  browsing and explicit manual corrections remain usable. Analyze-current-photo while
  paused queues work and never silently resumes it.
- Every catalog/job action has a receipt-backed GUI/CLI intent, structured state,
  redacted diagnostics, deterministic inspector fixture, and built-in Manual route.
  Model or threshold configuration stays out of the normal Match surface.

### 17.6 Corrections, manual faces, and undo (WP-084)

- The existing Viewer metadata band carries a fixed compact **People** row above
  labels/tags/notes only when explicit manual or committed strict-automatic assignments
  exist. It shows at most two names plus overflow and provenance, including automatic
  versus operator-confirmed state; suggestions never masquerade as identities and an empty
  row never changes baseline Viewer geometry. Once Match is configured, one low-emphasis
  **Faces** action in the fixed file-identity row keeps explicit editing discoverable.
- Ordinary selection loads committed metadata without reading or decoding Match source
  geometry. Explicit Faces/edit/refresh prepares validated geometry. Snapshot results
  carry request generation and navigation authority; stale results cannot replace a
  newer snapshot or clear its loading state. Same-GUI ModelAction state exposes
  query-free lifetime admission evidence, distinct from metadata database requests.
- Match resolves the original selected source through the indexed canonical asset
  lookup, preserving filename case and rejecting ambiguous or stale source mappings.
  UI keys remain separate from canonical snapshot media keys used by corrections.
  Plain relative sources resolve lexically in the background; unsupported aliases
  fail explicitly. Completed caches also invalidate on raw source-path changes and
  workspace changes; queued reads reject stale navigation before admission.
  Model-open geometry must bind to the selected source; persisted correction receipts
  remain truthful when stale presentation is skipped; queued corrections verify their
  captured workspace before mutation and finalize through their original receipt paths.
  Cached metadata outcome, typed configuration, and canonical resolution distinguish
  a failed query from a valid empty People row.
- Face boxes appear only in explicitly invoked transient **Edit faces** mode. Thin no-fill
  regions are keyed by stable FaceId; only the selected/hovered face shows a name pill,
  and an ordered metadata list keeps overlapping, tiny, dense, keyboard-only faces usable.
- Person autocomplete uses stable IDs, names, aliases, covers/context for duplicate names,
  manual selection, and a separate `Create person` row. It never silently merges,
  preselects, or commits a suggestion. Escape, asset/tab change, Settings, and fullscreen
  close the editor and discard uncommitted drafts.
- Candidate review uses exact actions `Same`, `Different`, and `Not sure`. **Same** changes a
  suggestion or committed strict-automatic assignment to `operator_confirmed` for the
  selected Person, places Person-only evidence in Unsorted, and does not authorize trusted
  enrollment. **Different** rejects/removes that Person association and atomically adds the
  Person cannot-link. **Not sure** defers and changes neither assignment truth nor constraints.
- Per-photo correction controls use exact visible verbs `Change person`, `This is not
  <name>`, `Not sure`, `Ignore this face`, and `Not a face`, with remove-assignment/
  delete-analysis/delete-media kept distinct. `This is not <name>` implements the same
  state transition and cannot-link semantics as **Different**. `Change person` is an
  explicit operator confirmation of the selected stable Person and adds the old-Person
  cannot-link when replacing an assignment. `Same person, new look` explicitly creates or
  selects Look membership; an ordinary Person-only assignment otherwise enters Unsorted.
- The same verbs operate on selected faces in **Match -> People**. Single-face corrections
  apply with persistent Undo; batch correction/removal, merge/split, and Person removal
  preview exact Person/Look/face/media counts and operate on canonical selections rather
  than rendered slices. Person removal leaves media and face observations intact and
  returns affected observations to Unidentified.
- Manual regions store normalized orientation-safe geometry. The landmark engine must
  validate alignment before generating an embedding; an invalid region may be manually
  assigned but cannot teach automatic matching.
- Merge and split show complete previews, use stable person IDs and transactional typed
  deltas/relations, survive restart, and support persistent undo without deleting faces
  or media. Later imports do not make an old undo erase unrelated later assignments.
- Hide person, remove assignment, ignore face, delete face analysis, and delete media
  are distinct actions with distinct affected-object counts and confirmation contracts.
- Immersive Viewer entry closes Edit faces, discards its drafts, renders no Match UI in the
  first fullscreen frame, and adds only `immersive_fullscreen`. Exit restores the ordinary
  Viewer with Edit faces closed; it never reconstructs discarded transient edit state.
  Removing the fullscreen hold restores only derived execution admission: work runs only
  when desired mode is running, no other hold remains, and the job lifecycle is runnable.

### 17.7 Search, exchange, and recovery (WP-085)

- Add additive and subtractive `person:` terms, autocomplete, per-tab persistence,
  receipts, and indexed/reference matcher parity. Existing all-terms-AND semantics stay;
  OR/grouping is not introduced by Match.
- A versioned Facial identity bundle is the authoritative portable format: stable IDs,
  people, aliases, Looks, Look memberships, Unsorted state, trusted-reference
  authorization/pins, normalized regions, assignment/evidence states, automatic model
  generations, provenance, constraints, operation history, roots, and schema/model
  manifests. Embeddings and cached crops are excluded
  by default.
- Import provides content preview, dry run, relocation mapping, conflicts, idempotency,
  transactional application, rollback, and independent graph reconciliation. Before unbounded
  allocation or durable mutation it enforces frozen byte/entity/string/nesting/semantic-reference/
  JSON-token-work/sidecar ceilings and
  rejects duplicate IDs, dangling or forbidden cyclic references, non-canonical paths,
  traversal, absolute/container paths, symlinks, unsupported compression, schema mismatch,
  and content-hash mismatch. Optional
  IPTC/MWG XMP interop is previewed and sidecar-only by default; originals are not
  silently modified.
- `rebuild_match_analysis` removes only regenerable detections, embeddings, indexes, machine
  clusters, suggestions, strict-automatic assignments, and projections while preserving all
  operator-owned Match truth and raw media. `clear_all_match_data` additionally removes
  operator-owned Match records only after an exact preview, an independently verified versioned
  recovery bundle, and an exact state-bound confirmation token; exact restore of the durable
  operator-owned graph plus independent rebuild of excluded regenerable vectors/crops is
  required. The two modes have non-overlapping typed contracts and no Match reset or Person
  operation deletes media.

### 17.8 Video, context, and acceleration (WP-086)

- Video indexing combines scene/time sampling with within-shot face tracking and keeps
  bounded high-quality pose-diverse exemplars. A track contributes once to clustering
  density and records seekable appearance timestamps; it does not embed every frame or
  rely only on a poster frame.
- Folder, filename, time, album, and co-occurrence evidence is stored separately from
  visual similarity and may reorder review candidates only. Context removal leaves all
  confirmed and automatic assignments unchanged.
- Time and album hints use explicit operator-supplied canonical media records, bound
  to the indexed media fingerprint and a compare-and-swap revision. Capture time is
  Unix milliseconds; proximity requires an explicit positive window, never an inferred
  default. Album membership uses exact operator-supplied IDs. Hints compare only with
  current operator-confirmed assignments on other media for an already visually eligible
  Person. Source replacement/removal, fingerprint changes, or reference-assignment
  changes invalidate derived hints; empty replacements retain a revisioned tombstone.
  Filesystem timestamps and folder names do not substitute for capture time or albums.
- Acceleration requires frozen CPU-output parity, reproducible packaging, honest CPU
  fallback, Background scheduling, cancellation, and direct playback/responsiveness
  proof. No helper may foreground a window or introduce an undocumented native runtime.
- The private two-thread CPU candidate binds its executor to the worker/model generation
  and requires an exact two-unit active inference permit. Idle prepared workers retain
  only their resident-memory lease. Baseline remains the production default while
  real-model parity, throughput, packaged-runtime, and foreground-budget proof is pending.
- Separate byte-identical videos retain distinct physical-source track/Face identities
  through restart, move, and recovery. Their content-bound density family prevents copies
  from multiplying clustering evidence. Existing legacy video IDs remain unchanged.
- Video playback contributes its own transient pause inhibitor without overwriting
  operator/fullscreen state. New-stage admission stops within 250 ms and every already
  admitted safe unit checkpoints or ends within a 2,000 ms wall-clock limit. Timeout rejects
  late results, quarantines the worker/model generation, releases its leases, and permits
  retry only through a fresh isolated worker; non-cooperative work never runs in-process.
  A still image is decoded and detected in one safe unit and its faces are embedded in
  further units of at most four faces, with the result of one pass (WP-089). When one
  asset's unit outlives the limit, that asset alone is recorded failed with
  `safe_unit_timeout`; once the retired worker's exit is confirmed the job continues on
  a fresh isolated worker, and three such assets in a row fail the job.
  A preparation unit that outlives the limit retires its worker the same way and
  preparation restarts on a fresh isolated worker, at most three times; the next
  timeout fails the job. A request that finds the database owner queue full (admitted
  count or reserved frame bytes) waits for admission until its own execution deadline
  and is refused only then, undispatched and without commit uncertainty (WP-089).
  Trusted-search reconciliation, which runs when the Match store opens, reads the
  trusted-template memberships and fetches each member's assignment, face and
  embedding by record key; it never reads the face, embedding or assignment table
  whole (WP-089).
  Media, CLIP and Match retain one application store at
  `<workspace_root>/.facial/media/surrealdb`, owned by a hidden supervised Rust
  child rather than an engine handle in the GUI process. Protocol, client,
  process supervision and owner runtime have separate module boundaries;
  adapters preserve the existing feature and query-result contracts.
  Media foreground transactions and Match transactions have separate gates.
  An admitted Match database unit propagates its original deadline and owner
  epoch through recovery preflight, queries, commit and response; it cannot run
  filesystem recovery scans. Timeout fences the owner and retains owned leases
  until confirmed exit. Replacement never opens the root beside a retired owner.
  Atomic domain checkpoints and operation receipts commit together. An unknown
  acknowledgement requires canonical receipt/cursor reconciliation before retry,
  never blind SQL replay or a fabricated success/failure record. The transient
  `database_owner_quarantined` hold blocks automatic admission until explicit
  recovery and preserves other holds and operator pause. Media-priority and
  restart/deadline guarantees require production-boundary measurement.
  Exact `FACIAL_DBOWNER_PHASE_TRACE=1` enables at most 128 redacted stderr phase
  events per hidden child; all other values leave tracing disabled. Fields are
  closed phase, monotonic elapsed microseconds, epoch and optional validated
  operation ID, never SQL, bindings, paths or error payloads. Diagnostic timing
  does not satisfy performance acceptance. Failed package verification retains
  its owned export, canonical database and smoke diagnostic manifest; successful
  exports are cleaned. Deadlines and durability settings remain unchanged.
  Initial correction UI uses cached track/timestamp rows and
  seek targets; egui face boxes over the native LibVLC child are not promised until
  z-order, clipping, capture, and input behavior are directly proven.

### 17.9 Integration and release (WP-087)

- Match is not complete from source inspection or happy-path tests. Required proof
  includes secure/malformed model loading, fresh install, upgrade, restart, relocation,
  cancellation, failure injection, large-library indexing, model rebuild/rollback,
  correction/undo, export/restore, `rebuild_match_analysis`, recovery-bundle-gated
  `clear_all_match_data`, and packaged-runtime use.
- Names, face crops/regions, embeddings, and similarity values remain absent from
  ordinary logs, screenshots, crash reports, and agent receipts; bounded explicit
  diagnostics are opt-in and redacted by default.
- Exact-live pixels are never silently altered and still called exact. When the live framebuffer
  contains sensitive Match presentation, ordinary `ui_snapshot` rejects with structured
  `sensitive_capture_authorization_required` and writes no image. Explicit
  `ui_snapshot --include-sensitive-match` captures only the requested surface, preserves the
  exact unchanged framebuffer, and marks the receipt/output privacy-sensitive. Sensitive
  capture publication is confined to a non-reparse
  `<workspace>/.facial/ui-snapshots/live-ui` root. Publication is preceded by an adjacent
  schema-v2 `*.privacy-sensitive.json` transition marker. Its `current` and `pending`
  versions preserve complete action-ID/SHA-256 bindings for the main PNG and any
  action/version-specific decoded-video sidecar, so at least one complete set remains
  verifiable at every individual replace boundary. After all outputs commit, the marker
  finalizes to `current` only. The production verifier denies unknown fields; requires one
  exact framebuffer role, no duplicate role/file, at most one exactly named video sidecar,
  bounded action/artifact strings, a 64 KiB marker ceiling before read allocation, and lowercase
  SHA-256 values; and rejects detached or mismatched sets. Superseded versioned video sidecars
  are hash-checked and retired while the transition marker still binds both generations;
  only then may the marker finalize to the new current set. Ordinary publication
  cannot overwrite a sensitive-marker-owned main filename. All capture temporaries use a
  classified `.privacy-staging` directory whose reconciliation removes only strict app-owned
  temp names. An incomplete first-publication transition with `current: null` is retryable only
  when its marker bytes exactly match the canonical app-created marker, the framebuffer path is
  absent at restart, and every removable pending sidecar is non-reparse and matches its
  marker-bound SHA-256. Any existing framebuffer entry is ambiguous and preserves the full state;
  only the live call that just received the framebuffer atomic-replace error may use that direct
  non-commit proof. Mismatches fail closed. When both transition generations are complete, `pending` is the newer
  authoritative generation and recovery prefers it. A failed final-marker replacement returns
  `pending_complete` only after the exact expected pending generation hash-verifies, rather
  than accepting an older current generation with identical framebuffer bytes. The terminal receipt returns the marker path, marker
  state, and main capture hash.
- Every full/compact/empty/populated/indexing/failure/review/correction state passes
  structured inspector gates and direct image inspection through the shared live render
  path. Background navigation and exact-live capture never activate the window.
- Release fixtures cover overlay-off/on, duplicate names, overlapping/tiny/dense faces,
  1,000-face pathological media, 10,000 People, a 1M-face precomputed-count projection,
  operator-pause/fullscreen/playback interlocks, stale-worker rejection, compact/high-font,
  and the first fullscreen frame with zero Match UI.
- The single versioned benchmark protocol/result artifact is
  `governance/validation/wp-087-match-benchmark-v1.yaml`. It fixes the release profile and
  packaged binary, reference-hardware manifest, viewport/resolution/DPI/fonts, warm-up,
  sample count/duration, active workloads, measurement endpoints, nearest-rank percentile
  method, two-second rolling-window cadence and minimum samples, worst-window outputs,
  raw-sample hashes, and comparable A/B runs. **Match disabled** means
  unconfigured/unavailable with no Match worker, model, or index-query admission; it is
  not the paused state.
- Explicit `FACIAL_MATCH_BENCHMARK_CONFIG` starts the bounded native frame collector
  before first paint. A background writer hashes the executable and records unsorted
  samples under the workspace's `.facial/benchmarks/` directory after 30 seconds warm-up
  for a 120-second measurement interval. Its pinned eframe CPU metric includes app update
  and backend rendering, excludes vsync, and is observed at the following update; it
  does not measure physical presentation. The analyzer requires a completed terminal
  record, checks every required rolling window, and rejects incomplete or overflowing
  runs. Declared admission counts or a pre-run evidence reference do not prove zero
  admission across the interval; comparable release acceptance requires independent
  full-interval admission evidence plus every other benchmark gate.
- Native Media label probes require `--background --media-label-benchmark`, a fresh
  empty nonreparse workspace, and a unique eframe application ID. The 50,000-key
  empty/five-label ABBA fixture pairs previous-frame CPU, visible work, and display
  observations; input, display drift, or Match admission invalidates it. Conservative
  Match database-handle counts must also remain zero. Exact background snapshots
  run after measurement. These results supplement the canonical Media inspector
  gate and do not supply an independent predecessor or release verdict.
- WP-087 diagnostic-only Media phase profiling is exact opt-in and limited to validated
  synthetic native captures. It buffers at most 20,000 previous-frame paired native,
  update, render, tile-label and Viewer-label timings; exports only after terminal
  sealing and raw/count reconciliation; and marks profiled captures ineligible for
  canonical acceptance. Five nonoverlapping subphases partition chrome/grain, Media
  preparation, Library, Viewer panel and completion, with a checked render remainder.
  Windows own-GUI-thread update CPU counters use cumulative kernel/user100ns accounting,
  interpreted across bins because submillisecond resolution is not guaranteed. API
  failures, counter regressions or inconsistent nesting reject diagnostic integrity.
  The residual covers outside-update overhead, not exact GL.
  A fixed diagnostic-only marker triplet pairs update end, a Debug-layer CPU paint
  primitive marker and next root input with captured frame/own-thread identities and
  checked clocks/counters. Missing, duplicate, out-of-order, read or poisoned-state
  observations reject diagnostic integrity. The marker is not guaranteed last among
  Debug layers, occurs before backend cleanup/swap, and is not GPU completion.
  Callback state restoration can perturb timing. Only the diagnostic sidecar has a
  32-MiB bound; canonical raw remains 20 MiB and records remain bounded to 20,000.
- Optional phase sidecars retain at most one first-invalid-input record (capture-origin timestamp, hover presence, categorical event bitset, viewport focus; no payloads), preserving canonical invalidation and runtime fields. Harness receipts retain first sampled own-GUI foreground UTC/elapsed milliseconds, without claiming continuous observation or causal ordering.

- Optional supported-scope diagnostics aggregate the first pre-input context of exactly two context parents under one root render scope, validating exact nested scope identities, containment and one-shot recorded-row/frame pairing. Checked totals/maxima and same-pair paint-to-input denominator require final completed reporter coverage equal to all raw/profile rows; no context behavior, native timing, canonical gates or GPU attribution changes.

- Repo-owned eframe 0.27.2 backports upstream viewport-identity tracking: early return requires matching tracked viewport and actual current surface; context/surface drops invalidate identity. Hidden Windows native lifecycle proof must read persistent distinct surface colors without clearing after rebind, cover actual immediate rendering, target resize with changed extent/corner readback, recreate, current-surface GC and explicit suspend/reinitialize. Phase visibility/foreground checks are sampled; no OS-suspend or continuous-focus claim. Existing Puffin source-line/mandatory-child proof is incompatible; use phase-only diagnostics and unchanged packaged canonical acceptance.

- Additional swap-only profiling is optional/default-off at build and runtime, requires
  validated phase capture plus independently source/lock-bound actual Cargo metadata,
  and rejects unsupported targets, versions, features or profiled background paths.
  Public own-thread puffin callbacks bound endpoints, metadata, parsing and lifetime
  accounting; each measured root frame requires exactly one pinned root swap scope,
  checked wall/CPU endpoints inside its paint-to-next-input interval, and a latched
  first bounded failure code. Stop new scopes when required capture rows freeze.
  Do not attribute remaining contexts/events or GPU completion to this CPU-side scope.
  Swap-only sidecars may use 40 MiB; phase-only 32 MiB, canonical raw 20 MiB and
  20,000-record limits remain unchanged. All profiling remains noncanonical.
  Ordinary harness acquisitions clear the flag. Default diagnostic mode retains
  the guard-owned unpackaged release GUI and unmatched snapshot-CLI provenance.
  Explicit `-DiagnosticPhaseProfile -PackagedPhaseProfile -ExtractionProof PATH`
  permits the canonical versioned portable only after bounded non-reparse extraction
  proof validation binds its exact GUI, matched CLI, all six exported payload hashes,
  38-field receipt checks and fourteen immutable package/source inputs. This mode
  forbids Puffin/feature-graph inputs, requires diagnostic-only raw headers, records
  matched provenance in success and rejection receipts, and never runs the acceptance
  analyzer. Timer perturbation does not change any acceptance gate.
- Match drawing performs no filesystem, SurrealDB, inference, counting, crop loading, or
  worker-start work. For every valid rolling two-second frame window sampled at 250 ms
  cadence with at least 60 frames, normal/typical overlay rendering keeps worst-window
  p95 at or below 16.7 ms and worst-window p99 at or below 33.3 ms; a missing minimum-sample
  window fails the run. The 1,000-face fixture keeps worst-window p95 at or below 33.3 ms;
  visible command feedback is at or below 100 ms p95; cached autocomplete is
  at or below 100 ms p95 and never above 200 ms; pause prevents new stage admission within
  250 ms; **Match -> People** with 10,000 People opens within 200 ms p95 and virtualizes
  visible rows. Settings proves only processing-control rendering and the Manage people
  route, with visible route feedback within the common 100 ms p95 command budget.
- Explicit live-runtime diagnostics read the existing GUI-owned Match store without
  initializing it. Governor peaks and lease/pressure counters update under the admission
  lock and retain events between polls. Persisted next-stage counts include historical
  and paused assets and do not claim a currently executing native operation. Bounded
  redacted endpoint rings measure a visible thumbnail request through matching texture
  paint, grid navigation through matching cursor paint, and an explicit seek through
  displaced raw LibVLC-clock confirmation. They exclude backend/vsync/physical-display
  latency and report sequence loss, overflow, abandonment, and pending work. A stalled
  diagnostics query retains its single producer slot; timeout and receipt persistence
  never wait on the GUI service mutex, and one receipt writer has a 32-item queue.
  Dedicated diagnostics rotate contiguous governor intervals with exact opening/closing
  usage, interval peaks and counters on the same process monotonic clock as visible-work
  samples and raw native playback observations. Bounded lease activity identifies admitted
  resources, never actual kernel execution. Native observations preserve available raw
  LibVLC clocks and player generations before optimistic public-state reconciliation.
  Loss, overflow, interference and runtime/lifetime changes invalidate interval proof.
  Canonical nonhidden People counts, revision, schema and store-session identity are bound
  to every rendered page; page materialization remains capped at 256. A manifest hash
  alone does not attest membership or prove immutability between observations.
- Stress proof jointly saturates remote filesystem work, inference CPU, decoded-image
  memory, optional GPU/VRAM, SurrealDB writes/index construction, and aggregate Match queues
  while navigation, thumbnails, and playback retain their existing budgets. The benchmark
  artifact records every configured item/byte/concurrency ceiling, observed peak,
  backpressure event, and terminal lease balance; no ceiling or visible-work budget may fail.
- The pre-existing WP-061 Media multi-label p95 gate failure recorded in WP-065 is a hard
  predecessor for Match release: an independent current baseline must either prove it
  resolved or attribute it outside the Match delta before Match A/B verdicts can pass.
  Match may not hide, waive, suppress, loosen, or relabel it.
- Background result/failure/completion causes zero focus requests, viewport activation,
  modal opens, tab changes, or unsolicited notifications, and idle/paused Match introduces
  no repaint cadence faster than the existing idle contract.
- Focused and full Rust tests, governance parsing, Manual fresh-context operation,
  canonical executable checks, packaged probes, and independent high-risk adversarial
  review must pass before packet/taskboard/spec/topology completion claims synchronize.

### 17.10 Unnamed face groups and group naming (WP-089)

- Match groups the faces of one unknown person without operator action and shows each
  group as face crops in **Match -> Unidentified**, where the operator names a whole group
  once. Operator decisions D-089-1 through D-089-8 in
  `governance/workpackets/wp-089-match-unnamed-face-groups-v1.yaml` are the authority for
  the default preset, sequencing, the Strict default, the likely-Person hint, the
  strength of a group name, what grouping may read and remove, naming a video face with
  its whole track, and applying one confirmation in size-bounded steps.
- An unnamed group is a machine cluster: regenerable, never identity truth, never read by
  strict recognition, never a trusted reference, and never exported in an identity bundle.
  Grouping writes no assignment, constraint, Look, trusted member, or Person row; it reads
  them only to tell whether a face is free to be grouped and to order the likely-Person
  hint (D-089-6).
  Strict automatic recognition, its WP-082 calibration gate, and trusted-reference
  enrollment are unchanged.
- Grouping policy is the versioned record `unnamed-grouping-policy-v1`, bound to the model
  generation and stored on every group row. The operator chooses a named preset,
  **Strict** (default, link similarity 0.60) or **Balanced** (0.50), or, by explicit
  operator request of 2026-11-28, sets the link similarity with a slider in Settings ->
  Match: 0.50 to 0.70 in steps of 0.01, with Reset to default (0.60). A custom value is
  stored in hundredths on the grouping state and on every group formed under it, is part
  of the policy digest, and takes effect only through a confirmed regroup; a preset
  chosen without a value, or the preset's own value, clears it (schema 24). Both
  use minimum quality 0.70, three independent density families, a 112-source-pixel minimum
  face-box shorter side, 64 neighbours per seed, 16 exemplars per group, and at most three
  retries per deferred face. These are the values the read-only calibration dry run on
  the operator library ran with; from its counts the operator confirmed Strict at 0.60 on
  2026-11-28 (governance/validation/wp-089-grouping-calibration-v1.yaml). The library has
  no identity labels, so no error rate is claimed from them. The
  explicit unnamed cluster review of 17.8 keeps explicitly selected faces and
  caller-supplied thresholds. The preset lives in regenerable grouping state, so
  `rebuild_match_analysis` and `clear_all_match_data` return it to Strict.
- A face is eligible only when it passes the existing unnamed-review eligibility (current
  model generation, active embedding, valid alignment, quality floor, no assignment, no
  Person cannot-link, no trusted membership, no disposition, current source) and the
  face-size floor. A face with unknown source dimensions is not eligible. A face of a video
  track that is still being followed is not eligible either, because the time range of its
  track is not final; it is not recorded as deferred, so every pass looks at it again and
  waiting uses up none of its retries.
- Faces are processed in ascending FaceId order from a durable cursor; a scan page never
  splits the model-generation rows of one face. For each seed, Match fetches neighbours
  through the vector index with an unfiltered nearest-neighbour query (model generation and
  active state are checked afterwards on the returned rows) and keeps those whose exact
  cosine is at or above the link similarity. Every kept row is checked for eligibility, and
  the nearest 64 eligible ones are the seed's neighbours, so named, ignored, or low-quality
  faces near a seed never hide the faces and groups behind them. A video track that cannot
  be read makes its face ineligible and is not read again for the same seed. A
  byte-identical copy reaches the group of
  its counterpart through content identity, not through the index. The seed joins an
  existing group only when it matches every exemplar of exactly one group, that group's
  exemplars span at least the minimum number of independent families, and it conflicts
  with no member's image. When it matches more than one such group it joins none and those
  groups are recorded as similar. Otherwise the conservative unnamed kernel runs over the
  seed and its ungrouped eligible neighbours; the resulting cluster that contains the seed
  becomes a new group when it meets the family floor. A seed that joins nothing, an
  ambiguous seed, and a seed that is not eligible are tried again by later passes, at most
  three times; a seed below the size or quality floor only after it is analysed again.
  Known limits: only the eight best-matching candidate groups of a seed are compared, and
  a group that already holds more than 256 faces from one media file takes no further face
  from that file.
- Two faces conflict when they come from the same still-image content and are different
  detected faces, or from two tracks of the same video stream whose time ranges overlap.
  Conflicting faces never share a group. Byte-identical copies of one image and exemplars
  of one video track are the same density family and count once.
- A group id is a hash of the policy version, model generation, and founding FaceId. An
  incremental pass never moves a member between groups and never renumbers a group. It
  removes a member only when the face stops being eligible (named, ignored, marked not a
  face, re-analysed, or deleted) or when its group has fallen below the density floor, for
  example after most of it was named: such a group takes no new face and is dissolved by
  the next pass, and its faces are evaluated again like any ungrouped face. When exemplars
  leave a group and the remaining ones span fewer families than the floor, other members of
  further families take their place, chosen from a bounded sample by strongest agreement;
  a group that still has too few exemplar families is dissolved the same way. Groups are
  never merged automatically. A full regroup is an explicit confirmed maintenance action.
  It writes one state row; the next pass then removes every group row in bounded pages and
  regroups, and reproduces identical group ids and membership on an unchanged store. Until
  that pass has run, the old groups stay visible.
- Storage is schema version 23, all regenerable: `match_machine_cluster`,
  `match_machine_cluster_member`, `match_machine_cluster_link`, `match_grouping_deferred`,
  and one `match_grouping_state` row. A new store is created at schema 22 and then takes
  the same 22-to-23 step as an upgraded store, in its own transaction, so creating the
  grouping tables does not lengthen the first schema transaction. `rebuild_match_analysis` and `clear_all_match_data`
  remove these rows and the cached face crops, and their receipts state whether every crop
  was removed; rebuild preserves all operator-owned truth. When a face leaves a group
  through a correction, its member row and the group's recomputed counts and exemplars are
  written in the correction's own transaction. That recount reads only rows of the leaving
  faces and the members that share their file content, never a whole group. The state row
  keeps the row counts of the four group tables; every writer changes them in the
  transaction that changes the rows, so status, the group list, and a regroup never count
  a table. A deferral record of a face that is eligible but ungrouped carries the face's
  media key under its own index, which is all the ungrouped-media page reads.
- Grouping is a dedicated resumable background job, not a per-asset index stage. A pass is
  queued when an index worker stops for a job that analysed at least one asset (completed,
  partial, failed, cancelled, or paused), when a job that analysed at least one asset is
  cancelled while no worker runs for it, after a correction that frees faces, after a
  correction that takes a face out of its group without giving it a Person or a
  disposition, such as a video track split (queued in that correction's own transaction),
  after an identity import, an import rollback, or a recovery-bundle restore, after a
  confirmed regroup, and when **Match -> Unidentified** is opened on a store that holds
  analysed faces but no grouping state or has a pass pending. Store initialization, Media
  browsing, and read-only commands never start it. A pass that an earlier session left
  pending is continued only by something this session is allowed to start grouping with:
  one of these triggers, opening **Match -> Unidentified**, Resume all, or a per-job
  resume. A hold that ends, for example after a video played in Media, continues a pending
  pass only once one of those has happened in the session. A pass runs the phases `reset`
  (after a change of model generation or policy and after a regroup: old rows are removed
  in bounded pages),
  `prune`, `probe`, and `seed`. One safe unit is one seed, one bounded page of a phase, or
  one bounded read of further video tracks for a seed, and ends or checkpoints within
  2,000 ms. It runs as Background work under the Match governor, obeys operator pause and
  every transient hold with no new unit admitted later than 250 ms after either, resumes
  from its durable cursor after restart, and returns every lease on success, failure,
  timeout, cancellation, and shutdown. A unit that never received the database lane
  because foreground work held it is repeated and raises no hold; only an unknown commit
  outcome or a lost database owner raises the recovery hold. A seed whose unit fails or
  overruns three times is recorded as failed so it cannot stall the pass.
- Index trust: each pass checks a bounded deterministic sample with an exact scan. A
  qualifying neighbour that the index query omitted sets `index_omission_suspected` in
  status; `passed` is reported only when at least one qualifying pair was checked, and
  `insufficient_sample` otherwise. Match never rebuilds the vector index on its own;
  precision never depends on index completeness because every join is decided by exact
  cosine.
- Naming uses one closed batch correction, `assign_person` (operation kind
  `batch_assign_person`): selected unassigned faces become `operator_confirmed` assignments
  of one Person in **Unsorted** with provenance `operator_group_assignment_v1`. It uses the
  existing preview with exact Person/face/media counts, exact fences, the 4,096-row limit,
  and durable undo. One persisted operation is also bounded in serialized size, which a
  few dozen assignments reach, so one naming is applied as successive steps that each fit
  one operation; every step is an ordinary exact preview and apply. One operator
  confirmation covers exactly the faces that were previewed, at most 1,024: a face that
  joins the group afterwards is never included, and a previewed face is still named when
  grouping has meanwhile released it, as long as it has no Person. The preview states the
  exact face and media counts of the confirmation and the exact delta of its first step.
  The view undoes all steps of the last naming, ignore, or not-a-face action of the
  session together, newest first, and says which action that is; each step stays durably
  undoable on its own. A step that the busy correction pipeline turns away was not applied
  and is offered again, a bounded number of times; a step that is lost on the way, or
  fails, ends the run with what was applied left applied and undoable. A step whose commit
  outcome the database did not report is kept for Undo. An undo step the store refuses is
  dropped from the view's list, so it cannot block the steps before it, and stays in
  Match's operation history. Clear all, an identity import or rollback, and a restore
  empty the view's list. The durable assignment row carries the
  provenance only: group ids and the grouping policy are regenerable and are not written
  into operator truth. It never authorizes a trusted reference, and no group action
  deletes media. Deselected faces keep their analysis and stay in the remaining group or
  ungrouped. A video face stands for its whole track (D-089-7, option A): naming takes
  every stored face of a closed track that has no Person yet, also the ones the group does
  not list, and the preview counts them. A track keeps one stored face per 500 ms, up to
  600, and one operation holds a few dozen assignments, so one confirmed naming applies a
  track over as many steps as it needs. The faces of a track that the group lists are
  applied after its other faces, so a naming that ends inside a track leaves the track
  listed in its group; the next preview takes exactly the faces of it that are left, and
  the view says how many tracks a run left named in part. A track is partly named only
  while a naming is in progress or after one that was stopped or failed. A track that is
  longer than one confirmation covers is taken as far as the confirmation goes, and the
  preview says so. The store accepts a name for part of a closed track, and refuses one
  that would put a second Person on a track: every face of the track that already has a
  Person must have the Person being assigned. A track is left out whole while it is still
  being tracked, when one of its faces has another Person or a disposition, when one of
  its faces belongs to another group, when the operator excluded one of its faces from
  the chosen Person, and when the operator left one of its listed faces out. A single
  face the operator excluded from the chosen Person is skipped and reported, not an
  error. The video track corrections of 17.8 need a track that is assigned as a whole or
  not at all, so a track that is named in part is finished or undone first. Ignore and
  Not a face act on the listed faces only. Undoing a naming returns its faces to the
  unassigned
  pool; the next pass groups them again, which need not reproduce the group as it was.
- Likely-Person hint: when the naming control of a group is open, at most five People are
  listed first, ranked by the best exact cosine between the group's exemplars and
  `operator_confirmed` faces of the same model generation at or above the active link
  similarity. Only People the autocomplete filter admits for the typed text are listed,
  under the same catalog-revision fence. Nothing is preselected, no score is shown, nothing
  is written, and without a qualifying face the existing order is used.
- **Match -> Unidentified** shows unnamed groups largest first and ungrouped media, both in
  bounded pages that reach the last row; the group list reads itself again while a pass is
  pending. Ungrouped media are media with at least one face that a pass looked at and left
  in no group because it is too sparse or ambiguous; faces that are named, ignored, not
  eligible, or below the size or quality floor are not listed, and neither is a stored
  video observation that is not an exemplar. Its pages follow each other by continuation,
  in media-key order. A page request of an older view, including the list's own timer read,
  is dropped when the operator pages on. A group that cannot be read stays open with the
  faces left out and the chosen Person, and offers Retry; only a group that no longer
  exists returns to the list. A preview of a group whose face count changed since it was
  shown is not offered for confirmation: the group is shown again first. Face-crop work is
  cancelled when the view is left. Group detail shows face crops weakest match first, all
  selected by default,
  with name-as-new-Person, assign-to-existing-Person, Ignore faces, Not a face,
  open-in-Viewer, and a similar-groups list. Open-in-Viewer is an explicit action on one
  face: its folder opens in a Media tab with that file selected and shown by the Viewer,
  and a file Media cannot show is reported. Opening a similar group keeps the chosen
  Person; nothing else chosen or typed carries from one group to another. Face crops are
  cut off the render thread through the shared thumbnail engine and cached as regenerable
  files: a still face from its stored source rectangle, oriented afterwards, and a video
  face from the exact decoded frame its observation names (presentation timestamp, time
  base, and stream) within a bounded decode. A frame that can no longer be decoded exactly
  shows a placeholder, never other pixels. Group views perform no database, filesystem,
  decode, model, or worker-start work on the paint path. Ordinary Media browsing shows no
  group presentation and starts no grouping work, and ordinary `ui_snapshot` refuses a
  frame that shows face crops.
- Model routes: `match_intent` actions `open_groups` and `open_group` with bounded
  offsets (an offset past the end shows the last page), `open_ungrouped`, which takes the
  `next_after` of the page before as `id` and no offset, and `group_request`, which returns
  the complete preview-only batch payload for the next step of one group, sized to fit one
  persisted operation, reading on past members it has to skip. These four routes reject
  every field they do not use. The
  existing `open_media_faces` is the model equivalent of open-in-Viewer;
  `match_batch_correction_preflight` and `match_correction` accept `assign_person`;
  `match_maintenance` accepts the confirmed `regroup_unnamed`;
  `match_status.grouping` reports counts, phase, scan progress, policy version, preset,
  whether a recognition model is active, and the omission probe result without names,
  media keys, crops, vectors, or similarity values. A running GUI owns the store, so
  `match_status` cannot open it then; the terminal receipt of `open_groups` carries the
  same block as `result.grouping`, and there also `worker`: whether the grouping worker
  runs and the closed failure code of its last stop when that was an error. A requested
  pass that cannot run is shown as waiting for an active recognition model, for resume, or
  for a hold, never as running, and no worker is started for it. A worker that stopped
  after repeated errors is shown as stopped, with that code. The receipt of
  `regroup_unnamed` states the row counts that the next pass will remove.
  `facial-cli match_grouping_dry_run` is the read-only calibration route when no GUI owns
  the store, and the `match_maintenance` action `grouping_dry_run` is the same report
  through a running GUI: it groups the indexed library in memory at several link
  similarities and reports, per link similarity, counts and the lowest similarity found
  inside any group, with no name, media key, FaceId, or vector. It reads in bounded
  background database units, writes nothing, and starts no grouping. Through a running GUI
  it does not hold the Match busy state, so naming and corrections stay available while it
  runs, and one runs at a time. It ends with `grouping_dry_run_stopped` on Pause all, on a
  workspace switch, and on shutdown; started while Match is already paused, it runs to its
  end.
