---
file_id: REF-WP-089-MATCH-UNNAMED-FACE-GROUPS-V1
file_kind: refinement
updated_at: "2026-11-27"
---

<topic id="operator-request" status="active" version="1" wp="WP-089" summary="The operator wants Match to behave like the Google/Samsung/Apple people feature, chose face grouping, accepted the five decisions, and started implementation." updated_at="2026-11-26">

## Request

Operator, 2026-11-26, verbatim: "i wanted to take a look at the Match feature we were building, did we finish it? i dont think so. this is a google/samsung/apple face id like feature we can tag faces. can you take a look what we already have built and how its currently works what is missing and what can be improved." After the review the operator selected **Plan face grouping**.

Meaning for this packet: Match must group the faces of one unknown person on its own, show each group as face pictures, and let the operator name a whole group once. The operator approved planning. Later on 2026-11-26, asked "Accept my recommendation on all five WP-089 decisions?", the operator answered verbatim "Accept all five"; the `operator-decisions` topic records each outcome, including the sequencing. The operator then started implementation, verbatim "Start WP-089".

## What this packet is not

It does not turn on automatic recognition, change the WP-082 calibration gate, or make tagged faces teach the strict matcher. Those stay exactly as they are.

</topic>

<topic id="spec-anchors-and-scope-edges" status="active" version="1" wp="WP-089" summary="Existing spec text already expects unnamed grouping; this packet implements it as a persistent, review-only surface inside Match -> Unidentified." updated_at="2026-11-26">

## Spec anchors (specs/app-spec.md)

- 17.1: Match proposes identity, the operator owns identity truth; Match is pull-only in Media; operator truth survives reindex and reclustering.
- 17.4: "Unnamed grouping and known-person assignment use distinct thresholds, top-K exact reranking, runner-up margin, quality/pose gates"; "Exact/perceptual duplicate families contribute at most one unit of clustering density".
- 17.5: sections are People, Suggestions and Unidentified; operator pause stops automatic clustering; every action needs a receipt-backed intent, inspector fixture and Manual route; model and threshold configuration stays out of the normal Match surface.
- 17.6: corrections are previewed, bounded, reversible and never delete media.
- 17.7: rebuild removes machine clusters and preserves operator-owned truth.
- 17.8: a video track counts once for clustering density; context may only reorder review candidates.

## Provenance

`governance/research_person_identity.md` (WP-076) selected incremental grouping in which a face either joins a neighbour's group or forms an unnamed cluster, with operator assignments never overwritten. The Match program update of 2026-08-22 superseded its model, storage and trust choices; the taskboard WP-076 outcome keeps its incremental-clustering finding as provenance. That grouping was never built.

## Scope edges

In scope: a persistent regenerable group store; an incremental background grouping job; Match -> Unidentified as paged groups plus paged ungrouped media; a group detail view with face crops; one new batch action that assigns unassigned faces to a Person; intents, diagnostics, inspector fixtures, Manual, recovery classification.

Out of scope: strict automatic recognition and its calibration; trusted-reference enrollment; the Suggestions view; any SurrealDB engine upgrade; durable face-pair "not the same person" memory (listed as a deferred addition); Media-tab changes.

</topic>

<topic id="current-state-evidence" status="active" version="1" wp="WP-089" summary="Inspected source at commit 32d6195: faces are detected and embedded, nothing groups or suggests them, and the review surfaces are text lists." updated_at="2026-11-26">

## Inspected on 2026-11-26 at commit 32d6195

- `product/src/service.rs:1594-1607`: the Suggest stage calls strict recognition only when `has_active_strict_calibration` is true; otherwise it only advances the cursor. No calibration is active (`governance/validation/wp-082-match-calibration-v1.yaml` status `protocol-defined-results-pending`).
- `product/src/match_store.rs:5974`: `authorize_trusted_reference` has no caller in `service.rs`, `service_match_video.rs`, `api.rs`, `ui.rs`, `main.rs` or `match_editor.rs`; its only callers are test modules.
- `product/src/match_store/clustering.rs:10-43,61-155`: unnamed review takes 1..=256 explicit FaceIds plus caller-supplied model generation, similarity threshold, minimum quality and minimum independent families, and writes nothing. `:156-258` is the eligibility adapter (current generation, active embedding, valid alignment, quality floor, no assignment, no cannot-link, no trusted membership, no disposition, current source).
- `product/src/identity.rs:5196-5275`: `cluster_unnamed_conservative` is deterministic, joins a face only when it matches one representative of every duplicate family in the cluster, honours face-pair cannot-links, and drops clusters below the family floor. It works in memory.
- `product/src/match_store.rs:7575-7661`: `nearest` runs a filtered HNSW query (`vector <|K,EF|> $query AND active = true AND model_generation = $generation`, K clamped to 1000), then exact cosine rerank, and issues a second `EXPLAIN FULL` query on every call. `:10710`: index `match_face_embedding_hnsw_v1` is `HNSW DIMENSION 512 DIST COSINE TYPE F32 EFC 150 M 12`. `:48`: schema version 22.
- `product/src/match_store.rs:4248`: Unidentified is the first 200 media keys in name order with no paging.
- `product/src/ui.rs:12173-12210`: Suggestions renders `candidate <id> · score` text rows and Unidentified renders media-key text rows, each capped at 200, with no images and no actions.
- `product/src/match_store/corrections.rs:253-263`: the batch vocabulary has no action for unassigned faces; `:2281-2283` batch Change person fails with "has no source assignment to change". `:20,:30`: 4096 reversible rows per apply, preview up to twice that.
- `product/src/match_store/recovery.rs:1793-1801`: table `match_machine_cluster` is declared with class `Absent` and partition `MachineClustersAbsent`.
- `product/src/review.rs:795-869`: an existing face-crop tile (face box plus 30 percent margin) used by review montages.
- `product/Cargo.toml:44,88`: `surrealdb =3.2.4` with `kv-surrealkv`, core vendored. `product/vendor/wp087-surrealdb-core-provenance.json` lists the modified upstream files as `src/kvs/tx.rs` and `src/expr/statements/define/index.rs`; neither is vector-search code.

Not inspected: whether the upstream 3.2.4 vector-search defects listed in the research topic reproduce in a Facial store. That is a measurement this packet must make.

</topic>

<topic id="research-basis" status="active" version="1" wp="WP-089" summary="Field systems group only unassigned faces, incrementally, behind a density floor and stricter quality gates; over-merging is the dominant failure; SurrealDB 3.2.4 vector search can omit neighbours." updated_at="2026-11-26">

## Sources checked (2026-11-26)

Read at source level by research agents; the Immich handler and the SurrealDB notes were fetched a second time independently and agreed.

- Immich: per-face incremental handler <https://github.com/immich-app/immich/blob/812e82586442bc612b5c82179383de4b9ae22630/server/src/services/person.service.ts#L462-L730>; defaults <https://github.com/immich-app/immich/blob/812e82586442bc612b5c82179383de4b9ae22630/server/src/dtos/config.dto.ts#L700-L712>; docs <https://docs.immich.app/features/facial-recognition>; tuning guide <https://github.com/immich-app/immich/blob/812e82586442bc612b5c82179383de4b9ae22630/docs/docs/guides/better-facial-clusters.md>; issues <https://github.com/immich-app/immich/issues/27995>, <https://github.com/immich-app/immich/issues/31452>; default-distance change <https://github.com/immich-app/immich/pull/7689>.
- PhotoPrism: <https://github.com/photoprism/photoprism/blob/2927e37f1710e8e65f6cd5fa207ca6672af33ed5/internal/photoprism/faces_cluster.go>, <https://github.com/photoprism/photoprism/blob/261029-963b58c50/internal/ai/face/config.go#L12-L151>, <https://github.com/photoprism/photoprism/blob/2927e37f1710e8e65f6cd5fa207ca6672af33ed5/internal/ai/face/README.md>; issues <https://github.com/photoprism/photoprism/issues/1587>, <https://github.com/photoprism/photoprism/issues/5393>.
- LibrePhotos: <https://github.com/LibrePhotos/librephotos/blob/38c000e5bde3661619ff8272cea9a2715116d6ff/apps/backend/api/faces/classify.py>, <https://github.com/LibrePhotos/librephotos/blob/38c000e5bde3661619ff8272cea9a2715116d6ff/apps/backend/api/faces/clustering_gate.py>, <https://github.com/LibrePhotos/librephotos/blob/38c000e5bde3661619ff8272cea9a2715116d6ff/apps/docs/docs/user-guide/face-recognition.md>.
- Nextcloud Recognize: <https://github.com/nextcloud/recognize/blob/b0ed5eb0dee9422e3f1db2bf7d9dcdd698ac9b30/lib/Service/FaceClusterAnalyzer.php>, <https://github.com/nextcloud/recognize/blob/b0ed5eb0dee9422e3f1db2bf7d9dcdd698ac9b30/CHANGELOG.md>; issues <https://github.com/nextcloud/recognize/issues/475>, <https://github.com/nextcloud/recognize/issues/716>.
- digiKam: no unknown-face grouping in current master <https://invent.kde.org/graphics/digikam/-/tree/master/core/libs/facesengine/recognition>; open wish <https://bugs.kde.org/show_bug.cgi?id=436192>.
- Ente: <https://github.com/ente-io/ente/blob/main/web/packages/new/photos/services/ml/cluster.ts>.
- Apple: <https://machinelearning.apple.com/research/recognizing-people-photos>.
- Algorithms: DBSCAN and HDBSCAN <https://scikit-learn.org/stable/modules/clustering.html>, <https://hdbscan.readthedocs.io/en/latest/prediction_tutorial.html>; Chinese Whispers <https://aclanthology.org/W06-3812.pdf>; approximate rank-order <https://arxiv.org/pdf/1604.00989>; FINCH <https://ar5iv.labs.arxiv.org/html/1902.11266>; graph-neural <https://ar5iv.labs.arxiv.org/html/1904.02749>, <https://ar5iv.labs.arxiv.org/html/2004.00445>.
- Thresholds: <https://www.insightface.ai/guides/choose-face-recognition-model-and-evaluate>, <https://github.com/deepinsight/insightface/tree/master/model_zoo>.
- SurrealDB: <https://surrealdb.com/docs/surrealql/statements/define/indexes>, <https://surrealdb.com/releases/3.2>, <https://surrealdb.com/releases/3.3>, <https://github.com/surrealdb/surrealdb/issues/7423>, <https://github.com/surrealdb/surrealdb/issues/7544>.
- Rust crates (crates.io metadata only, nothing benchmarked): `linfa-clustering`, `petal-clustering`, `hdbscan`, `kodama`, `petgraph`.

Not covered: Reddit searches returned nothing; Hugging Face, Civitai and X were not searched. No first-party description of Google Photos clustering was found.

## Patterns found

1. Cluster only unassigned faces and attach new faces to existing groups; never move an existing group in an incremental pass (Immich, PhotoPrism, Recognize). A full re-cluster is a manual reset everywhere it exists.
2. A density floor before a group exists: Immich `minFaces: 3` counting the face itself; PhotoPrism core 5 then 4; LibrePhotos 2 to 16 by library size.
3. Clustering gates are stricter than detection gates. PhotoPrism detects at 25 px but clusters only at 112 px, the ArcFace template size, and states that detector confidence is a weak quality signal. Ente applies a stricter join threshold to blurry or low-score faces.
4. A revisited noise bucket: Immich defers a non-core face once and a nightly pass retries unassigned faces only when a newer face exists.
5. Thresholds are bound to the embedding model and never carried across models.
6. Apple runs a conservative first pass ("high precision but many, smaller clusters") and a separate later merge pass.
7. Review UI: groups ordered by size, inline naming of a whole group, similar groups shown adjacent, a merge prompt on a duplicate name.

## Failure modes reported in the field

- Sibling, child and lookalike over-merging is the dominant complaint; lowering one global distance is the only remedy offered (Immich #27995, PhotoPrism #1587).
- Two faces in the same photo assigned to one person (Immich #27995). Recognize added a same-file exclusion in 3.1.1.
- Junk mega-clusters that absorb most new faces, attributed to badly encoded partial faces (Recognize #475).
- Resets destroy correction work: an Immich reset unassigns manually corrected machine-detected faces (#31452).
- Rebuilds that renumber groups while the user is labelling (LibrePhotos clustering gate comment).
- Quadratic cost: Recognize about 3.4 GB at 10,000 points; PhotoPrism full scans at about 2.4 million markers (#5393).
- PhotoPrism warns that coverage, cluster count and per-person growth all improve as clusters over-merge, so they cannot tune a threshold.

## Threshold evidence for this embedding family

- Immich on buffalo_l: cosine distance 0.5 (similarity 0.5), three faces; the default was lowered because wrong merges were reported more than duplicates; its guide advises about 0.4 distance (similarity 0.6) for lookalikes.
- InsightFace guide: 1:1 thresholds "land in the 0.30-0.45 cosine range at FMR = 1e-4 to 1e-5", generic to its packs, with the instruction to calibrate per population and never reuse across models.
- Derived by the research agent, not stated by a source: PhotoPrism `arcface_r50` link distance 1.07 Euclidean is about 0.57 cosine distance; LibrePhotos 0.95 Euclidean is about 0.45.
- No source gives a measured false-match rate for w600k_r50 at any threshold. At one million faces there are about 5e11 pairs, so even a 1e-5 false-match rate leaves millions of false pairs: a pairwise threshold alone is not a safe merge rule.

## SurrealDB 3.2.4 vector search

- 3.2.5 (2026-10-05): "Fixed HNSW and DiskANN searches returning fewer than `k` rows, and none at `k=1`"; "Fixed kNN searches leaving out the tenth and later records that share one identical vector"; advises rebuilding vector indexes.
- 3.2.6 (2026-10-18): "Fixed HNSW kNN queries returning fewer than `k` rows while compaction folds a bulk load".
- Issue 7423 (embedded SurrealKV, reported on 3.2.1, still reported on 3.3.4): a filtered KNN "silently drops qualifying nearest neighbors"; the maintainer names the version 4 branch and the next 3.3 patch as fixed, and no 3.2 release. Reported workarounds: run the KNN bare and filter outside it; `REBUILD INDEX`.
- Consequence here: Facial pins 3.2.4 and `nearest` uses the filtered form. Byte-identical duplicate files produce identical vectors, the exact case the 3.2.5 fix covers. A kNN result must be treated as possibly incomplete.

## Reuse opportunities

`cluster_unnamed_conservative` and its eligibility adapter; `MatchStore::nearest`; duplicate and video-track density families; batch correction preview, fence, 4096-row limit and durable undo; the Match background queue, resource governor, holds and database-owner deadline; People paging and intent patterns; the review montage face-crop tile; the shared thumbnail engine and its disk cache; the reserved `match_machine_cluster` recovery slot.

## Rejected options

- HDBSCAN (LibrePhotos, Recognize): not incremental; its own docs say new points should alter the clustering; quadratic memory was reported in the field.
- Chinese Whispers: its author calls the outcome non-deterministic; Facial requires deterministic, reproducible artifacts.
- FINCH: has no distance gate and cannot leave a face ungrouped.
- Rank-order and graph-neural methods: batch pipelines; the graph-neural ones need identity-labelled training data in the same embedding space.
- Plain Immich rule (join the nearest neighbour's person): single-link chaining is how siblings merge, and it gives no same-photo exclusion.
- A cluster centroid as the join target (Apple's running average): spec 17.4 forbids averaging appearances into a centroid for Person matching; bounded exemplars avoid introducing one here.
- A new per-asset job stage: it would change the seven-stage cursor contract that WP-086 and WP-087 proofs are bound to.
- External clustering crates: every one is a batch fit call; none is incremental.
- Automatic merging of groups: a wrong merge is the costliest error; merging stays an operator action.

## Selected approach

An incremental, deterministic, density-based grouping over the existing nearest-neighbour index, using the existing conservative kernel on each seed's bounded neighbourhood, with complete agreement against bounded exemplars to join, same-image exclusion, deferred retries, and operator-reviewed merge hints. Details are in `selected-design`.

</topic>

<topic id="selected-design" status="active" version="1" wp="WP-089" summary="Dedicated resumable grouping job, regenerable group tables, groups shown as face crops in Match -> Unidentified, and one new previewed, reversible batch assign action." updated_at="2026-11-26">

## Grouping policy

A versioned record, `unnamed-grouping-policy-v1`, bound to the model generation and stored on every group row. Provisional values, to be fixed by the calibration step before implementation completes:

| Field | Provisional value | Basis |
|---|---|---|
| Link similarity, Strict preset | 0.60 | Immich lookalike advice |
| Link similarity, Balanced preset | 0.50 | Immich default for the same model family |
| Minimum independent families | 3 | Immich `minFaces` 3, counted in families per spec 17.4 |
| Minimum face box shorter side | 112 source pixels | PhotoPrism cluster size bar; the ArcFace template is 112 px |
| Neighbours per seed | 64 | below the kernel's 256 bound |
| Exemplars per group | 16 | bounds complete-agreement cost |

The operator sees a named preset, never raw numbers, which keeps threshold configuration out of the normal Match surface as spec 17.5 requires. Strict is the default preset and Balanced stays selectable (decision D-089-3).

## Algorithm

1. Eligible faces are those the existing adapter accepts, plus the face-size floor.
2. Faces are processed in ascending FaceId order from a durable cursor.
3. For each seed, fetch neighbours through `nearest`, keep those whose exact cosine is at or above the link similarity, and add byte-identical duplicates by family identity so they never depend on the index.
4. If the seed qualifies for exactly one existing group, meaning it matches every exemplar of that group and shares no image with a member, it joins that group. If it qualifies for more than one, it joins none and a merge hint is recorded between those groups.
5. Otherwise run `cluster_unnamed_conservative` over the seed and its ungrouped eligible neighbours, with same-image pairs passed as cannot-links. A resulting cluster that contains the seed and meets the family floor becomes a new group.
6. A seed that joins nothing is recorded as deferred and retried only after newer eligible faces exist.
7. A group id is a hash of policy version, model generation and founding FaceId. Incremental passes never move or renumber an existing member.
8. A full regroup is an explicit, confirmed maintenance action. It deletes only group rows.

The incremental result can differ from a one-shot result because order matters; the full regroup is the deterministic reference.

## Storage (schema version 23, all regenerable)

`match_machine_cluster` (the name recovery already reserves), `match_machine_cluster_member` keyed by FaceId with an index for weakest-first paging, `match_machine_cluster_link` for merge hints, `match_grouping_deferred`, and one `match_grouping_state` row holding policy, cursor, counters and the last omission probe. Recovery reclassifies the reserved slot from `Absent` to regenerable: rebuild removes these rows, clear-all removes them, identity export excludes them.

## Job

A dedicated grouping job in the Match service, not a new per-asset stage. It is queued when an index job settles or ends partial, and after a correction frees faces. One safe unit is one seed: one neighbour query, one kernel call, one atomic write, inside the existing 2,000 ms limit. It runs in the Background class under the Match governor, uses the background database lane, and obeys operator pause and every transient hold. Neighbour queries inside a run verify the query plan once per run, not once per call.

## Naming a group

New closed batch action `batch_assign_person`: unassigned faces to one target Person as `operator_confirmed` in Unsorted, with evidence source `operator_group_assignment_v1` plus the group id and policy version. It reuses the existing preview, exact fences, 4096-row limit and durable undo. A group larger than one batch is applied in successive previewed batches with visible progress, each with its own undo. It never authorizes a trusted reference.

## Likely-Person hint (decision D-089-4)

When a group's naming control is open, up to five likely People are listed first in the existing Person autocomplete; every other row keeps the existing alphabetical order.

- Source: for each of the group's bounded exemplars, one `nearest` query in the same model generation. A neighbour counts only when its exact cosine is at or above the active link similarity and its face carries an `operator_confirmed` assignment. `committed_strict_automatic` and `suggestion` rows never count.
- Rank: People by their best exact cosine, ties by Person id. A Person is listed only if the autocomplete's own substring filter admits it for the typed text, under the same catalog-revision fence. With no qualifying face the existing order is used unchanged.
- Limits: at most 16 neighbour queries per opened group, run off the paint path on the background database lane, cancelled when the group view closes, never retried on a timer.
- Display order only: nothing is preselected, no score or badge is shown, nothing is written, and neither strict recognition nor trusted-reference authorization ever reads it. Naming still goes through the same preview and undo.
- Spec: 17.4 gains one sentence at implementation start stating that operator-confirmed faces may order the naming list for an unnamed group as display order only, and are never recognition evidence, trusted exemplars, or assignment input. The operator approved that wording change with D-089-4.
- An index omission can only hide a hint; it cannot produce a wrong one, because every listed Person passed the exact cosine check.

## Operator surface (Match -> Unidentified)

- Unnamed groups, largest first, paged like People. Each row shows a cover face crop, face count and media count.
- Ungrouped media, paged, replacing the fixed 200-row list.
- Group detail: a virtualized grid of face crops ordered weakest match first, all selected by default, deselect to leave a face behind. Actions: name as a new Person, assign to an existing Person through the existing autocomplete with likely People listed first and no preselected result, Ignore faces, Not a face, open a face in the Viewer. Similar groups are listed for adding to the same naming action.
- Face crops are cut off the render thread through the shared thumbnail engine and cached with the other thumbnails as regenerable files. Rebuild and clear-all purge them. Ordinary `ui_snapshot` already refuses sensitive Match frames.
- Faces left behind stay in the group or in Ungrouped. Nothing is deleted.

## Model routes

`match_intent` gains `open_groups`, `open_group`, `open_ungrouped` with bounded offsets; `match_batch_correction_preflight` and `match_correction` gain the assign action; `match_maintenance` gains the confirmed regroup; `match_status` gains a redacted `grouping` object with counts, cursor progress, policy version and the omission probe result.

## Index trust

Each run checks a bounded deterministic sample: an exact scan over a bounded subset of embeddings must not find an in-threshold neighbour that the index query omitted. A failure sets `index_omission_suspected` in status and the Manual gives the recovery route. The job never rebuilds the index on its own.

</topic>

<topic id="operator-decisions" status="active" version="4" wp="WP-089" summary="Eight operator decisions: D-089-1 to D-089-5 accepted on 2026-11-26, D-089-6 to D-089-8 on 2026-11-27. D-089-7 was reopened because its question stated a false track size and was decided again the same day: option A. Implementation started on 'Start WP-089'." updated_at="2026-11-27">

## Outcome

Decided 2026-11-26. Asked "Accept my recommendation on all five WP-089 decisions?", the operator answered verbatim "Accept all five". The packet's `operator_decisions_required` list is the authoritative record. The answer decides these five questions. Implementation started on the separate instruction "Start WP-089". Decisions D-089-6, D-089-7 and D-089-8 were opened on 2026-11-27 while the source was written and reviewed, and decided the same day: the operator answered verbatim "Accept D-089-6, D-089-7 and D-089-8".

## Decisions

- **D-089-1, default policy for grouping. Decided: approved.** WP-086 limited clustering to explicitly selected faces with caller-supplied thresholds and no defaults. Whole-library grouping gets a versioned default preset, superseding that limit for this surface only; the explicit review form stays as it is.
- **D-089-2, sequencing. Decided: before.** This packet is implemented before the final WP-087 release proof, because that proof is bound to final source and has not run yet, so grouping afterwards would force a second full release cycle. Rejected alternative: release Match first and add grouping after.
- **D-089-3, default preset. Decided: Strict.** The operator prefers unidentified faces over false positives. Balanced stays selectable; it gives fewer and larger groups with more wrong merges to catch.
- **D-089-4, likely-Person hint. Decided: add it.** When a group is opened, likely People are listed first in the Person autocomplete by closeness to that Person's operator-confirmed faces. It is display order only and writes nothing. It uses confirmed faces that are not trusted references, which spec 17.4 does not currently describe, so the 17.4 wording change is approved with it. Design: `selected-design`, Likely-Person hint.
- **D-089-6, acceptance wording. Decided: both corrections accepted.** Grouping writes no operator truth but has to read it to know that a face is unassigned, and the likely-Person hint reads confirmed assignments. An incremental pass moves or renumbers no member; it removes a member only when the face is no longer eligible or its group has fallen below the density floor.
- **D-089-7, video faces. Decided again on 2026-11-27: option A, a track may span several steps.** The first question said that a track holds at most 18 stored faces. That was wrong and was the model's error: a track keeps one stored face per 500 ms, up to 600, and one stored operation holds about forty assignments. The operator was told so, was given four options, and answered verbatim "A: across steps". A video face stands for its closed track; one confirmed naming applies every stored face of the track over as many steps as it needs; the track is partly named only while the naming is in progress or after one that was stopped or failed; the store accepts part of a closed track and refuses a second Person on a track. Rejected: name only the listed faces; one compact stored operation per track, which changes the stored correction format; leave out tracks longer than one operation.
- **D-089-8, naming in steps. Decided: confirmed.** One confirmation applies exactly the previewed faces, at most 1,024, as successive size-bounded operations, each checked against the store again and each durably undoable, with one Undo in the view. Rejected alternative: one confirmation per operation, about 25 for 1,000 faces.
- **D-089-5, strength of a bulk name. Decided: `operator_confirmed`.** Naming a group writes `operator_confirmed` assignments with evidence source `operator_group_assignment_v1`, so they can be found and undone later. Rejected alternative: a weaker new state, which would ripple through every Match contract.

</topic>

<topic id="red-team" status="active" version="1" wp="WP-089" summary="The dangerous failure is a wrong bulk name becoming operator truth; controls are conservative joining, weakest-first review, provenance and undo." updated_at="2026-11-26">

## Risks, failure scenarios, minimum controls

| Risk | Scenario | Minimum control |
|---|---|---|
| Wrong bulk name | Two siblings sit in one group and the operator names 400 faces without looking | Complete agreement against exemplars; Strict default; weakest-first grid; exact preview; group-assignment evidence source; durable undo per batch |
| Same-photo merge | Two people in one photo land in one group | Same-image pairs are cannot-links in the kernel; tested |
| Chaining | A blurry bridge face joins two people | No single-link joins; ambiguous seeds join nothing; face-size floor |
| Junk mega-group | Partial or tiny faces collect and absorb new faces | Face-size and quality floors apply to joining, not only seeding; a join needs every exemplar |
| Duplicate inflation | 500 copies of one image fake a dense group | Density counted in duplicate families and video tracks |
| Lost work | A regroup or rebuild changes named people | Assigned faces are ineligible; regroup deletes only group rows; tested against a populated store |
| Renumbering | Groups shift while the operator is naming | Group id is derived from the founding face; incremental passes never move members |
| Silent index omissions | The pinned engine omits neighbours and one person fragments | Exact rerank; family propagation; deferred retries; omission probe; no auto-rebuild |
| Fragmentation | Strict joining yields many small groups per person | Similar-groups list; naming several groups in one action; Balanced preset available |
| UI stall | A 5,000-face group or 10,000 groups slows the frame | Virtualized grids; bounded pages; no database, filesystem or decode on the paint path; frame-time fixture |
| Starved playback or thumbnails | Grouping competes with visible work | Background class; governor leases; one seed per safe unit; holds stop admission within 250 ms |
| Privacy leak | Face crops appear in logs, receipts or snapshots | Counts-only status; crops only in the regenerable cache; sensitive-capture refusal; synthetic fixtures |
| Stale proofs | Grouping lands in files WP-086 and WP-087 proofs depend on | Decided by D-089-2: this packet lands before the final WP-087 release proof, which then runs once on source that includes grouping; earlier component proofs bound to older source are not reused as release evidence |
| Misleading hint | The first likely Person is a lookalike and the operator names the group as that Person | Nothing preselected; no score shown; same exact preview and undo; the hint is never read by strict recognition or trusted-reference authorization |
| Threshold false confidence | The provisional numbers are treated as measured | Calibration dry run on the operator library is an acceptance item; no error-rate claim without it |

</topic>

<topic id="roi-additions" status="active" version="1" wp="WP-089" summary="Cheap additions that ride on the same code, and work deliberately left for later." updated_at="2026-11-26">

## Included because the area is already open

- Paged Ungrouped media in place of the 200-row cap; same query and view.
- Similar-groups list from the merge hints the algorithm already records.
- Query-plan verification once per run in `nearest` callers; halves grouping query load and is reusable by strict recognition.
- Omission probe; also tells the operator whether the trusted index used by strict recognition can be believed.
- Face-crop cache; later reusable by Suggestions, People and the Edit faces list.
- Evidence source on bulk names; enables a later "review faces named by group" filter.
- Likely-Person hint (decision D-089-4); reuses the neighbour query and the group's exemplars, and saves typing a name for every group of an already named Person.

## Deferred, not in this packet

- Durable face-pair "not the same person" memory. Trigger: operators repeatedly deselect the same faces.
- Name suggestions from folder or file names; context is review-only under spec 17.8.
- Visual review in Suggestions; it belongs to strict recognition.
- Engine upgrade past 3.2.4; owned by the WP-087 engine-candidate evaluation.

</topic>

<topic id="implementation-steps" status="active" version="1" wp="WP-089" summary="Ordered steps inside this packet; not separate status-bearing units." updated_at="2026-11-26">

## Order of work

1. Write spec section 17.10 and the approved 17.4 hint sentence from the decisions recorded on 2026-11-26.
2. Calibration dry run: a read-only command that groups the operator's indexed library at several link similarities and reports counts only (groups, size histogram, families, lowest in-group similarity, omission probe). Fix the policy values from it.
3. Store: schema 23 migration, group tables, state row, recovery reclassification, rebuild and clear-all coverage.
4. Grouping engine: eligibility with the face-size floor, same-image cannot-links, bounded-exemplar joins, family propagation, deferral, merge hints, deterministic ids.
5. Job: queueing, safe units, governor and holds, restart cursor, status object.
6. Batch assign action with preview, fences, undo and the evidence source.
7. Face-crop jobs in the thumbnail engine with cache purge on rebuild and clear-all.
8. Unidentified surface, group detail, likely-Person hint, intents, inspector fixtures.
9. Manual, topology, spec synchronisation; focused tests during work; full suite once at the packet boundary; independent adversarial review.

## Validation plan

Focused tests for every control in the red-team table; the calibration dry-run report; deterministic inspector fixtures with direct PNG review; a background-safe live walkthrough driven only by intents and the Manual; safe-unit, hold-cutoff and frame-time measurements under the WP-087 benchmark protocol; recovery drills proving rebuild and clear-all remove group rows and crops while operator truth is unchanged; governance parsing; one full Cargo suite at the packet boundary; independent adversarial review. The packet's `validation` list is the authoritative version.

## Files

`product/src/match_store.rs`, `product/src/match_store/clustering.rs`, `product/src/match_store/corrections.rs`, `product/src/match_store/recovery.rs`, `product/src/match_store/exchange.rs`, `product/src/identity.rs`, `product/src/service.rs`, `product/src/api.rs`, `product/src/match_editor.rs`, `product/src/media_thumbs.rs`, `product/src/ui.rs`, `product/src/ui_inspect.rs`, `product/docs/MANUAL.md`, `specs/app-spec.md`, `topology.yaml`.

Added during implementation: `product/src/match_store/grouping.rs` (engine, job state machine, schema), `product/src/match_store/grouping/pages.rs` (pages, naming hint, status, dry run), `product/src/match_store/grouping/tests.rs`, `product/src/service_match_groups.rs` (worker and service routes), `product/src/ui_match_groups.rs` (Unidentified surface and fixtures), and `product/src/lib.rs` (CLI usage and the short dry-run command). `clustering.rs`, `identity.rs` and `match_editor.rs` were read and reused but not changed.

</topic>

<topic id="as-built-notes" status="active" version="3" wp="WP-089" summary="Where the source differs from selected-design, what the static review, compiling, testing, rendering and the boundary review found and what was fixed, and what is still unproven. Calibration on the operator library and decision D-089-7 are open." updated_at="2026-11-27">

## State on 2026-11-27

All planned source is written and has been through an independent static review and, on tested source, an independent boundary review by three read-only reviewers whose confirmed findings are fixed. The operator allowed the locked crates that were missing from the local Cargo cache to be fetched. The library, both binaries and every test target compile through the guarded wrapper, with no warning in this packet's lines. The 58 focused tests pass, and the inspector passes every Match preset. A background-safe live walkthrough was done on an empty scratch workspace. The whole library test target passed, before the boundary review, except two tests that the last commit left failing. Not done yet: the calibration dry run and a walkthrough with real groups, which need an operator photo folder; the timing measurements under the WP-087 protocol; the full suite at the packet boundary; and a second review of the changes made after the boundary review. Spec 17.10 states the as-built behaviour; this topic explains the differences from `selected-design`.

## Differences from selected-design

| Planned | As built | Reason |
|---|---|---|
| Neighbours through `MatchStore::nearest` | An unfiltered nearest-neighbour query on the same index with K = 2 x 64 + 2, then model generation and active state checked on the returned rows, then exact cosine | The filtered form is the one upstream reports as dropping neighbours (issue 7423). The omission probe measures both forms. |
| Evidence source plus group id and policy version on the assignment | Provenance `operator_group_assignment_v1` only | Group ids and policy are regenerable; writing them into operator truth would leave dangling references after a regroup and would change the closed exchange format. |
| One batch action bounded by the 4,096-row limit | One confirmation applied as successive steps of a few dozen faces | One stored correction operation is limited to 32,768 serialized bytes, which about forty assignments reach. A batch sized by rows previews as applicable and fails at apply. Decision D-089-8. |
| The batch takes the group's selected members | A confirmation takes exactly the previewed faces, at most 1,024 | A face that joins the group while the steps run must not be named unseen, and a previewed face must still be named when a concurrent pass released it. |
| Naming assigns the listed faces | A video face is named with every stored face of its closed track, over as many steps of one confirmation as the track needs; the faces the group lists come last | The track corrections need a track that is wholly unassigned or wholly assigned to one Person, and a track holds far more faces than one stored operation. Decision D-089-7, option A. |
| Neighbours: the 64 nearest rows | The 64 nearest eligible rows, after every returned row at or above the link similarity was checked | Named, ignored or low-quality neighbours crowded out the faces and groups a seed could reach. Boundary review. |
| Faces of a video are grouped as they are stored | Faces of a track that is still being followed wait, unrecorded, until the track is closed | The time range of an open track is not final, so it could later overlap a face it was grouped with. Boundary review. |
| Counts by counting the tables | The state row keeps the four row counts; every writer changes them in its own transaction | A count over a whole table on every status and list read is not bounded and, timed out, would be treated as an unknown write. Boundary review. |
| Regroup deletes the group rows | Regroup writes one state row; the next pass removes the rows in bounded pages | Four whole-table deletes in one transaction could outlast the database deadline. Boundary review. |
| Ungrouped media: every media with an unassigned face in no group, by offset | Media with an eligible face that a pass left in no group, read through an index on the deferral records, by continuation | The first form scanned and sorted the face table and listed ignored faces and every video with an unnamed stored observation. Boundary review. |
| A pending pass continues whenever a hold ends | Only once this session armed grouping: a trigger, opening Match -> Unidentified, Resume all, or a per-job resume | A video ending in Media must start no grouping work. Boundary review. |
| Similar groups added to the same naming action | Opening a similar group keeps the chosen Person; each group has its own preview and confirmation | One multi-group action would hide which group a wrong face came from. |
| Six policy values | Also minimum quality 0.70 and at most three retries | The eligibility adapter needs a quality floor; an unbounded retry would rescan the same faces in every pass. |
| One safe unit is one seed | One seed, one bounded page of a phase, or one bounded read of further video tracks | Whole-table deletes and counts, and a seed whose neighbours span many video tracks, could each outlast the 2,000 ms unit. |
| Incremental passes never remove a member | A pass prunes members that are no longer eligible and dissolves a group that fell below the density floor | A named face has to leave its group, and a group left with one or two photos would accept a face on a single agreement. Decision D-089-6. |
| Queued when an index job settles | Queued when an index worker stops for a job that analysed something, also failed, cancelled or paused; first and interrupted passes start when Match -> Unidentified is opened | A job that fails or is cancelled still leaves analysed faces. Store initialization is lazy and is reached from Media, so it must not start grouping. |

## What the static review changed

Three read-only reviewers read the store, the service and API, and the view and thumbnail code against spec 17.10. The packet notes of 2026-11-27 list every fixed finding. The ones that changed behaviour, not just robustness:

- Video faces show a crop of the exact stored frame instead of a placeholder, and the decode is time-bounded.
- A still crop is cut in stored source coordinates and oriented afterwards; cropping the oriented picture showed the wrong region of every rotated photo.
- Group detail has open-in-Viewer (right-click), and reports when Media cannot show the file.
- Naming runs in size-bounded steps under one confirmation, keeps the faces the operator left out, and cannot apply a preview of an older selection.
- The group list refreshes while a pass runs and has an explicit refresh; a failed load is shown and not retried in a loop.
- Grouping no longer starts from Media browsing or read-only commands, and a grouping unit that waits behind foreground work no longer quarantines Match.

## What compiling, testing and rendering found

- One compile error: the Viewer face panel did not list the new naming action.
- The stored schema did not allow the `reset` phase, so every grouping pass failed at its first write. This failed 22 of the first 42 focused tests.
- With a naming preview open the face grid shrank to one row, and for a group larger than one confirmation no face was visible. A preview now replaces the choosers.
- The group list and the ungrouped list told the scroller a row height smaller than the rows they drew, so the last rows of a full page could not be scrolled into view. Row heights are now computed from what is drawn, the group list is a grid of fixed cells, and two inspector presets scroll a full page to its end.
- At a 28 point font the controls above the faces filled the window. They now scroll on their own; two rows of faces and the paging row keep their room.
- The WP-086 track corrections Reassign, Remove, Ignore and Not a person pass the faces of a track to the batch planner in time order, which the planner refuses unless the ids happen to be sorted. Not changed by this packet; an operator decision is open.
- Store opening failed in several runs with a schema-definition timeout. Measured cause: the first schema transaction of a new store takes under one second on the idle project drive, a single hard disk, and exceeds its two-second database deadline when other software is using that disk; processor load was low and no other compiler ran. A new store now defines the grouping tables in a second transaction, so this packet no longer lengthens the first one. The deadline itself predates this packet and is unchanged.

## What the boundary review changed

Three independent read-only reviewers read the finished source against spec 17.10. Each finding was checked against the code before anything was changed; the packet notes of 2026-11-27 list them all, with the ones left as they are and why. Beyond the table above:

- A track that cannot be read is remembered for the seed, so it cannot stall a pass.
- The recount after a face leaves a group reads only the leaving faces and the members that share their file content.
- A group that loses exemplars takes other members in their place, and is dissolved when it still spans too few families.
- A correction that takes a face out of its group without giving it a Person, such as a video track split, queues the next pass in its own transaction. Identity import, rollback, restore and the cancel of a job without a running worker queue one too.
- The dry run through the GUI no longer holds the Match busy state and can be stopped by Pause all, a workspace switch or shutdown.
- A naming step that the busy pipeline turns away is offered again; a lost step ends the run instead of leaving it waiting forever.
- Undo names the action it reverses, drops a step the store refuses, keeps a step whose outcome is unknown, and is emptied by Clear all, import, rollback and restore.
- A group that cannot be read stays open; a preview of a group that changed since it was shown is not offered.
- The group routes reject fields they do not use; the live status and the group list show a worker that stopped on an error.

One finding was not a defect: a one-face naming without confirmation was already refused at apply.

## Decisions of 2026-11-27 and known limits

- D-089-6, decided: the acceptance wording for reads and for removing members is the corrected one.
- D-089-7, decided again as option A and built: a video face is named with every stored face of its closed track, over several steps. The batch plan accepts part of a closed track and refuses a second Person on a track. The selection orders a track so that the faces its group lists come last, passes over faces that already have the chosen Person, and leaves a track out whole when it is open, holds another Person or a disposition, is shared with another group, is excluded from the chosen Person or is partly deselected. A run that ends inside a track says so. Ignore and Not a face still act on the listed faces only.
- D-089-8, decided, built before: one confirmation, many size-bounded steps.
- A track keeps one stored face per 500 ms, up to 600. An earlier version of this line said that finalized tracks keep at most 18 stored faces; that was false. A naming that is stopped or fails inside a track leaves it named in part until the operator finishes or undoes it; the Viewer's track corrections refuse such a track meanwhile. A track longer than the 1,024 faces of one confirmation needs a second confirmation.
- A video face crop comes from the Match decoder's frame, at most 640 pixels on its longer side, and each uncached one starts one FFmpeg process on the single video thumbnail worker.
- Ungrouped media pages report `has_more` and `next_after` and no total. A face appears there once a pass has looked at it. Faces below the size or quality floor are not listed.
- The track toggle in a group covers the shown page only.
- Undoing a naming does not put the faces back into their group; the next pass groups them again and may group them differently.
- New-group members are compared with one representative per density family, as the shared conservative kernel does.
- A read that outlives its database deadline is tagged as an unknown commit outcome by the database client of an earlier packet, which raises the recovery hold. No grouping read scans or counts a table any more; the tagging itself is unchanged and reported to the operator.
- Only the eight best candidate groups of a seed are compared, and a group with more than 256 faces from one media file takes no more from that file.
- The grouping preset lives in regenerable state and returns to Strict after rebuild or clear.
- The view's Undo covers the namings of the current session; after a restart each step is undone through Edit faces or the model route.
- The other batch corrections share the 32,768-byte operation limit and still preview by rows only. That predates this packet and is not changed by it.
- Unmeasured: unit times against 2,000 ms, the 250 ms cutoff, frame times on the large fixtures, how long the service mutex is held for one naming step, and whether the pinned engine serves the scan and member queries from their indexes.

</topic>
