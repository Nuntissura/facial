//! WP-089: Match -> Unidentified as unnamed face groups.
//!
//! Draw code never touches the database, the filesystem, a decoder, or a
//! worker. It reads cached JSON projections and enqueues deferred actions;
//! the update lifecycle runs those after rendering on background threads.
use super::*;
use crate::media_thumbs::{ThumbCrop, ThumbKey, ThumbPriority, ThumbVideoFrame, FACE_CROP_MARGIN};

const GROUP_PAGE: usize = 64;
const MEMBER_PAGE: usize = 256;
const UNGROUPED_PAGE: usize = 256;
/// Edge of a group's cover in the group grid.
const GROUP_COVER_SIZE: f32 = 64.0;
/// Width of the counts beside a cover, in body text heights.
const GROUP_CELL_TEXT_EMS: f32 = 9.5;
const FACE_TILE_SIZE: f32 = 72.0;
const FACE_TILE_GAP: f32 = 6.0;
const FACE_CROP_EDGE: u16 = 128;
const EXCLUDED_LIMIT: usize = 1024;
/// How often the group list is read again while a grouping pass is pending.
const GROUPS_POLL: std::time::Duration = std::time::Duration::from_secs(2);
/// Re-read interval while a requested pass waits for a model, pause or hold.
const GROUPS_WAIT_POLL: std::time::Duration = std::time::Duration::from_secs(10);
/// How long Media may take to show the file a group face asked for.
const MEDIA_REVEAL_WAIT: std::time::Duration = std::time::Duration::from_secs(20);
/// Namings of this session that stay available to Undo.
const UNDO_RUNS_KEPT: usize = 16;
/// How often a step that the busy correction pipeline turned away is built
/// and offered again before the run stops.
const RUN_BUSY_RETRIES: u32 = 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum MatchGroupsView {
    #[default]
    Groups,
    Group(String),
    Ungrouped,
}

/// Off-render work whose result is published to the Unidentified view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum MatchGroupWork {
    Groups,
    Detail(String),
    Ungrouped,
    Likely(String),
    Autocomplete {
        cluster_id: String,
        sequence: u64,
    },
    /// The exact faces one confirmation would cover, with its first step.
    Plan {
        cluster_id: String,
        sequence: u64,
    },
    /// The next step of a confirmed run.
    Step {
        sequence: u64,
    },
    CreatePerson(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunPhase {
    /// The next step is being built off the render thread.
    Planning,
    /// A step waits for the correction pipeline to be free.
    Ready,
    /// A step was submitted; its terminal receipt is awaited.
    Applying,
}

/// One operator confirmation applied as successive operations. Naming and
/// ignoring take exactly the faces that were previewed, a few dozen at a
/// time because one stored operation is bounded in size. Undo takes the
/// operations of one such run, newest first.
struct MatchGroupRun {
    undo: bool,
    cluster_id: String,
    action: String,
    target: Option<(String, String)>,
    /// Faces still to apply, in the order of the preview: exactly those
    /// the operator previewed.
    remaining: Vec<String>,
    /// The video track of every previewed video face.
    track_of: BTreeMap<String, String>,
    /// Video tracks of which this run has named at least one face.
    named_tracks: BTreeSet<String>,
    /// Operations still to undo; the last one is next.
    undo_queue: Vec<String>,
    total: usize,
    done: usize,
    skipped: usize,
    /// Operation ids this run applied, oldest first.
    operations: Vec<String>,
    step_faces: Vec<String>,
    /// Operation id the step in flight will have if it is applied.
    step_operation: Option<String>,
    ready: Option<Box<crate::api::MatchCorrectionRequest>>,
    /// Intent id of the submitted step, to recognise its terminal receipt.
    action_id: Option<String>,
    phase: RunPhase,
    /// The operator asked to stop after the step in flight.
    stop: bool,
    /// Steps in a row that the busy correction pipeline turned away.
    busy_retries: u32,
    /// For an undo: what the run being undone did, in the operator's words.
    undo_label: String,
    sequence: u64,
}

/// One finished run of this session that Undo can reverse.
#[derive(Clone, Debug, PartialEq, Eq)]
struct UndoRun {
    /// What the run did, for the Undo button.
    label: String,
    /// Operations it applied, oldest first.
    operations: Vec<String>,
}

/// Projection a receipt-backed intent hands to the Unidentified view.
pub(super) enum MatchGroupViewUpdate {
    Groups(serde_json::Value),
    Group(String, serde_json::Value),
    Ungrouped(serde_json::Value),
}

/// Transient view state. Group truth lives in the store and is regenerable.
#[derive(Default)]
pub(super) struct MatchGroupsUi {
    pub(super) view: MatchGroupsView,
    /// Inspector only: show the end of the current page, which proves that
    /// its last row can be scrolled into view.
    debug_scroll_to_end: bool,
    /// Bumped on every navigation so late results of an older view are dropped.
    generation: u64,
    groups: serde_json::Value,
    groups_loading: bool,
    /// The last load failed; it is not retried until the operator asks.
    groups_failed: bool,
    /// When the list was last requested, for the pending-pass refresh.
    groups_requested_at: Option<std::time::Instant>,
    groups_offset: usize,
    detail: serde_json::Value,
    detail_loading: bool,
    /// The last read of the open group failed for a reason other than the
    /// group being gone. It is not retried until the operator asks.
    detail_failed: bool,
    detail_offset: usize,
    /// Faces the operator deselected; everything else in the group is selected.
    excluded: BTreeSet<String>,
    ungrouped: serde_json::Value,
    ungrouped_loading: bool,
    ungrouped_failed: bool,
    /// Continuation the shown ungrouped page starts after; empty for the
    /// first page.
    ungrouped_after: String,
    /// Continuations of the pages before it, for Previous media.
    ungrouped_trail: Vec<String>,
    /// Whether Match -> Unidentified was shown on the last frame.
    surface_shown: bool,
    name_query: String,
    autocomplete: serde_json::Value,
    autocomplete_sequence: u64,
    autocomplete_loading: bool,
    likely: Vec<String>,
    likely_for: Option<String>,
    likely_loading: bool,
    /// Explicitly chosen target Person (id, display name). Never inferred.
    target: Option<(String, String)>,
    plan: serde_json::Value,
    plan_loading: bool,
    plan_error: Option<String>,
    /// Bumped whenever the selection, the target, or the typed name changes
    /// and on every preview request, so a preview of an older selection is
    /// never adopted.
    plan_sequence: u64,
    /// The confirmed naming, ignore, or undo that is being applied in steps.
    run: Option<MatchGroupRun>,
    run_sequence: u64,
    /// The runs applied in this session, oldest first.
    undo_runs: Vec<UndoRun>,
    /// What the last run did.
    note: Option<String>,
    /// A face whose file Media was asked to show: its media key and when.
    media_reveal: Option<(String, std::time::Instant)>,
    preset_choice: Option<String>,
    regroup_confirm: bool,
    error: Option<String>,
}

impl MatchGroupsUi {
    /// Empty view state for another workspace. Only the counters that tell
    /// an old result from a current one are carried on, each moved past
    /// every value handed out so far.
    pub(super) fn fresh(&self) -> Self {
        Self {
            generation: self.generation.wrapping_add(1),
            autocomplete_sequence: self.autocomplete_sequence.wrapping_add(1),
            plan_sequence: self.plan_sequence.wrapping_add(1),
            run_sequence: self.run_sequence.wrapping_add(1),
            ..Self::default()
        }
    }
}

fn json_usize(value: &serde_json::Value, pointer: &str) -> usize {
    value
        .pointer(pointer)
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .unwrap_or(0)
}

fn group_action_label(action: &str) -> &'static str {
    match action {
        "assign_person" => "Name",
        "ignore_face" => "Ignore faces",
        "not_a_face" => "Not a face",
        _ => "Correction",
    }
}

fn group_wire_action(action: &str) -> Option<crate::api::MatchCorrectionAction> {
    use crate::api::MatchCorrectionAction as Action;
    match action {
        "assign_person" => Some(Action::AssignPerson),
        "ignore_face" => Some(Action::IgnoreFace),
        "not_a_face" => Some(Action::NotAFace),
        _ => None,
    }
}

/// One step of a run: the exact request for the next faces of `allowed`,
/// in its order, that fit one stored operation and, for a batch, its exact
/// preview. Runs off the render thread.
fn match_group_step(
    service: &FacialService,
    cluster_id: &str,
    allowed: &[String],
    action: crate::api::MatchCorrectionAction,
    target_id: Option<&str>,
) -> Result<serde_json::Value, String> {
    let mut step = service.match_group_correction_request(
        cluster_id,
        crate::match_store::GroupSelectionScope::Only(allowed),
        action,
        target_id,
    )?;
    if step["requires_batch_preflight"] == true {
        let request: crate::api::MatchCorrectionRequest =
            serde_json::from_value(step["request"].clone()).map_err(|error| error.to_string())?;
        step["preview"] = service.match_batch_correction_preflight(&request)?;
    }
    Ok(step)
}

/// The confirmed request of one built step. A batch carries its exact
/// preview, whose arithmetic and inventory are validated again here.
fn confirmed_group_request(
    step: &serde_json::Value,
) -> Result<crate::api::MatchCorrectionRequest, String> {
    let mut request: crate::api::MatchCorrectionRequest =
        serde_json::from_value(step["request"].clone()).map_err(|error| error.to_string())?;
    if step["requires_batch_preflight"] == true {
        let preview: crate::match_store::BatchCorrectionPreview =
            serde_json::from_value(step["preview"].clone()).map_err(|error| error.to_string())?;
        validate_batch_correction_preview(&preview)?;
        if !preview.within_limit {
            return Err("the step exceeds the reversible-row limit".to_string());
        }
        if preview.face_ids != request.face_ids {
            return Err("the step preview does not cover the requested faces".to_string());
        }
        request.operation_id = Some(preview.preview_id.clone());
        request.batch_preview = Some(preview);
    }
    request.confirmed = true;
    Ok(request)
}

fn json_string_list(value: &serde_json::Value) -> Vec<String> {
    value
        .as_array()
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Receipt-safe group list: ids and counts, never crops or source paths.
pub(super) fn match_groups_receipt(page: &serde_json::Value) -> serde_json::Value {
    let rows = page["rows"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| {
                    serde_json::json!({
                        "cluster_id": row["cluster_id"],
                        "face_count": row["face_count"],
                        "media_count": row["media_count"],
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    serde_json::json!({
        "navigation": {
            "action": "open_groups",
            "applied_offset": page["offset"],
            "page_limit": page["limit"],
        },
        "total_groups": page["total_groups"],
        "total_grouped_faces": page["total_grouped_faces"],
        "preset": page["preset"],
        "policy_version": page["policy_version"],
        "pending": page["pending"],
        "model_ready": page["model_ready"],
        "worker": page["worker"],
        "rows": rows,
    })
}

/// Receipt-safe group detail: stable ids and fences, never crops or paths.
pub(super) fn match_group_receipt(detail: &serde_json::Value) -> serde_json::Value {
    let strip = |rows: &serde_json::Value, keys: &[&str]| {
        rows.as_array()
            .map(|rows| {
                rows.iter()
                    .map(|row| {
                        serde_json::Value::Object(
                            keys.iter()
                                .map(|key| ((*key).to_string(), row[*key].clone()))
                                .collect(),
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    serde_json::json!({
        "navigation": {
            "action": "open_group",
            "applied_offset": detail["offset"],
            "page_limit": detail["limit"],
        },
        "cluster_id": detail["cluster_id"],
        "face_count": detail["face_count"],
        "media_count": detail["media_count"],
        "catalog_revision": detail["catalog_revision"],
        "rows": strip(
            &detail["rows"],
            &[
                "face_id",
                "face_revision",
                "media_key",
                "media_fingerprint",
                "track_id",
            ],
        ),
        "similar": strip(&detail["similar"], &["cluster_id", "face_count", "media_count"]),
    })
}

/// Receipt-safe ungrouped page: paging facts only.
pub(super) fn match_ungrouped_receipt(page: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "navigation": {
            "action": "open_ungrouped",
            "applied_after": page["after"],
            "page_limit": page["limit"],
        },
        "rows_on_page": page["media_keys"].as_array().map_or(0, Vec::len),
        "has_more": page["has_more"],
        // Pass this as `id` to `open_ungrouped` for the next page.
        "next_after": page["next_after"],
    })
}

impl FacialApp {
    /// The selection, the target, or the typed name changed: a preview, and
    /// a preview still being computed, no longer describes what Confirm
    /// would do.
    fn discard_match_group_plan(&mut self) {
        let state = &mut self.match_groups;
        state.plan_sequence = state.plan_sequence.wrapping_add(1);
        state.plan = serde_json::Value::Null;
        state.plan_loading = false;
        state.plan_error = None;
    }

    /// After analysis was rebuilt or cleared: stop queued crop work, drop the
    /// crop textures, and purge the crop cache again off the UI thread. The
    /// service purged it already, but a crop job queued here could have
    /// written a file since; after this purge none can.
    pub(super) fn purge_match_face_crops(&mut self) {
        drop(self.thumb_textures.remove_where(|key| key.crop.is_some()));
        if let Some(engine) = self.thumb_engine.as_ref() {
            let purge = engine.face_crop_purger();
            thread::spawn(move || {
                if purge().is_err() {
                    eprintln!("Match face-crop cache purge failed");
                }
            });
        }
    }

    /// Crop jobs queued for a page that is no longer shown are not wanted.
    fn cancel_match_group_crop_jobs(&self) {
        if let Some(engine) = self.thumb_engine.as_ref() {
            engine.bump_generation();
        }
    }

    /// Change the Unidentified sub-view. Every per-group draft is discarded;
    /// a run that is being applied continues.
    pub(super) fn set_match_groups_view(&mut self, view: MatchGroupsView) {
        let same_group = self.match_groups.view == view;
        if !same_group {
            self.cancel_match_group_crop_jobs();
        }
        self.discard_match_group_plan();
        let state = &mut self.match_groups;
        state.view = view;
        state.generation = state.generation.wrapping_add(1);
        // Results of the older generation are dropped unseen, so the reads
        // they belong to no longer count as in flight.
        state.groups_loading = false;
        state.detail_loading = false;
        state.ungrouped_loading = false;
        state.regroup_confirm = false;
        state.error = None;
        state.groups_failed = false;
        state.detail_failed = false;
        state.ungrouped_failed = false;
        if !same_group {
            state.detail = serde_json::Value::Null;
            state.detail_offset = 0;
            state.excluded.clear();
            // Nothing chosen or typed for one group carries into another.
            state.target = None;
            state.name_query.clear();
            state.autocomplete = serde_json::Value::Null;
            state.autocomplete_loading = false;
            state.likely.clear();
            state.likely_for = None;
            state.likely_loading = false;
        }
    }

    fn spawn_match_group_work(
        &mut self,
        ctx: &egui::Context,
        work: MatchGroupWork,
        operation: impl FnOnce(&FacialService) -> Result<serde_json::Value, String> + Send + 'static,
    ) {
        let generation = self.match_groups.generation;
        let service = Arc::clone(&self.service);
        let tx = self.compare_work_tx.clone();
        let repaint = ctx.clone();
        thread::spawn(move || {
            let result = service
                .lock()
                .map_err(|_| "Match service lock is poisoned".to_string())
                .and_then(|service| operation(&service));
            let _ = tx.send(CompareWorkEvent::MatchGroupWorkReady {
                generation,
                work,
                result,
            });
            repaint.request_repaint();
        });
    }

    pub(super) fn request_match_groups(&mut self, ctx: &egui::Context) {
        if self.match_groups.groups_loading {
            return;
        }
        self.match_groups.groups_loading = true;
        self.match_groups.groups_requested_at = Some(std::time::Instant::now());
        let offset = self.match_groups.groups_offset;
        self.spawn_match_group_work(ctx, MatchGroupWork::Groups, move |service| {
            service.match_unnamed_groups(offset, GROUP_PAGE)
        });
    }

    fn request_match_group_detail(&mut self, ctx: &egui::Context) {
        let MatchGroupsView::Group(cluster_id) = self.match_groups.view.clone() else {
            return;
        };
        if self.match_groups.detail_loading {
            return;
        }
        self.match_groups.detail_loading = true;
        let offset = self.match_groups.detail_offset;
        let id = cluster_id.clone();
        self.spawn_match_group_work(ctx, MatchGroupWork::Detail(cluster_id), move |service| {
            service.match_unnamed_group(&id, offset, MEMBER_PAGE)
        });
    }

    fn request_match_ungrouped(&mut self, ctx: &egui::Context) {
        if self.match_groups.ungrouped_loading {
            return;
        }
        self.match_groups.ungrouped_loading = true;
        let after = self.match_groups.ungrouped_after.clone();
        self.spawn_match_group_work(ctx, MatchGroupWork::Ungrouped, move |service| {
            service.match_ungrouped_media(&after, UNGROUPED_PAGE)
        });
    }

    /// The operator asked for another page or a fresh read of the shown
    /// view. A read that is still in flight, such as the list's own timer,
    /// belongs to the old page: its result is dropped by the generation, so
    /// it can neither swallow the click nor put the old page back.
    fn restart_match_group_reads(&mut self) {
        self.cancel_match_group_crop_jobs();
        let state = &mut self.match_groups;
        state.generation = state.generation.wrapping_add(1);
        state.groups_loading = false;
        state.detail_loading = false;
        state.ungrouped_loading = false;
        state.groups_failed = false;
        state.detail_failed = false;
        state.ungrouped_failed = false;
        state.error = None;
    }

    /// The runs of this session can no longer be undone from here: the
    /// store was cleared, restored or replaced by an import.
    pub(super) fn forget_match_group_undo(&mut self) {
        self.match_groups.undo_runs.clear();
    }

    /// At most one bounded hint computation per opened group.
    fn request_match_group_likely(&mut self, ctx: &egui::Context) {
        let MatchGroupsView::Group(cluster_id) = self.match_groups.view.clone() else {
            return;
        };
        if self.match_groups.likely_loading
            || self.match_groups.likely_for.as_deref() == Some(cluster_id.as_str())
        {
            return;
        }
        self.match_groups.likely_loading = true;
        let id = cluster_id.clone();
        self.spawn_match_group_work(ctx, MatchGroupWork::Likely(cluster_id), move |service| {
            serde_json::to_value(service.match_group_likely_people(&id)?)
                .map_err(|error| error.to_string())
        });
    }

    fn request_match_group_autocomplete(&mut self, ctx: &egui::Context) {
        let MatchGroupsView::Group(cluster_id) = self.match_groups.view.clone() else {
            return;
        };
        let catalog_revision = self.match_groups.detail["catalog_revision"]
            .as_u64()
            .unwrap_or(0);
        if catalog_revision == 0 {
            return;
        }
        self.match_groups.autocomplete_sequence =
            self.match_groups.autocomplete_sequence.wrapping_add(1);
        self.match_groups.autocomplete_loading = true;
        let sequence = self.match_groups.autocomplete_sequence;
        let query = self.match_groups.name_query.clone();
        let likely = self.match_groups.likely.clone();
        self.spawn_match_group_work(
            ctx,
            MatchGroupWork::Autocomplete {
                cluster_id,
                sequence,
            },
            move |service| {
                service.match_group_naming_autocomplete(&likely, &query, catalog_revision, 32)
            },
        );
    }

    /// Preview what one confirmation would do: the exact selected faces and
    /// the exact first step. Nothing is written until the operator confirms.
    fn request_match_group_plan(&mut self, ctx: &egui::Context, action: &'static str) {
        let MatchGroupsView::Group(cluster_id) = self.match_groups.view.clone() else {
            return;
        };
        let Some(wire_action) = group_wire_action(action) else {
            return;
        };
        let target = (action == "assign_person")
            .then(|| self.match_groups.target.clone())
            .flatten();
        if action == "assign_person" && target.is_none() {
            self.match_groups.plan_error = Some("Choose a Person first".to_string());
            return;
        }
        if self.match_groups.run.is_some() {
            return;
        }
        self.discard_match_group_plan();
        let sequence = self.match_groups.plan_sequence;
        self.match_groups.note = None;
        self.match_groups.plan_loading = true;
        let excluded = self.match_groups.excluded.clone();
        let id = cluster_id.clone();
        self.spawn_match_group_work(
            ctx,
            MatchGroupWork::Plan {
                cluster_id,
                sequence,
            },
            move |service| {
                let target_id = target.as_ref().map(|(id, _)| id.as_str());
                let mut plan =
                    service.match_group_naming_run(&id, &excluded, wire_action, target_id)?;
                let allowed = json_string_list(&plan["run_face_ids"]);
                plan["step"] = if allowed.is_empty() {
                    serde_json::Value::Null
                } else {
                    match_group_step(service, &id, &allowed, wire_action, target_id)?
                };
                plan["action"] = action.into();
                if let Some((target_id, name)) = &target {
                    plan["target_id"] = target_id.as_str().into();
                    plan["target_name"] = name.as_str().into();
                }
                Ok(plan)
            },
        );
    }

    /// Build the next step of the confirmed run off the render thread.
    fn request_match_group_step(&mut self, ctx: &egui::Context) {
        let Some(run) = self.match_groups.run.as_mut().filter(|run| !run.undo) else {
            return;
        };
        let Some(wire_action) = group_wire_action(&run.action) else {
            return;
        };
        run.phase = RunPhase::Planning;
        let sequence = run.sequence;
        let cluster_id = run.cluster_id.clone();
        let allowed = run.remaining.clone();
        let target_id = run.target.as_ref().map(|(id, _)| id.clone());
        self.spawn_match_group_work(ctx, MatchGroupWork::Step { sequence }, move |service| {
            match_group_step(
                service,
                &cluster_id,
                &allowed,
                wire_action,
                target_id.as_deref(),
            )
        });
    }

    fn request_match_group_create_person(&mut self, ctx: &egui::Context) {
        let name = self.match_groups.name_query.trim().to_string();
        if name.is_empty() || self.match_groups.plan_loading {
            return;
        }
        self.match_groups.plan_loading = true;
        let created = name.clone();
        self.spawn_match_group_work(ctx, MatchGroupWork::CreatePerson(name), move |service| {
            service.match_create_person(&created, Vec::new())
        });
    }

    /// Publish one off-render result. A result of an older view is dropped.
    pub(super) fn apply_match_group_work(
        &mut self,
        ctx: &egui::Context,
        generation: u64,
        work: MatchGroupWork,
        result: Result<serde_json::Value, String>,
    ) {
        let current = generation == self.match_groups.generation;
        match work {
            // A page read of an older generation is dropped whole. It does
            // not clear the loading flag either: whatever moved the
            // generation on cleared it, and a newer read may be in flight.
            MatchGroupWork::Groups => {
                if !current {
                    return;
                }
                self.match_groups.groups_loading = false;
                match result {
                    Ok(page) => {
                        self.match_groups.groups_offset = json_usize(&page, "/offset");
                        self.match_groups.groups = page;
                        self.match_groups.groups_failed = false;
                    }
                    Err(error) => {
                        self.match_groups.groups_failed = true;
                        self.match_groups.error = Some(error);
                    }
                }
            }
            MatchGroupWork::Detail(cluster_id) => {
                if !current || self.match_groups.view != MatchGroupsView::Group(cluster_id) {
                    return;
                }
                self.match_groups.detail_loading = false;
                match result {
                    Ok(detail) => {
                        self.match_groups.detail_offset = json_usize(&detail, "/offset");
                        self.match_groups.detail = detail;
                        self.match_groups.detail_failed = false;
                        self.request_match_group_likely(ctx);
                        self.request_match_group_autocomplete(ctx);
                    }
                    Err(error) if error.contains("does not exist") => {
                        // The group was named, pruned, or regrouped away. The
                        // view change clears the message line, so the reason
                        // is set afterwards; a finished run already says it.
                        self.set_match_groups_view(MatchGroupsView::Groups);
                        self.match_groups.groups = serde_json::Value::Null;
                        if self.match_groups.note.is_none() {
                            self.match_groups.error = Some(error);
                        }
                    }
                    Err(error) => {
                        // The read failed; the group may well still be there.
                        // The view, the faces left out and the chosen Person
                        // stay, and Retry reads the group again.
                        self.match_groups.detail_failed = true;
                        self.match_groups.error = Some(error);
                    }
                }
            }
            MatchGroupWork::Ungrouped => {
                if !current {
                    return;
                }
                self.match_groups.ungrouped_loading = false;
                match result {
                    Ok(page) => {
                        self.match_groups.ungrouped = page;
                        self.match_groups.ungrouped_failed = false;
                    }
                    Err(error) => {
                        self.match_groups.ungrouped_failed = true;
                        self.match_groups.error = Some(error);
                    }
                }
            }
            MatchGroupWork::Likely(cluster_id) => {
                self.match_groups.likely_loading = false;
                if !current || self.match_groups.view != MatchGroupsView::Group(cluster_id.clone())
                {
                    return;
                }
                // A failed hint is simply no hint; the list keeps its order.
                self.match_groups.likely = result
                    .ok()
                    .and_then(|value| serde_json::from_value(value).ok())
                    .unwrap_or_default();
                self.match_groups.likely_for = Some(cluster_id);
                self.request_match_group_autocomplete(ctx);
            }
            MatchGroupWork::Autocomplete {
                cluster_id,
                sequence,
            } => {
                if sequence != self.match_groups.autocomplete_sequence {
                    return;
                }
                self.match_groups.autocomplete_loading = false;
                if !current || self.match_groups.view != MatchGroupsView::Group(cluster_id) {
                    return;
                }
                match result {
                    Ok(rows) => self.match_groups.autocomplete = rows,
                    // A Person was created or renamed elsewhere. The fenced
                    // detail is read again and asks for the list again.
                    Err(error) if error.contains("stale") => {
                        self.match_groups.autocomplete = serde_json::Value::Null;
                        self.match_groups.detail = serde_json::Value::Null;
                    }
                    Err(error) => {
                        self.match_groups.autocomplete = serde_json::Value::Null;
                        self.match_groups.error = Some(error);
                    }
                }
            }
            MatchGroupWork::Plan {
                cluster_id,
                sequence,
            } => {
                // A preview of an older selection, target, or name is dropped.
                if sequence != self.match_groups.plan_sequence {
                    return;
                }
                self.match_groups.plan_loading = false;
                if !current || self.match_groups.view != MatchGroupsView::Group(cluster_id) {
                    return;
                }
                match result {
                    // The preview is about the group as the store holds it
                    // now. When that is no longer the group that is shown,
                    // because a pass added or removed faces meanwhile, it is
                    // read again first, so nothing unseen is confirmed.
                    Ok(plan)
                        if plan["group_faces"].as_u64().is_some_and(|faces| {
                            Some(faces) != self.match_groups.detail["face_count"].as_u64()
                        }) =>
                    {
                        self.match_groups.detail = serde_json::Value::Null;
                        self.match_groups.detail_failed = false;
                        self.match_groups.plan_error = Some(
                            "This group changed while it was open. It is shown again; \
                             preview once more."
                                .to_string(),
                        );
                    }
                    Ok(plan) => self.match_groups.plan = plan,
                    Err(error) => self.match_groups.plan_error = Some(error),
                }
            }
            MatchGroupWork::Step { sequence } => {
                // A run outlives navigation, so its steps are matched by the
                // run's own sequence, not by the view generation.
                let expected = self.match_groups.run.as_ref().is_some_and(|run| {
                    run.sequence == sequence && run.phase == RunPhase::Planning && !run.undo
                });
                if !expected {
                    return;
                }
                match result {
                    Ok(step) => self.adopt_match_group_step(ctx, step),
                    Err(error) => self.end_match_group_run(Some(error)),
                }
            }
            MatchGroupWork::CreatePerson(name) => {
                self.match_groups.plan_loading = false;
                match result {
                    Ok(person) => {
                        match person["person_id"].as_str() {
                            // Creating a Person is an explicit operator choice
                            // of that Person for the group it was typed in.
                            Some(person_id) if current => {
                                self.match_groups.target = Some((person_id.to_string(), name));
                                self.discard_match_group_plan();
                            }
                            _ => {
                                self.match_groups.note =
                                    Some(format!("Person ‘{name}’ was created"));
                            }
                        }
                        // The catalog revision changed; reload the fenced view.
                        self.match_groups.detail = serde_json::Value::Null;
                        self.request_match_snapshot(ctx);
                    }
                    Err(error) => self.match_groups.plan_error = Some(error),
                }
            }
        }
    }

    /// Adopt the projection a receipt-backed group intent produced.
    pub(super) fn apply_match_group_view_update(&mut self, update: MatchGroupViewUpdate) {
        self.active_tab = Tab::Match;
        self.match_subview = MatchSubview::Unidentified;
        match update {
            MatchGroupViewUpdate::Groups(page) => {
                self.set_match_groups_view(MatchGroupsView::Groups);
                self.match_groups.groups_offset = json_usize(&page, "/offset");
                self.match_groups.groups = page;
            }
            MatchGroupViewUpdate::Group(cluster_id, detail) => {
                self.set_match_groups_view(MatchGroupsView::Group(cluster_id));
                self.match_groups.detail_offset = json_usize(&detail, "/offset");
                self.match_groups.detail = detail;
                // The same follow-up reads as opening the group by hand.
                self.defer_match_action(|app, ctx| {
                    app.request_match_group_likely(ctx);
                    app.request_match_group_autocomplete(ctx);
                });
            }
            MatchGroupViewUpdate::Ungrouped(page) => {
                self.set_match_groups_view(MatchGroupsView::Ungrouped);
                // A page opened by its continuation has no known pages before
                // it; Previous media then returns to the first page.
                self.match_groups.ungrouped_after =
                    page["after"].as_str().unwrap_or_default().to_string();
                self.match_groups.ungrouped_trail = if self.match_groups.ungrouped_after.is_empty()
                {
                    Vec::new()
                } else {
                    vec![String::new()]
                };
                self.match_groups.ungrouped = page;
            }
        }
    }

    /// A correction finished. Identity state changed, so every cached group
    /// projection is stale; a step of the run advances the run.
    pub(super) fn after_match_correction_for_groups(
        &mut self,
        ctx: &egui::Context,
        action_id: &str,
        result: &serde_json::Value,
    ) {
        self.invalidate_match_group_projections();
        enum Next {
            Finish,
            Plan,
            Ready,
        }
        let next = self
            .match_groups
            .run
            .as_mut()
            .filter(|run| {
                run.phase == RunPhase::Applying && run.action_id.as_deref() == Some(action_id)
            })
            .map(|run| {
                run.action_id = None;
                run.step_operation = None;
                run.busy_retries = 0;
                if run.undo {
                    run.undo_queue.pop();
                    run.done += 1;
                    if run.undo_queue.is_empty() || run.stop {
                        Next::Finish
                    } else {
                        Next::Ready
                    }
                } else {
                    if let Some(operation_id) = result["operation_id"].as_str() {
                        run.operations.push(operation_id.to_string());
                    }
                    run.done += run.step_faces.len();
                    let applied = std::mem::take(&mut run.step_faces)
                        .into_iter()
                        .collect::<BTreeSet<_>>();
                    run.remaining.retain(|face_id| !applied.contains(face_id));
                    for face_id in &applied {
                        if let Some(track_id) = run.track_of.get(face_id) {
                            run.named_tracks.insert(track_id.clone());
                        }
                    }
                    if run.remaining.is_empty() || run.stop {
                        Next::Finish
                    } else {
                        Next::Plan
                    }
                }
            });
        match next {
            Some(Next::Finish) => self.end_match_group_run(None),
            Some(Next::Plan) => self.request_match_group_step(ctx),
            Some(Next::Ready) => {
                if let Some(run) = self.match_groups.run.as_mut() {
                    run.phase = RunPhase::Ready;
                }
            }
            None => {}
        }
        if self.active_tab == Tab::Match && self.match_subview == MatchSubview::Unidentified {
            ctx.request_repaint();
        }
    }

    /// A correction failed. A step of the run stops the run: what was
    /// applied stays applied and stays undoable.
    pub(super) fn after_match_correction_failed_for_groups(
        &mut self,
        action_id: &str,
        error: &str,
    ) {
        let Some(run) = self.match_groups.run.as_mut().filter(|run| {
            run.phase == RunPhase::Applying && run.action_id.as_deref() == Some(action_id)
        }) else {
            return;
        };
        run.action_id = None;
        let mut error = error.to_string();
        if run.undo {
            // An operation that cannot be undone, for example because it was
            // already undone elsewhere, is dropped from this run so that it
            // cannot block every later Undo. It stays in Match's own
            // operation history. A stale revision is no such verdict: the
            // same step can be undone after the refresh.
            let normalized = error.to_ascii_lowercase();
            if !normalized.contains("stale") && !normalized.contains("revision") {
                run.undo_queue.pop();
                error = format!("one step could not be undone and was left as it is ({error})");
            }
        } else if let Some(operation_id) = run.step_operation.take() {
            // The database did not say whether the step was written. If it
            // was, Undo has to reach it; if it was not, undoing it fails and
            // the step is dropped there.
            if error.contains("commit_outcome_unknown") {
                run.operations.push(operation_id);
                error = format!("{error}; the last step may or may not have been applied");
            }
        }
        self.end_match_group_run(Some(error));
    }

    /// The correction pipeline turned a queued step away without running it,
    /// because other Match work had started in the meantime. Nothing was
    /// applied, so the step is built and offered again, a bounded number of
    /// times.
    pub(super) fn after_match_correction_rejected_for_groups(
        &mut self,
        ctx: &egui::Context,
        action_id: &str,
        reason: &str,
    ) {
        let Some(run) = self.match_groups.run.as_mut().filter(|run| {
            run.phase == RunPhase::Applying && run.action_id.as_deref() == Some(action_id)
        }) else {
            return;
        };
        run.action_id = None;
        run.step_operation = None;
        run.busy_retries += 1;
        if run.busy_retries > RUN_BUSY_RETRIES {
            self.end_match_group_run(Some(format!(
                "Match stayed busy with other work ({reason})"
            )));
        } else if run.undo {
            run.phase = RunPhase::Ready;
        } else {
            self.request_match_group_step(ctx);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }

    /// Drop every cached group projection; the visible view reloads itself
    /// off the render thread on its next frame. The faces the operator left
    /// out stay left out: they are still in the group, and clearing them
    /// would put them back into the next preview unseen.
    pub(super) fn invalidate_match_group_projections(&mut self) {
        self.discard_match_group_plan();
        let state = &mut self.match_groups;
        state.generation = state.generation.wrapping_add(1);
        state.groups = serde_json::Value::Null;
        state.detail = serde_json::Value::Null;
        state.ungrouped = serde_json::Value::Null;
        state.groups_loading = false;
        state.detail_loading = false;
        state.ungrouped_loading = false;
        state.groups_failed = false;
        state.ungrouped_failed = false;
    }

    /// Confirm: apply exactly the previewed faces, one bounded step at a
    /// time. The previewed first step is the first step applied.
    fn start_match_group_run(&mut self, ctx: &egui::Context) {
        if self.match_groups.run.is_some() {
            return;
        }
        let plan = std::mem::take(&mut self.match_groups.plan);
        let MatchGroupsView::Group(cluster_id) = self.match_groups.view.clone() else {
            return;
        };
        let remaining = json_string_list(&plan["run_face_ids"]);
        let track_of = plan["run_track_of"]
            .as_object()
            .map(|tracks| {
                tracks
                    .iter()
                    .filter_map(|(face_id, track)| {
                        Some((face_id.clone(), track.as_str()?.to_string()))
                    })
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        if plan["cluster_id"].as_str() != Some(cluster_id.as_str()) || remaining.is_empty() {
            self.match_groups.plan_error = Some("Preview again; the selection changed".to_string());
            return;
        }
        self.match_groups.run_sequence = self.match_groups.run_sequence.wrapping_add(1);
        self.match_groups.note = None;
        self.match_groups.run = Some(MatchGroupRun {
            undo: false,
            cluster_id,
            action: plan["action"].as_str().unwrap_or_default().to_string(),
            target: plan["target_id"]
                .as_str()
                .zip(plan["target_name"].as_str())
                .map(|(id, name)| (id.to_string(), name.to_string())),
            total: remaining.len(),
            remaining,
            track_of,
            named_tracks: BTreeSet::new(),
            undo_queue: Vec::new(),
            done: 0,
            skipped: 0,
            operations: Vec::new(),
            step_faces: Vec::new(),
            step_operation: None,
            ready: None,
            action_id: None,
            phase: RunPhase::Planning,
            stop: false,
            busy_retries: 0,
            undo_label: String::new(),
            sequence: self.match_groups.run_sequence,
        });
        self.adopt_match_group_step(ctx, plan["step"].clone());
    }

    /// Take one built step into the run: drop the faces that left the group,
    /// validate the exact preview again, and hold the confirmed request
    /// until the correction pipeline is free.
    fn adopt_match_group_step(&mut self, ctx: &egui::Context, step: serde_json::Value) {
        let Some(run) = self.match_groups.run.as_mut() else {
            return;
        };
        let dropped = step["skipped_face_ids"]
            .as_array()
            .map(|ids| {
                ids.iter()
                    .filter_map(serde_json::Value::as_str)
                    .collect::<BTreeSet<_>>()
            })
            .unwrap_or_default();
        let before = run.remaining.len();
        run.remaining
            .retain(|face_id| !dropped.contains(face_id.as_str()));
        let skipped = before - run.remaining.len();
        run.skipped += skipped;
        if run.stop {
            self.end_match_group_run(None);
            return;
        }
        if step["request"].is_null() {
            // Without a request and without progress, nothing is left to take.
            if run.remaining.is_empty() || skipped == 0 {
                self.end_match_group_run(None);
            } else {
                self.request_match_group_step(ctx);
            }
            return;
        }
        match confirmed_group_request(&step) {
            Ok(request) => {
                run.step_faces = request.face_ids.clone();
                run.step_operation = request.operation_id.clone();
                run.ready = Some(Box::new(request));
                run.phase = RunPhase::Ready;
            }
            Err(error) => self.end_match_group_run(Some(error)),
        }
    }

    /// Advance the run and settle a pending Media reveal. Called once per
    /// frame outside the draw pass: a ready step is submitted as soon as the
    /// correction pipeline is free, also while another tab is shown.
    pub(super) fn pump_match_group_run(&mut self, ctx: &egui::Context) {
        self.settle_match_group_media_reveal();
        // Face crops are wanted only while Match -> Unidentified is shown.
        let shown =
            self.active_tab == Tab::Match && self.match_subview == MatchSubview::Unidentified;
        if self.match_groups.surface_shown && !shown {
            self.cancel_match_group_crop_jobs();
        }
        self.match_groups.surface_shown = shown;
        // A submitted step is carried by the queued intent and then by the
        // running correction. When neither carries it any more and no
        // receipt reached this run, the step was dropped on the way: the run
        // ends instead of waiting for a receipt that cannot come.
        let lost = self.match_groups.run.as_ref().is_some_and(|run| {
            run.phase == RunPhase::Applying
                && run.action_id.is_some()
                && self.queued_match_correction_intent != run.action_id
                && self.pending_match_model_intent != run.action_id
        });
        if lost {
            self.end_match_group_run(Some(
                "A step was dropped before it ran; nothing of it was applied".to_string(),
            ));
            return;
        }
        if self.match_groups.run.is_some() {
            // A run advances on frames, also while nothing else repaints.
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let Some((undo, stop, next_undo)) = self
            .match_groups
            .run
            .as_ref()
            .filter(|run| run.phase == RunPhase::Ready)
            .map(|run| (run.undo, run.stop, run.undo_queue.last().cloned()))
        else {
            return;
        };
        if stop {
            self.end_match_group_run(None);
            return;
        }
        if self.match_snapshot_loading
            || self.match_viewer_snapshot_loading
            || self.pending_match_model_intent.is_some()
            || self.queued_match_correction_intent.is_some()
        {
            // Keep frames coming while the pipeline finishes its own work.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        let request = if undo {
            let Some(operation_id) = next_undo else {
                self.end_match_group_run(None);
                return;
            };
            match self.match_group_undo_request(operation_id) {
                Ok(request) => request,
                Err(error) => {
                    self.end_match_group_run(Some(error));
                    return;
                }
            }
        } else {
            match self
                .match_groups
                .run
                .as_mut()
                .and_then(|run| run.ready.take())
            {
                Some(request) => *request,
                None => {
                    self.end_match_group_run(Some(
                        "The prepared step was lost; preview again".to_string(),
                    ));
                    return;
                }
            }
        };
        self.submit_match_correction(request);
        match self.queued_match_correction_intent.clone() {
            Some(action_id) => {
                if let Some(run) = self.match_groups.run.as_mut() {
                    run.action_id = Some(action_id);
                    run.phase = RunPhase::Applying;
                }
                // The queued intent is picked up on a later frame.
                ctx.request_repaint();
            }
            None => {
                let rejected = self.match_message.clone();
                self.end_match_group_run(Some(rejected));
            }
        }
    }

    /// End the run and say exactly what was applied. The applied steps of a
    /// naming stay undoable as one unit; operations an Undo did not reach
    /// stay undoable too.
    fn end_match_group_run(&mut self, error: Option<String>) {
        let Some(run) = self.match_groups.run.take() else {
            return;
        };
        let mut note = match run.action.as_str() {
            "assign_person" => format!(
                "Named {} of {} faces as {}",
                run.done,
                run.total,
                run.target
                    .as_ref()
                    .map_or("the chosen person", |(_, name)| name.as_str())
            ),
            "ignore_face" => format!("Ignored {} of {} faces", run.done, run.total),
            "not_a_face" => format!("Marked {} of {} faces as not a face", run.done, run.total),
            _ => format!("Undid {} of {} steps", run.done, run.total),
        };
        if run.skipped > 0 {
            note.push_str(&format!(
                " · {} skipped: they left the group, already have a person, or belong to a \
                 video track that is left out",
                run.skipped
            ));
        }
        match &error {
            Some(error) => note.push_str(&format!(" · stopped: {error}")),
            None if run.stop => note.push_str(" · stopped"),
            None => {}
        }
        // A video track is named over several steps. A run that ends inside
        // one leaves it partly named; say so, and how to finish or undo it.
        let partly_named = run
            .remaining
            .iter()
            .filter_map(|face_id| run.track_of.get(face_id))
            .filter(|track_id| run.named_tracks.contains(*track_id))
            .collect::<BTreeSet<_>>()
            .len();
        if partly_named > 0 {
            note.push_str(&format!(
                " · {partly_named} video track(s) are named only in part: preview this group \
                 again to finish them, or use Undo last action"
            ));
        }
        if run.undo {
            // Steps an Undo did not reach stay undoable as the same run.
            if !run.undo_queue.is_empty() {
                self.match_groups.undo_runs.push(UndoRun {
                    label: run.undo_label,
                    operations: run.undo_queue,
                });
            }
        } else if !run.operations.is_empty() {
            if self.match_groups.undo_runs.len() == UNDO_RUNS_KEPT {
                self.match_groups.undo_runs.remove(0);
            }
            let label = match run.action.as_str() {
                "assign_person" => format!(
                    "naming {} faces as {}",
                    run.done,
                    run.target
                        .as_ref()
                        .map_or("the chosen person", |(_, name)| name.as_str())
                ),
                "ignore_face" => format!("ignoring {} faces", run.done),
                _ => format!("marking {} faces as not a face", run.done),
            };
            self.match_groups.undo_runs.push(UndoRun {
                label,
                operations: run.operations,
            });
        }
        self.match_groups.note = Some(note);
        self.invalidate_match_group_projections();
    }

    /// Undo the last naming of this session: every step it applied, newest
    /// first, each through the ordinary durable undo.
    fn start_match_group_undo(&mut self) {
        if self.match_groups.run.is_some() {
            return;
        }
        let Some(UndoRun { label, operations }) = self.match_groups.undo_runs.pop() else {
            return;
        };
        self.discard_match_group_plan();
        self.match_groups.run_sequence = self.match_groups.run_sequence.wrapping_add(1);
        self.match_groups.note = None;
        self.match_groups.run = Some(MatchGroupRun {
            undo: true,
            cluster_id: String::new(),
            action: "undo".to_string(),
            target: None,
            remaining: Vec::new(),
            track_of: BTreeMap::new(),
            named_tracks: BTreeSet::new(),
            total: operations.len(),
            undo_queue: operations,
            done: 0,
            skipped: 0,
            operations: Vec::new(),
            step_faces: Vec::new(),
            step_operation: None,
            ready: None,
            action_id: None,
            phase: RunPhase::Ready,
            stop: false,
            busy_retries: 0,
            undo_label: label,
            sequence: self.match_groups.run_sequence,
        });
    }

    fn match_group_undo_request(
        &self,
        operation_id: String,
    ) -> Result<crate::api::MatchCorrectionRequest, String> {
        let status = &self.match_snapshot["status"];
        let catalog_revision = status
            .pointer("/execution/catalog_revision")
            .and_then(serde_json::Value::as_u64)
            .ok_or("Refresh Match before undoing; the catalog revision is unknown")?;
        Ok(crate::api::MatchCorrectionRequest {
            action: crate::api::MatchCorrectionAction::Undo,
            face_ids: Vec::new(),
            person_id: None,
            target_person_id: None,
            look_id: None,
            look_name: None,
            operation_id: Some(operation_id),
            batch_preview: None,
            media_key: None,
            media_fingerprint: None,
            face_media: BTreeMap::new(),
            normalized_bounds: None,
            exif_orientation: None,
            expected_revisions: crate::api::MatchCorrectionExpectedRevisions {
                schema_generation: status["schema_generation"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                model_generation: status["active_model_generation"]
                    .as_str()
                    .unwrap_or("match-model-unconfigured")
                    .to_string(),
                catalog_revision,
                person_revisions: BTreeMap::new(),
                face_revisions: BTreeMap::new(),
            },
            confirmed: false,
        })
    }

    /// Report when Media could not show the file a group face asked for,
    /// instead of leaving another file selected as if it were the answer.
    fn settle_match_group_media_reveal(&mut self) {
        let Some((key, asked)) = self.match_groups.media_reveal.clone() else {
            return;
        };
        let pending = self.media_tab_pending_selection_keys.contains(&key);
        if pending && asked.elapsed() < MEDIA_REVEAL_WAIT {
            return;
        }
        self.match_groups.media_reveal = None;
        let shown = !pending
            && self.compare_lanes.first().is_some_and(|lane| {
                !lane.image_path.is_empty() && self.media_db.key_for(&lane.image_path) == key
            });
        if !shown {
            self.media_tab_pending_selection_keys
                .retain(|pending| pending != &key);
            self.compare_action_message = "That face's file is not in this Media tab: it was \
                 moved, is filtered out, or the folder is still being scanned"
                .to_string();
        }
    }

    /// Queue the confirmed regroup as a receipt-backed maintenance intent.
    fn submit_match_regroup(&mut self) {
        let preset = self.match_groups.preset_choice.clone();
        self.submit_match_regroup_request(preset, None);
    }

    /// Match settings: the link similarity slider of unnamed grouping, its
    /// reset to the default, and the confirmed regroup that applies it
    /// (WP-089). Values are hundredths; the store bounds them.
    pub(crate) fn draw_match_grouping_similarity(&mut self, ui: &mut egui::Ui) {
        let setting = self
            .match_settings_snapshot
            .get("grouping")
            .cloned()
            .unwrap_or_default();
        let hundredths = |key: &str, fallback: u32| {
            setting
                .get(key)
                .and_then(serde_json::Value::as_u64)
                .map_or(fallback, |value| value as u32)
        };
        let active = hundredths("link_similarity_hundredths", 60);
        let default = hundredths("default_hundredths", 60);
        let minimum = hundredths("minimum_hundredths", 50);
        let maximum = hundredths("maximum_hundredths", 70);
        let custom = setting["custom"].as_bool().unwrap_or(false);
        let shown = |value: u32| format!("{:.2}", f64::from(value) / 100.0);
        let in_force = if custom {
            "custom"
        } else if active == default {
            "default"
        } else {
            "Balanced preset"
        };
        let pending = self.match_grouping_slider.unwrap_or(active);
        let mut value = f64::from(pending) / 100.0;
        let editable = !self.match_snapshot_loading && !self.match_grouping_confirm;
        // One row inside Match processing, so the sections below stay in view.
        ui.horizontal_wrapped(|ui| {
            ui.label("Grouping link similarity");
            let slider = ui
                .scope(|ui| {
                    theme::transport_slider(ui, 140.0);
                    ui.add_enabled(
                        editable,
                        egui::Slider::new(
                            &mut value,
                            f64::from(minimum) / 100.0..=f64::from(maximum) / 100.0,
                        )
                        .step_by(0.01)
                        .fixed_decimals(2)
                        .trailing_fill(true),
                    )
                })
                .inner
                .on_hover_text(
                    "Unnamed grouping. Higher groups fewer faces and mixes different people less often; lower groups more faces. A new value takes effect after a confirmed regroup.",
                );
            if slider.changed() {
                self.match_grouping_slider = Some((value * 100.0).round() as u32);
            }
            if pending == active {
                ui.label(
                    egui::RichText::new(format!("({in_force})"))
                        .small()
                        .color(theme::ink_faint()),
                );
            }
            if ui
                .add_enabled(
                    editable && pending != default,
                    egui::Button::new(format!("Reset to default ({})", shown(default))),
                )
                .clicked()
            {
                self.match_grouping_slider = Some(default);
            }
        });
        if pending == active {
            return;
        }
        if !self.match_grouping_confirm {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "In force: {} ({in_force}). The new value takes effect only after a confirmed regroup.",
                    shown(active)
                ));
                if ui.button("Apply and regroup…").clicked() {
                    self.match_grouping_confirm = true;
                }
                if ui.button("Keep current").clicked() {
                    self.match_grouping_slider = None;
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "Delete all unnamed groups and regroup at {}? Named people are not changed.",
                    shown(pending)
                ));
                if ui.button("Confirm regroup").clicked() {
                    // The intent file is written after the draw pass.
                    self.defer_match_action(move |app, _| {
                        app.submit_match_regroup_request(
                            Some("strict".to_string()),
                            Some(pending as f32 / 100.0),
                        );
                        app.match_grouping_slider = None;
                        app.match_grouping_confirm = false;
                    });
                }
                if ui.button("Cancel").clicked() {
                    self.match_grouping_confirm = false;
                }
            });
        }
    }

    /// Queue a confirmed regroup with a preset and an optional custom link
    /// similarity as a receipt-backed maintenance intent (WP-089).
    fn submit_match_regroup_request(
        &mut self,
        preset: Option<String>,
        link_similarity: Option<f32>,
    ) {
        let command = ApiCommand {
            action_id: format!("match-regroup-{}", uuid::Uuid::new_v4().simple()),
            protocol_version: api::API_PROTOCOL_VERSION,
            actor: Some("operator-ui".to_string()),
            issued_at: Some(chrono::Utc::now().to_rfc3339()),
            command: CommandKind::MatchMaintenance(api::MatchMaintenanceRequest {
                action: api::MatchMaintenanceAction::RegroupUnnamed,
                path: None,
                media_key: None,
                relocations: BTreeMap::new(),
                expected_digest: None,
                confirmation_token: None,
                conflict_policy: None,
                preset,
                link_similarity,
                link_similarities: Vec::new(),
                seed_limit: None,
                confirmed: true,
            }),
        };
        let receipt = api::dispatch_ui_intent(&self.api_paths, &command);
        self.match_groups.regroup_confirm = false;
        self.match_message = receipt
            .error
            .or(receipt.note)
            .unwrap_or_else(|| "Regroup queued with a durable receipt".to_string());
        self.match_groups.groups = serde_json::Value::Null;
    }

    /// One face tile. A still image shows its cached crop; a video face has
    /// no still frame and shows a labelled placeholder.
    fn draw_match_face_crop(
        &mut self,
        ui: &mut egui::Ui,
        crop: &serde_json::Value,
        size: f32,
        sense: Sense,
    ) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), sense);
        ui.painter()
            .rect_filled(rect, egui::Rounding::ZERO, theme::well());
        let placeholder = |ui: &egui::Ui, glyph: &str| {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                glyph,
                egui::FontId::proportional(size * 0.4),
                theme::ink_faint(),
            );
        };
        // A video face is cut from the exact frame it was observed on. Until
        // that frame is decoded, or when it cannot be, the tile shows a film
        // icon so the face is still selectable.
        let video = crop["kind"] == "video";
        let waiting = if video {
            icons::FILM_STRIP
        } else {
            icons::IMAGE
        };
        let frame = (|| {
            let field = |name: &str| crop["video_frame"][name].as_u64();
            Some(ThumbVideoFrame {
                pts: crop["video_frame"]["pts"].as_i64()?,
                numerator: u32::try_from(field("numerator")?).ok()?,
                denominator: u32::try_from(field("denominator")?).ok()?,
                stream_index: u32::try_from(field("stream_index")?).ok()?,
            })
        })();
        let bounds = crop["bounds_normalized"].as_array().and_then(|values| {
            let values = values
                .iter()
                .filter_map(|value| value.as_f64().map(|value| value as f32))
                .collect::<Vec<_>>();
            <[f32; 4]>::try_from(values).ok()
        });
        let crop_rect = bounds
            .and_then(|bounds| ThumbCrop::from_normalized(bounds, FACE_CROP_MARGIN))
            .and_then(|rect| match (video, frame) {
                (false, _) => Some(rect),
                (true, Some(frame)) => Some(rect.at_video_frame(frame)),
                (true, None) => None,
            });
        let (Some(path), Some(crop_rect)) = (crop["source_path"].as_str(), crop_rect) else {
            placeholder(ui, if video { icons::FILM_STRIP } else { "—" });
            return response;
        };
        let key = ThumbKey {
            path: path.to_string(),
            edge: FACE_CROP_EDGE,
            crop: Some(crop_rect),
        };
        let texture = self
            .thumb_textures
            .get(&key)
            .map(|texture| (texture.id(), texture.size_vec2()));
        if let Some((texture_id, texture_size)) = texture {
            let fitted = fit_for_compare_frame(texture_size, rect.size());
            ui.painter().image(
                texture_id,
                egui::Rect::from_center_size(rect.center(), fitted),
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            if let Some(engine) = self.thumb_engine.as_mut() {
                if !engine.key_failed(&key) {
                    engine.request_crop(path, FACE_CROP_EDGE, crop_rect, ThumbPriority::Visible);
                }
            }
            placeholder(ui, waiting);
        }
        response
    }

    /// Show the photo or video of one group face in Media, where the Viewer
    /// displays it whole. Runs only from the explicit operator action, off
    /// the draw pass. A folder tab that already shows the folder is reused.
    fn open_match_group_face_in_media(&mut self, source_path: &str) {
        let folder = Path::new(source_path)
            .parent()
            .map(|folder| sanitize_folder_input(&folder.to_string_lossy()))
            .filter(|folder| !folder.is_empty());
        let Some(folder) = folder else {
            self.match_groups.error = Some("This face has no source file to open".to_string());
            return;
        };
        let folder_key = self.media_key(&folder);
        let existing = self
            .media_tabs
            .tabs()
            .iter()
            .find(|tab| {
                tab.viewport.kind == crate::media_tabs::MediaTabKind::Folder
                    && tab.viewport.folder_key == folder_key
            })
            .map(|tab| tab.id.as_str().to_string());
        let was_active = existing.as_deref() == Some(self.media_tabs.active_id().as_str());
        let opened = match existing {
            Some(id) => self.activate_media_tab(&id),
            None => self.open_media_folder_in_new_tab(&folder).map(|_| ()),
        };
        if let Err(error) = opened {
            self.match_groups.error = Some(format!("Open in Media failed: {error}"));
            return;
        }
        // The tab selects the file as soon as its rows are present; a cold
        // folder scan applies the same pending selection when it lands.
        let key = self.media_key(source_path);
        self.media_tab_pending_selection_keys = vec![key.clone()];
        self.active_tab = Tab::Media;
        let present = self.compare_lanes.first().is_some_and(|lane| {
            lane.files
                .iter()
                .any(|file| self.media_db.key_for(file) == key)
        });
        if let Some(lane_id) = self.compare_lanes.first().map(|lane| lane.id) {
            if present {
                self.restore_media_tab_selection(lane_id);
                if self.compare_lanes[0].pending_image_index.is_some() {
                    self.start_compare_image_load(lane_id);
                }
            } else if was_active {
                // Activating the tab it already shows starts no scan, so the
                // pending selection would wait for an unrelated one.
                self.start_compare_scan(lane_id);
            }
        }
        // Whether Media really shows the file is checked once it has settled.
        self.match_groups.media_reveal = Some((key, std::time::Instant::now()));
    }

    pub(super) fn draw_match_unidentified(&mut self, ui: &mut egui::Ui) {
        let view = self.match_groups.view.clone();
        ui.horizontal_wrapped(|ui| {
            for (target, label) in [
                (MatchGroupsView::Groups, "Unnamed groups"),
                (MatchGroupsView::Ungrouped, "Ungrouped media"),
            ] {
                let selected = match (&view, &target) {
                    (MatchGroupsView::Group(_), MatchGroupsView::Groups) => true,
                    (left, right) => left == right,
                };
                if ui.selectable_label(selected, label).clicked() && view != target {
                    self.set_match_groups_view(target);
                }
            }
        });
        if let Some(error) = self.match_groups.error.clone() {
            ui.colored_label(theme::warn_ink(), error);
        }
        if let Some(note) = self.match_groups.note.clone() {
            ui.label(note);
        }
        self.draw_match_group_run(ui);
        match view {
            MatchGroupsView::Groups => self.draw_match_group_list(ui),
            MatchGroupsView::Group(cluster_id) => self.draw_match_group_detail(ui, &cluster_id),
            MatchGroupsView::Ungrouped => self.draw_match_ungrouped(ui),
        }
    }

    /// Progress of the confirmed naming, ignore, or undo. Stop takes effect
    /// after the step in flight; what was applied stays applied.
    fn draw_match_group_run(&mut self, ui: &mut egui::Ui) {
        let Some(run) = self.match_groups.run.as_mut() else {
            return;
        };
        let label = if run.undo {
            format!("Undoing: {} of {} steps", run.done, run.total)
        } else {
            format!(
                "{}: {} of {} faces",
                match run.action.as_str() {
                    "assign_person" => "Naming",
                    "ignore_face" => "Ignoring",
                    _ => "Marking as not a face",
                },
                run.done,
                run.total
            )
        };
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(label);
            if run.stop {
                ui.label("stopping after this step");
            } else if ui.button("Stop").clicked() {
                run.stop = true;
            }
        });
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(200));
    }

    fn draw_match_group_list(&mut self, ui: &mut egui::Ui) {
        if self.match_groups.groups.is_null()
            && !self.match_groups.groups_loading
            && !self.match_groups.groups_failed
        {
            self.defer_match_action(|app, ctx| app.request_match_groups(ctx));
        }
        // The page is taken out for the frame instead of cloned; it is put
        // back below unless the operator asked for another page.
        let page = std::mem::take(&mut self.match_groups.groups);
        let total = json_usize(&page, "/total_groups");
        let offset = json_usize(&page, "/offset");
        let rows: &[serde_json::Value] = page["rows"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let pending = page["pending"] == true;
        // A requested pass runs only with an active recognition model and
        // while Match is neither paused nor held. Say which it waits for,
        // instead of claiming that grouping is running.
        let execution = &self.match_snapshot["status"]["execution"];
        let waiting = if page["model_ready"] == false {
            Some("Grouping waits for an active recognition model")
        } else if execution["desired_mode"]
            .as_str()
            .is_some_and(|mode| mode != "running")
        {
            Some("Grouping is paused with Match")
        } else if execution["holds"]
            .as_array()
            .is_some_and(|holds| !holds.is_empty())
        {
            Some("Grouping waits while Match is held")
        } else {
            None
        };
        let poll = if waiting.is_some() {
            GROUPS_WAIT_POLL
        } else {
            GROUPS_POLL
        };
        let mut reload = false;
        ui.heading(format!("Unnamed groups ({total})"));
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{} grouped faces",
                json_usize(&page, "/total_grouped_faces")
            ));
            ui.label(match (pending, waiting) {
                (false, _) => "Grouping is up to date",
                (true, Some(reason)) => reason,
                (true, None) => "Grouping is running in the background",
            });
            if ui.button("Refresh groups").clicked() {
                reload = true;
            }
            if self.match_groups.groups_loading {
                ui.spinner();
            }
        });
        // The worker stopped on an error. It starts again with the next
        // index job, with Resume all, or when this view is opened again.
        if let Some(code) = page["worker"]["last_failure_code"].as_str() {
            ui.colored_label(
                theme::warn_ink(),
                format!("Grouping stopped after repeated errors ({code})."),
            );
        }
        // While a pass is pending the list is read again on a slow timer, so
        // new groups appear without any action.
        if pending && !self.match_groups.groups_loading {
            if self
                .match_groups
                .groups_requested_at
                .map_or(true, |at| at.elapsed() >= poll)
            {
                self.defer_match_action(|app, ctx| app.request_match_groups(ctx));
            }
            ui.ctx().request_repaint_after(poll);
        }
        self.draw_match_group_policy(ui, &page);
        if !rows.is_empty() || offset > 0 {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "Showing {}–{} of {total}",
                    if rows.is_empty() { 0 } else { offset + 1 },
                    offset + rows.len()
                ));
                if ui
                    .add_enabled(offset > 0, egui::Button::new("Previous groups"))
                    .clicked()
                {
                    self.match_groups.groups_offset = offset.saturating_sub(GROUP_PAGE);
                    reload = true;
                }
                if ui
                    .add_enabled(
                        offset + rows.len() < total,
                        egui::Button::new("Next groups"),
                    )
                    .clicked()
                {
                    self.match_groups.groups_offset = offset.saturating_add(GROUP_PAGE);
                    reload = true;
                }
            });
        }
        let mut open = None;
        if rows.is_empty() {
            if self.match_groups.groups_failed {
                ui.label("The group list could not be read. Choose Refresh groups to try again.");
            } else if !self.match_groups.groups_loading && !page.is_null() {
                ui.label(
                    "No unnamed groups yet. Faces are grouped after indexing settles; \
                     a group needs at least three different photos of the same face.",
                );
            }
        } else {
            let text_height = ui.text_style_height(&egui::TextStyle::Body);
            let spacing = ui.spacing().item_spacing;
            let button_height = ui
                .spacing()
                .interact_size
                .y
                .max(text_height + 2.0 * ui.spacing().button_padding.y);
            // A grid of fixed cells: the cover beside the counts and the
            // Open button. A cell is exactly as high as the row height the
            // virtualized list is told, so the last row of a page can always
            // be scrolled into view, at every font size.
            let cell = egui::vec2(
                GROUP_COVER_SIZE + spacing.x + GROUP_CELL_TEXT_EMS * text_height,
                GROUP_COVER_SIZE.max(text_height + spacing.y + button_height),
            );
            let columns = ((ui.available_width() + spacing.x) / (cell.x + spacing.x))
                .floor()
                .max(1.0) as usize;
            let grid_rows = rows.len().div_ceil(columns);
            let mut scroll = egui::ScrollArea::vertical()
                .id_source("match_unnamed_groups")
                .auto_shrink([false, false]);
            if self.match_groups.debug_scroll_to_end {
                let content = grid_rows as f32 * (cell.y + spacing.y) - spacing.y;
                scroll = scroll.vertical_scroll_offset((content - ui.available_height()).max(0.0));
            }
            scroll.show_rows(ui, cell.y, grid_rows, |ui, range| {
                for grid_row in range {
                    let (band, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), cell.y),
                        Sense::hover(),
                    );
                    let cells = rows.iter().skip(grid_row * columns).take(columns);
                    for (column, row) in cells.enumerate() {
                        let origin =
                            band.min + egui::vec2(column as f32 * (cell.x + spacing.x), 0.0);
                        let mut cell_ui = ui.child_ui(
                            egui::Rect::from_min_size(origin, cell),
                            egui::Layout::left_to_right(egui::Align::Min),
                        );
                        self.draw_match_face_crop(
                            &mut cell_ui,
                            &row["cover"],
                            GROUP_COVER_SIZE,
                            Sense::hover(),
                        );
                        cell_ui.vertical(|ui| {
                            ui.add(
                                egui::Label::new(format!(
                                    "{} faces · {} media",
                                    row["face_count"].as_u64().unwrap_or(0),
                                    row["media_count"].as_u64().unwrap_or(0)
                                ))
                                .truncate(true),
                            );
                            if ui.button("Open group").clicked() {
                                open = row["cluster_id"].as_str().map(str::to_string);
                            }
                        });
                    }
                }
            });
        }
        if reload {
            self.restart_match_group_reads();
        } else if self.match_groups.groups.is_null() {
            self.match_groups.groups = page;
        }
        if let Some(cluster_id) = open {
            self.set_match_groups_view(MatchGroupsView::Group(cluster_id));
        }
    }

    /// Named preset and the explicit, confirmed regroup. The numeric link
    /// similarity is set in Match settings (WP-089); here it is only named
    /// when a custom value is in force.
    fn draw_match_group_policy(&mut self, ui: &mut egui::Ui, page: &serde_json::Value) {
        let active = page["preset"].as_str().unwrap_or("strict").to_string();
        let mut choice = self
            .match_groups
            .preset_choice
            .clone()
            .unwrap_or_else(|| active.clone());
        ui.horizontal_wrapped(|ui| {
            ui.label("Grouping preset");
            for (value, label) in [("strict", "Strict"), ("balanced", "Balanced")] {
                if ui.selectable_label(choice == value, label).clicked() {
                    choice = value.to_string();
                    self.match_groups.preset_choice = Some(choice.clone());
                    self.match_groups.regroup_confirm = false;
                }
            }
            if !self.match_groups.regroup_confirm {
                if ui.button("Regroup all…").clicked() {
                    self.match_groups.regroup_confirm = true;
                }
            } else {
                ui.label(format!(
                    "Delete all unnamed groups and regroup with {}? Named people are not changed.",
                    if choice == "balanced" {
                        "Balanced"
                    } else {
                        "Strict"
                    }
                ));
                if ui.button("Confirm regroup").clicked() {
                    self.match_groups.preset_choice = Some(choice.clone());
                    // The intent file is written after the draw pass.
                    self.defer_match_action(|app, _| app.submit_match_regroup());
                }
                if ui.button("Cancel").clicked() {
                    self.match_groups.regroup_confirm = false;
                }
            }
        });
        if choice != active && !self.match_groups.regroup_confirm {
            ui.label(
                egui::RichText::new(
                    "The chosen preset takes effect only after a confirmed regroup.",
                )
                .small()
                .color(theme::ink_faint()),
            );
        }
        // WP-089: a value set with the Match settings slider is in force.
        if page["custom_link_similarity"].as_bool() == Some(true) {
            let value = page["link_similarity_hundredths"].as_u64().unwrap_or(60);
            ui.label(
                egui::RichText::new(format!(
                    "Custom link similarity {:.2} from Match settings is in force; regrouping with a preset replaces it.",
                    value as f64 / 100.0
                ))
                .small()
                .color(theme::ink_faint()),
            );
        }
    }

    fn draw_match_group_detail(&mut self, ui: &mut egui::Ui, cluster_id: &str) {
        if self.match_groups.detail.is_null()
            && !self.match_groups.detail_loading
            && !self.match_groups.detail_failed
        {
            self.defer_match_action(|app, ctx| app.request_match_group_detail(ctx));
        }
        // Taken out for the frame instead of cloned; put back below unless
        // the operator paged or left the group.
        let detail = std::mem::take(&mut self.match_groups.detail);
        let face_count = json_usize(&detail, "/face_count");
        let offset = json_usize(&detail, "/offset");
        let rows: &[serde_json::Value] =
            detail["rows"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let mut reload = false;
        let mut leave = false;
        ui.horizontal(|ui| {
            if ui.button("Back to groups").clicked() {
                leave = true;
            }
            ui.heading(format!(
                "Unnamed group · {face_count} faces · {} media",
                json_usize(&detail, "/media_count")
            ));
            if self.match_groups.detail_loading {
                ui.spinner();
            }
            if self.match_groups.detail_failed && ui.button("Retry").clicked() {
                reload = true;
            }
        });
        if leave {
            self.set_match_groups_view(MatchGroupsView::Groups);
            self.match_groups.groups = serde_json::Value::Null;
            return;
        }
        if self.match_groups.detail_failed && detail.is_null() {
            ui.label("This group could not be read. Choose Retry to read it again.");
            if reload {
                self.restart_match_group_reads();
            }
            return;
        }
        let selected = face_count.saturating_sub(self.match_groups.excluded.len());
        let mut open_similar = None;
        let similar: &[serde_json::Value] = detail["similar"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        // The faces are what this view is for: one row of them, and the
        // paging row above them, always keep their room. Everything else
        // scrolls on its own when it is taller than what is left, as with a
        // large font, a small window or a long preview.
        let pager_row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
        let faces_floor = FACE_TILE_SIZE + ui.spacing().item_spacing.y + pager_row;
        let controls_room = (ui.available_height() - faces_floor).max(FACE_TILE_SIZE);
        egui::ScrollArea::vertical()
            .id_source("match_unnamed_group_controls")
            .max_height(controls_room)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.label(format!(
                    "{selected} of {face_count} faces selected · weakest matches first · \
                     click a face to leave it out · right-click a face to open it in Media"
                ))
                .on_hover_text(
                    "A video face stands for its whole video track: naming it names every \
                     stored face of that track, over several steps when the track is long.",
                );
                self.draw_match_group_actions(ui, selected);
                if !similar.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Similar groups (may be the same person):");
                        for row in similar {
                            if ui
                                .button(format!(
                                    "Open {} faces",
                                    row["face_count"].as_u64().unwrap_or(0)
                                ))
                                .clicked()
                            {
                                open_similar = row["cluster_id"].as_str().map(str::to_string);
                            }
                        }
                    });
                }
            });
        if !rows.is_empty() || offset > 0 {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "Faces {}–{} of {face_count}",
                    if rows.is_empty() { 0 } else { offset + 1 },
                    offset + rows.len()
                ));
                if ui
                    .add_enabled(offset > 0, egui::Button::new("Previous faces"))
                    .clicked()
                {
                    self.match_groups.detail_offset = offset.saturating_sub(MEMBER_PAGE);
                    reload = true;
                }
                if ui
                    .add_enabled(
                        offset + rows.len() < face_count,
                        egui::Button::new("Next faces"),
                    )
                    .clicked()
                {
                    self.match_groups.detail_offset = offset.saturating_add(MEMBER_PAGE);
                    reload = true;
                }
            });
        }
        let columns = ((ui.available_width() + FACE_TILE_GAP) / (FACE_TILE_SIZE + FACE_TILE_GAP))
            .floor()
            .max(1.0) as usize;
        let grid_rows = rows.len().div_ceil(columns);
        let mut toggled = None;
        let mut show_in_media = None;
        egui::ScrollArea::vertical()
            .id_source("match_unnamed_group_faces")
            .auto_shrink([false, false])
            // Rows are one tile high; the scroller adds the row spacing.
            .show_rows(ui, FACE_TILE_SIZE, grid_rows, |ui, range| {
                for grid_row in range {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = FACE_TILE_GAP;
                        for row in rows.iter().skip(grid_row * columns).take(columns) {
                            let face_id = row["face_id"].as_str().unwrap_or_default();
                            let left_out = self.match_groups.excluded.contains(face_id);
                            let response = self
                                .draw_match_face_crop(
                                    ui,
                                    &row["crop"],
                                    FACE_TILE_SIZE,
                                    Sense::click(),
                                )
                                .on_hover_ui(|ui| {
                                    ui.label(
                                        "Click: leave this face out, or select it again.\n\
                                             Right-click: open its photo or video in Media.",
                                    );
                                });
                            if response.secondary_clicked() {
                                show_in_media =
                                    Some(row["crop"]["source_path"].as_str().map(str::to_string));
                            }
                            let stroke = if left_out {
                                egui::Stroke::new(1.0_f32, theme::ink_faint())
                            } else {
                                egui::Stroke::new(2.0_f32, theme::accent())
                            };
                            ui.painter()
                                .rect_stroke(response.rect, egui::Rounding::ZERO, stroke);
                            if left_out {
                                ui.painter().rect_filled(
                                    response.rect,
                                    egui::Rounding::ZERO,
                                    egui::Color32::from_black_alpha(150),
                                );
                            }
                            if response.clicked() {
                                toggled = Some((
                                    face_id.to_string(),
                                    row["track_id"].as_str().map(str::to_string),
                                ));
                            }
                        }
                    });
                }
            });
        match show_in_media {
            Some(Some(path)) => {
                self.defer_match_action(move |app, _| app.open_match_group_face_in_media(&path));
            }
            Some(None) => {
                self.match_groups.error =
                    Some("The file of this face is not available in this workspace".to_string());
            }
            None => {}
        }
        if let Some((face_id, track_id)) = toggled {
            // Naming takes a video track whole, so the faces of one track
            // on this page are left out and taken back together.
            let mut faces = vec![face_id.clone()];
            if let Some(track_id) = track_id.as_deref() {
                faces.extend(
                    rows.iter()
                        .filter(|row| row["track_id"].as_str() == Some(track_id))
                        .filter_map(|row| row["face_id"].as_str())
                        .filter(|other| *other != face_id)
                        .map(str::to_string),
                );
            }
            if self.match_groups.excluded.contains(&face_id) {
                for face in &faces {
                    self.match_groups.excluded.remove(face);
                }
            } else if self.match_groups.excluded.len() + faces.len() <= EXCLUDED_LIMIT {
                self.match_groups.excluded.extend(faces);
            } else {
                self.match_groups.error = Some(format!(
                    "At most {EXCLUDED_LIMIT} faces can be left out of one naming action"
                ));
            }
            // A reviewed preview, or one still being computed, no longer
            // matches the selection.
            self.discard_match_group_plan();
        }
        if let Some(next) = open_similar {
            // The chosen Person is kept so the similar group can be named
            // with the same explicit choice, preview and confirmation.
            let target = self.match_groups.target.clone();
            self.set_match_groups_view(MatchGroupsView::Group(next));
            self.match_groups.target = target;
        } else if reload {
            self.restart_match_group_reads();
        } else if self.match_groups.detail.is_null()
            && self.match_groups.view == MatchGroupsView::Group(cluster_id.to_string())
        {
            self.match_groups.detail = detail;
        }
    }

    fn draw_match_group_actions(&mut self, ui: &mut egui::Ui, selected: usize) {
        // A preview is the confirmation surface. It replaces the choosers,
        // so the faces below keep their room and nothing can be changed
        // under a reviewed preview. Cancel preview brings the choosers back.
        if !self.match_groups.plan.is_null() {
            self.draw_match_group_plan(ui);
            return;
        }
        let listed = self.match_groups.autocomplete.clone();
        let likely = listed["likely"].as_array().cloned().unwrap_or_default();
        let others = listed["rows"].as_array().cloned().unwrap_or_default();
        let busy = self.match_groups.plan_loading || self.match_groups.run.is_some();
        let mut query = self.match_groups.name_query.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label("Who is this?");
            let edit = ui.add(
                egui::TextEdit::singleline(&mut query)
                    .hint_text("Person name")
                    .desired_width(220.0),
            );
            if edit.changed() {
                self.match_groups.name_query = query.clone();
                // Typing never selects or keeps a Person.
                self.match_groups.target = None;
                self.discard_match_group_plan();
                self.defer_match_action(|app, ctx| app.request_match_group_autocomplete(ctx));
            }
            let name = query.trim().to_string();
            // A name that is already listed, or already chosen, is picked
            // from the list instead of created a second time.
            let exists = likely.iter().chain(others.iter()).any(|row| {
                row["display_name"]
                    .as_str()
                    .is_some_and(|listed| listed.eq_ignore_ascii_case(&name))
            });
            if !name.is_empty()
                && ui
                    .add_enabled(
                        !busy && !exists && self.match_groups.target.is_none(),
                        egui::Button::new(format!("Create person ‘{name}’")),
                    )
                    .clicked()
            {
                self.defer_match_action(|app, ctx| app.request_match_group_create_person(ctx));
            }
            if self.match_groups.autocomplete_loading || self.match_groups.likely_loading {
                ui.spinner();
            }
        });
        let mut chosen = None;
        if !likely.is_empty() {
            ui.label(
                egui::RichText::new(
                    "Listed first: people whose confirmed faces are close to this group",
                )
                .small()
                .color(theme::ink_faint()),
            );
        }
        ui.horizontal_wrapped(|ui| {
            for row in likely.iter().chain(others.iter()).take(16) {
                let (Some(person_id), Some(name)) =
                    (row["person_id"].as_str(), row["display_name"].as_str())
                else {
                    continue;
                };
                let is_target = self
                    .match_groups
                    .target
                    .as_ref()
                    .is_some_and(|(id, _)| id == person_id);
                if ui.selectable_label(is_target, name).clicked() {
                    chosen = Some((person_id.to_string(), name.to_string()));
                }
            }
        });
        if let Some(target) = chosen {
            self.match_groups.target = Some(target);
            self.discard_match_group_plan();
        }
        let target_name = self
            .match_groups
            .target
            .as_ref()
            .map(|(_, name)| name.clone());
        ui.horizontal_wrapped(|ui| {
            if let Some(name) = &target_name {
                if ui
                    .add_enabled(
                        !busy && selected > 0,
                        egui::Button::new(format!("Preview: name as {name}")),
                    )
                    .clicked()
                {
                    self.defer_match_action(|app, ctx| {
                        app.request_match_group_plan(ctx, "assign_person")
                    });
                }
            } else {
                ui.label(
                    egui::RichText::new("Choose or create a person to name this group")
                        .color(theme::ink_faint()),
                );
            }
            if ui
                .add_enabled(!busy && selected > 0, egui::Button::new("Ignore faces…"))
                .clicked()
            {
                self.defer_match_action(|app, ctx| {
                    app.request_match_group_plan(ctx, "ignore_face")
                });
            }
            if ui
                .add_enabled(!busy && selected > 0, egui::Button::new("Not a face…"))
                .clicked()
            {
                self.defer_match_action(|app, ctx| app.request_match_group_plan(ctx, "not_a_face"));
            }
            // Every step the last run applied is undone together, newest
            // first. The button says what that run did.
            if let Some(last) = self.match_groups.undo_runs.last() {
                if ui
                    .add_enabled(!busy, egui::Button::new("Undo last action"))
                    .on_hover_text(format!("Undo {}", last.label))
                    .clicked()
                {
                    self.start_match_group_undo();
                }
            }
            if self.match_groups.plan_loading {
                ui.spinner();
            }
        });
        if let Some(error) = self.match_groups.plan_error.clone() {
            ui.colored_label(theme::warn_ink(), error);
        }
    }

    /// The preview is the confirmation surface: exact counts first, then one
    /// explicit confirm button. Nothing is preselected or applied silently.
    fn draw_match_group_plan(&mut self, ui: &mut egui::Ui) {
        if self.match_groups.plan.is_null() {
            return;
        }
        // Taken out for the frame instead of cloned: it lists every face.
        let plan = std::mem::take(&mut self.match_groups.plan);
        let action = plan["action"].as_str().unwrap_or_default();
        let run_faces = json_usize(&plan, "/run_faces");
        let run_media = json_usize(&plan, "/run_media");
        let run_members = json_usize(&plan, "/run_members");
        let run_tracks = json_usize(&plan, "/run_video_tracks");
        let skipped_tracks = json_usize(&plan, "/skipped_tracks");
        let partial_tracks = json_usize(&plan, "/partial_tracks");
        let selectable = json_usize(&plan, "/selectable_faces");
        let skipped = json_usize(&plan, "/skipped_stale_faces");
        let step = &plan["step"];
        let step_faces = json_usize(step, "/batch_faces");
        let verb = match action {
            "assign_person" => format!(
                "name {run_faces} faces as {}",
                plan["target_name"].as_str().unwrap_or("the chosen person")
            ),
            "ignore_face" => format!("ignore {run_faces} faces"),
            _ => format!("mark {run_faces} faces as not a face"),
        };
        let mut confirm = false;
        let mut cancel = false;
        ui.group(|ui| {
            ui.label(format!("Preview: {verb} · {run_media} media"));
            if step["requires_batch_preflight"] == true {
                ui.label(format!(
                    "First step: {}",
                    format_batch_correction_delta(group_action_label(action), &step["preview"])
                ));
            }
            if step_faces > 0 && run_faces > step_faces {
                ui.label(format!(
                    "Applied in steps of up to {step_faces} faces, because one stored \
                     operation is limited in size. Every step is checked against the store \
                     again before it is applied, and Undo last action reverses all of them."
                ));
            }
            if run_tracks > 0 {
                ui.label(format!(
                    "Video tracks included: {run_tracks}. Every stored face of a track is \
                     named with it, over several steps when the track is long; {} of the \
                     {run_faces} faces are not shown in this group.",
                    run_faces.saturating_sub(run_members)
                ));
            }
            if partial_tracks > 0 {
                ui.label(format!(
                    "{partial_tracks} video track(s) are longer than one confirmation covers. \
                     Preview again afterwards to finish them."
                ));
            }
            if selectable > run_members + skipped {
                ui.label(format!(
                    "One confirmation covers {run_members} of {selectable} selected faces. \
                     Preview again afterwards for the rest."
                ));
            }
            if skipped > 0 {
                ui.label(format!(
                    "Faces skipped: {skipped} (no longer unassigned, excluded from this \
                     person, or their video track is left out)."
                ));
            }
            if skipped_tracks > 0 {
                ui.label(format!(
                    "Video tracks left out: {skipped_tracks} (still being tracked, holding \
                     another person or an ignored face, shared with another group, or with \
                     a face you left out). Correct those in the Viewer."
                ));
            }
            ui.horizontal(|ui| {
                if run_faces > 0 && step_faces > 0 {
                    if ui.button(format!("Confirm: {verb}")).clicked() {
                        confirm = true;
                    }
                } else {
                    ui.colored_label(theme::warn_ink(), "No selected face can be changed.");
                }
                if ui.button("Cancel preview").clicked() {
                    cancel = true;
                }
            });
        });
        if cancel {
            return;
        }
        self.match_groups.plan = plan;
        if confirm {
            // The run starts after the draw pass; nothing is written here.
            self.defer_match_action(|app, ctx| app.start_match_group_run(ctx));
        }
    }

    fn draw_match_ungrouped(&mut self, ui: &mut egui::Ui) {
        if self.match_groups.ungrouped.is_null()
            && !self.match_groups.ungrouped_loading
            && !self.match_groups.ungrouped_failed
        {
            self.defer_match_action(|app, ctx| app.request_match_ungrouped(ctx));
        }
        let page = self.match_groups.ungrouped.clone();
        let rows = page["media_keys"].as_array().cloned().unwrap_or_default();
        let next_after = page["next_after"].as_str().map(str::to_string);
        let page_number = self.match_groups.ungrouped_trail.len() + 1;
        ui.heading("Ungrouped media");
        ui.label(
            egui::RichText::new(
                "Media with a face that grouping looked at and left in no group: too few \
                 photos of that face so far, or a face that fits more than one group. \
                 Faces you named or set aside, and faces below the size or quality floor, \
                 are not listed.",
            )
            .small()
            .color(theme::ink_faint()),
        );
        let mut reload = false;
        ui.horizontal(|ui| {
            ui.label(format!("Page {page_number} · {} media", rows.len()));
            if ui
                .add_enabled(page_number > 1, egui::Button::new("Previous media"))
                .clicked()
            {
                self.match_groups.ungrouped_after =
                    self.match_groups.ungrouped_trail.pop().unwrap_or_default();
                reload = true;
            }
            if ui
                .add_enabled(next_after.is_some(), egui::Button::new("Next media"))
                .clicked()
            {
                if let Some(next) = next_after.clone() {
                    let shown = std::mem::replace(&mut self.match_groups.ungrouped_after, next);
                    self.match_groups.ungrouped_trail.push(shown);
                    reload = true;
                }
            }
            if self.match_groups.ungrouped_failed && ui.button("Retry").clicked() {
                reload = true;
            }
            if self.match_groups.ungrouped_loading {
                ui.spinner();
            }
        });
        if reload {
            self.match_groups.ungrouped = serde_json::Value::Null;
            self.restart_match_group_reads();
            return;
        }
        if rows.is_empty() {
            if !self.match_groups.ungrouped_loading && !page.is_null() {
                ui.label("No ungrouped indexed media.");
            }
            return;
        }
        // Every row is exactly one body text row high, at every font size,
        // so the last row of a page can always be scrolled into view.
        let row_height = ui.text_style_height(&egui::TextStyle::Body);
        let mut scroll = egui::ScrollArea::vertical()
            .id_source("match_ungrouped_media")
            .auto_shrink([false, false]);
        if self.match_groups.debug_scroll_to_end {
            let spacing = ui.spacing().item_spacing.y;
            let content = rows.len() as f32 * (row_height + spacing) - spacing;
            scroll = scroll.vertical_scroll_offset((content - ui.available_height()).max(0.0));
        }
        scroll.show_rows(ui, row_height, rows.len(), |ui, range| {
            for index in range {
                let (band, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), row_height),
                    Sense::hover(),
                );
                ui.child_ui(band, egui::Layout::left_to_right(egui::Align::Center))
                    .add(
                        egui::Label::new(elide_middle(rows[index].as_str().unwrap_or("?"), 100))
                            .truncate(true),
                    );
            }
        });
    }

    /// Deterministic inspector fixtures with synthetic identities only.
    pub(super) fn debug_match_groups_fixture(&mut self, preset: &str) -> bool {
        let known = matches!(
            preset,
            "groups"
                | "groups_empty"
                | "groups_running"
                | "groups_waiting"
                | "groups_large"
                | "groups_large_end"
                | "groups_large_last"
                | "group_detail"
                | "group_preview"
                | "group_over_limit"
                | "group_tracks"
                | "group_running"
                | "group_large"
                | "ungrouped"
                | "ungrouped_end"
                | "ungrouped_last"
        );
        self.match_groups = MatchGroupsUi::default();
        if !known {
            return false;
        }
        // `*_end` presets show the last row of a full page.
        self.match_groups.debug_scroll_to_end = preset.ends_with("_end");
        self.match_subview = MatchSubview::Unidentified;
        let cover = Self::debug_match_cover_path().to_string_lossy().to_string();
        let crop = |index: usize| {
            serde_json::json!({
                "face_id": format!("fixture-face-{index:05}"),
                "media_key": format!("fixture/group-{index:05}.jpg"),
                "kind": if index % 11 == 10 { "video" } else { "image" },
                "source_path": cover,
                "bounds_normalized": [0.2, 0.2, 0.4, 0.4],
                "source_width": 64,
                "source_height": 64,
            })
        };
        let (total_groups, page_len, groups_offset) = match preset {
            "groups_empty" => (0_usize, 0_usize, 0_usize),
            "groups_large" | "groups_large_end" => (10_000, GROUP_PAGE, 0),
            "groups_large_last" => (10_000, 16, 9_984),
            _ => (12, 12, 0),
        };
        self.match_groups.groups_offset = groups_offset;
        self.match_groups.groups = serde_json::json!({
            "total_groups": total_groups,
            "total_grouped_faces": total_groups * 9,
            "offset": groups_offset,
            "limit": GROUP_PAGE,
            "preset": "strict",
            "policy_version": "unnamed-grouping-policy-v1",
            "pending": matches!(preset, "groups_running" | "groups_waiting"),
            "model_ready": preset != "groups_waiting",
            "rows": (groups_offset..groups_offset + page_len).map(|index| serde_json::json!({
                "cluster_id": format!("fixture-group-{index:05}"),
                "face_count": 40 - (index % 37),
                "media_count": 38 - (index % 37),
                "family_count": 30 - (index % 27),
                "cover": crop(index),
            })).collect::<Vec<_>>(),
        });
        self.match_groups.preset_choice = Some("strict".to_string());
        if matches!(
            preset,
            "group_detail"
                | "group_preview"
                | "group_over_limit"
                | "group_tracks"
                | "group_running"
                | "group_large"
        ) {
            let cluster_id = "fixture-group-00000".to_string();
            let face_count = if preset == "group_large" { 5_000 } else { 23 };
            let page_rows = face_count.min(MEMBER_PAGE);
            self.match_groups.view = MatchGroupsView::Group(cluster_id.clone());
            self.match_groups.detail = serde_json::json!({
                "cluster_id": cluster_id,
                "face_count": face_count,
                "media_count": face_count - 2,
                "family_count": face_count - 3,
                "offset": 0,
                "limit": MEMBER_PAGE,
                "schema_generation": "fixture-schema",
                "model_generation": "fixture-model",
                "identity_revision": 4,
                "catalog_revision": 7,
                "rows": (0..page_rows).map(|index| serde_json::json!({
                    "face_id": format!("fixture-face-{index:05}"),
                    "face_revision": 1,
                    "media_key": format!("fixture/group-{index:05}.jpg"),
                    "media_fingerprint": format!("{index:064x}"),
                    // The video faces of the track preset belong to tracks.
                    "track_id": (preset == "group_tracks" && index % 11 == 10)
                        .then(|| format!("fixture-track-{}", index / 11)),
                    "crop": crop(index),
                })).collect::<Vec<_>>(),
                "similar": [{
                    "cluster_id": "fixture-group-00001",
                    "face_count": 9,
                    "media_count": 9,
                    "family_count": 8,
                }],
            });
            self.match_groups.excluded = BTreeSet::from(["fixture-face-00002".to_string()]);
            self.match_groups.name_query = "Per".to_string();
            self.match_groups.likely = vec!["person-00003".to_string()];
            self.match_groups.likely_for = Some(cluster_id);
            self.match_groups.autocomplete = serde_json::json!({
                "likely": [{"person_id": "person-00003", "display_name": "Person 00003", "catalog_revision": 7}],
                "rows": (0..3).map(|index| serde_json::json!({
                    "person_id": format!("person-{index:05}"),
                    "display_name": format!("Person {index:05}"),
                    "catalog_revision": 7,
                })).collect::<Vec<_>>(),
            });
            // An earlier naming of this session is what Undo offers.
            self.match_groups.undo_runs = vec![UndoRun {
                label: "naming 12 faces as Person 00001".to_string(),
                operations: vec!["fixture-operation".to_string()],
            }];
            if preset == "group_running" {
                self.match_groups.run = Some(MatchGroupRun {
                    undo: false,
                    cluster_id: "fixture-group-00000".to_string(),
                    action: "assign_person".to_string(),
                    target: Some(("person-00003".to_string(), "Person 00003".to_string())),
                    remaining: (80..400)
                        .map(|index| format!("fixture-face-{index:05}"))
                        .collect(),
                    track_of: BTreeMap::new(),
                    named_tracks: BTreeSet::new(),
                    undo_queue: Vec::new(),
                    total: 400,
                    done: 80,
                    skipped: 0,
                    operations: vec!["fixture-operation-1".to_string()],
                    step_faces: Vec::new(),
                    step_operation: None,
                    ready: None,
                    // No intent id: a fixture has no step in the pipeline.
                    action_id: None,
                    phase: RunPhase::Applying,
                    stop: false,
                    busy_retries: 0,
                    undo_label: String::new(),
                    sequence: 1,
                });
            }
            if matches!(
                preset,
                "group_preview" | "group_over_limit" | "group_tracks"
            ) {
                // `group_over_limit` is a group larger than one confirmation.
                // `group_tracks` names two video tracks whole, with 18 stored
                // faces the group does not show, and leaves one track out.
                let large = preset == "group_over_limit";
                let tracks = preset == "group_tracks";
                let run_members = if large { 1_024 } else { 22 };
                let run_faces = if tracks { 40 } else { run_members };
                let step_faces = if large { 40 } else { run_faces };
                self.match_groups.target =
                    Some(("person-00003".to_string(), "Person 00003".to_string()));
                self.match_groups.plan = serde_json::json!({
                    "action": "assign_person",
                    "target_id": "person-00003",
                    "target_name": "Person 00003",
                    "cluster_id": "fixture-group-00000",
                    "selectable_faces": if large { 4_999 } else { run_members + usize::from(tracks) },
                    "skipped_stale_faces": usize::from(tracks),
                    "run_face_ids": (0..run_faces)
                        .map(|index| format!("fixture-face-{index:05}"))
                        .collect::<Vec<_>>(),
                    "run_faces": run_faces,
                    "run_members": run_members,
                    "run_video_tracks": if tracks { 2 } else { 0 },
                    "skipped_tracks": usize::from(tracks),
                    "run_media": run_members,
                    "run_limit": 1_024,
                    "step": {
                        "batch_faces": step_faces,
                        "batch_limit": 96,
                        "requires_batch_preflight": true,
                        "request": serde_json::Value::Null,
                        "preview": {
                            "preview_id": "fixture-preview",
                            "action": "assign_person",
                            "affected_counts": {
                                "persons": 1, "looks": 0, "faces": step_faces, "media": step_faces,
                            },
                            "delta_counts": {
                                "persons": 0, "looks": 0, "template_sets": 0, "faces": 0,
                                "embeddings": 0, "assignments": step_faces, "constraints": 0,
                                "trusted_members": 0, "trusted_search": 0, "dispositions": 0,
                                "suggestions": 0,
                            },
                            "required_reversible_rows": step_faces,
                            "correction_delta_row_limit": 4_096,
                            "within_limit": true,
                        },
                    },
                });
            }
        }
        if matches!(preset, "ungrouped" | "ungrouped_end" | "ungrouped_last") {
            let last = preset == "ungrouped_last";
            let offset = if last { 5_120 } else { 0 };
            let rows = if last { 9 } else { UNGROUPED_PAGE };
            let key = |index: usize| format!("fixture/ungrouped-{index:05}.jpg");
            self.match_groups.view = MatchGroupsView::Ungrouped;
            // The last page is the twenty-first: twenty pages lie before it.
            if last {
                self.match_groups.ungrouped_after = key(offset - 1);
                self.match_groups.ungrouped_trail = (0..offset / UNGROUPED_PAGE)
                    .map(|page| match page {
                        0 => String::new(),
                        page => key(page * UNGROUPED_PAGE - 1),
                    })
                    .collect();
            }
            self.match_groups.ungrouped = serde_json::json!({
                "after": self.match_groups.ungrouped_after,
                "limit": UNGROUPED_PAGE,
                "has_more": !last,
                "next_after": (!last).then(|| key(offset + rows - 1)),
                "media_keys": (offset..offset + rows).map(key).collect::<Vec<_>>(),
            });
        }
        true
    }

    /// Configured UI font size, so an inspector preset can restore it.
    pub(crate) fn debug_font_size_pt(&self) -> f32 {
        self.font_size_pt
    }

    /// Whether the fixture face crops reached the texture cache.
    pub(crate) fn debug_match_group_crops_loaded(&mut self) -> Result<bool, String> {
        let path = Self::debug_match_cover_path().to_string_lossy().to_string();
        let Some(crop) = ThumbCrop::from_normalized([0.2, 0.2, 0.4, 0.4], FACE_CROP_MARGIN) else {
            return Err("fixture face crop is invalid".to_string());
        };
        let key = ThumbKey {
            path,
            edge: FACE_CROP_EDGE,
            crop: Some(crop),
        };
        if self.thumb_textures.get(&key).is_some() {
            return Ok(true);
        }
        if self
            .thumb_engine
            .as_ref()
            .is_some_and(|engine| engine.key_failed(&key))
        {
            return Err("Match inspector face crop failed to decode".to_string());
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    //! State transitions of the Unidentified view that no fixture image can
    //! show: what a run does when a step is turned away, lost or fails, and
    //! which read results a view adopts. Nothing here draws.
    use super::*;

    fn app(name: &str) -> (FacialApp, egui::Context) {
        let root = std::env::temp_dir().join(format!(
            "facial-wp089-view-{name}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let ctx = egui::Context::default();
        let (app, _) = FacialApp::debug_person_search_fixture(
            &ctx,
            crate::config::load_config(),
            &root,
            Vec::new(),
        )
        .unwrap();
        (app, ctx)
    }

    fn run(undo: bool, action_id: &str) -> MatchGroupRun {
        MatchGroupRun {
            undo,
            cluster_id: "fixture-group".to_string(),
            action: if undo { "undo" } else { "assign_person" }.to_string(),
            target: (!undo).then(|| ("person-1".to_string(), "Person 1".to_string())),
            remaining: vec!["face-1".to_string(), "face-2".to_string()],
            track_of: BTreeMap::from([("face-2".to_string(), "track-1".to_string())]),
            named_tracks: BTreeSet::new(),
            undo_queue: if undo {
                vec!["operation-1".to_string(), "operation-2".to_string()]
            } else {
                Vec::new()
            },
            total: 2,
            done: 0,
            skipped: 0,
            operations: Vec::new(),
            step_faces: vec!["face-1".to_string()],
            step_operation: (!undo).then(|| "operation-step".to_string()),
            ready: None,
            action_id: Some(action_id.to_string()),
            phase: RunPhase::Applying,
            stop: false,
            busy_retries: 0,
            undo_label: "naming 2 faces as Person 1".to_string(),
            sequence: 1,
        }
    }

    #[test]
    fn wp089_a_run_survives_a_turned_away_step_and_ends_on_a_lost_or_failed_one() {
        let (mut app, ctx) = app("run");

        // The busy pipeline turned an undo step away: nothing was applied,
        // so the same step is offered again, a bounded number of times.
        app.match_groups.run = Some(run(true, "step-1"));
        app.after_match_correction_rejected_for_groups(
            &ctx,
            "another-step",
            "match_operation_busy",
        );
        assert_eq!(
            app.match_groups.run.as_ref().unwrap().phase,
            RunPhase::Applying
        );
        app.after_match_correction_rejected_for_groups(&ctx, "step-1", "match_operation_busy");
        {
            let run = app.match_groups.run.as_ref().unwrap();
            assert_eq!(run.phase, RunPhase::Ready);
            assert_eq!((run.busy_retries, run.undo_queue.len()), (1, 2));
            assert!(run.action_id.is_none());
        }
        for attempt in 0..RUN_BUSY_RETRIES {
            let run = app.match_groups.run.as_mut().unwrap();
            run.phase = RunPhase::Applying;
            run.action_id = Some(format!("retry-{attempt}"));
            app.after_match_correction_rejected_for_groups(
                &ctx,
                &format!("retry-{attempt}"),
                "match_operation_busy",
            );
        }
        // It never waits forever: after the last retry the run ends and both
        // steps stay undoable under the same label.
        assert!(app.match_groups.run.is_none());
        assert!(app
            .match_groups
            .note
            .as_ref()
            .unwrap()
            .contains("stayed busy"));
        assert_eq!(
            app.match_groups.undo_runs,
            vec![UndoRun {
                label: "naming 2 faces as Person 1".to_string(),
                operations: vec!["operation-1".to_string(), "operation-2".to_string()],
            }]
        );

        // An undo step the store refuses is dropped, so it cannot block the
        // steps before it; a stale revision is not such a refusal.
        app.match_groups.undo_runs.clear();
        app.match_groups.run = Some(run(true, "undo-1"));
        app.after_match_correction_failed_for_groups("undo-1", "stale catalog revision");
        assert_eq!(app.match_groups.undo_runs[0].operations.len(), 2);
        app.match_groups.undo_runs.clear();
        app.match_groups.run = Some(run(true, "undo-2"));
        app.after_match_correction_failed_for_groups("undo-2", "operation was already undone");
        assert_eq!(
            app.match_groups.undo_runs[0].operations,
            vec!["operation-1".to_string()]
        );
        assert!(app
            .match_groups
            .note
            .as_ref()
            .unwrap()
            .contains("could not be undone"));

        // A naming step whose outcome the database did not report is kept
        // for Undo; a step that plainly failed is not.
        app.match_groups.undo_runs.clear();
        app.match_groups.run = Some(run(false, "step-2"));
        app.after_match_correction_failed_for_groups(
            "step-2",
            "safe_unit_timeout; commit_outcome_unknown",
        );
        assert_eq!(
            app.match_groups.undo_runs[0].operations,
            vec!["operation-step".to_string()]
        );
        app.match_groups.undo_runs.clear();
        app.match_groups.run = Some(run(false, "step-3"));
        app.after_match_correction_failed_for_groups("step-3", "stale Match correction fence");
        assert!(app.match_groups.undo_runs.is_empty());
        assert!(!app.match_groups.note.as_ref().unwrap().contains("in part"));

        // A run that ends inside a video track says that the track is named
        // only in part: a face of track-1 was named, face-2 of it is left.
        let mut inside = run(false, "step-3b");
        inside.named_tracks.insert("track-1".to_string());
        app.match_groups.run = Some(inside);
        app.after_match_correction_failed_for_groups("step-3b", "stale Match correction fence");
        assert!(app
            .match_groups
            .note
            .as_ref()
            .unwrap()
            .contains("1 video track(s) are named only in part"));

        // A submitted step that neither the queue nor the running correction
        // carries any more was dropped on the way: the run ends.
        app.match_groups.run = Some(run(false, "step-4"));
        app.queued_match_correction_intent = Some("step-4".to_string());
        app.pump_match_group_run(&ctx);
        assert!(app.match_groups.run.is_some());
        app.queued_match_correction_intent = None;
        app.pending_match_model_intent = Some("step-4".to_string());
        app.pump_match_group_run(&ctx);
        assert!(app.match_groups.run.is_some());
        app.pending_match_model_intent = None;
        app.pump_match_group_run(&ctx);
        assert!(app.match_groups.run.is_none());
        assert!(app
            .match_groups
            .note
            .as_ref()
            .unwrap()
            .contains("dropped before it ran"));

        // Clear all, import and restore leave nothing here to undo.
        app.match_groups.undo_runs.push(UndoRun {
            label: "ignoring 2 faces".to_string(),
            operations: vec!["operation-9".to_string()],
        });
        app.forget_match_group_undo();
        assert!(app.match_groups.undo_runs.is_empty());
    }

    #[test]
    fn wp089_a_view_adopts_only_the_read_it_last_asked_for() {
        let (mut app, ctx) = app("reads");
        let page = |offset: usize| serde_json::json!({"offset": offset, "limit": GROUP_PAGE, "total_groups": 500, "rows": []});

        // The list's timer read is in flight when the operator pages on. Its
        // result belongs to the old page: it neither swallows the click nor
        // puts the old page back.
        app.match_groups.groups_loading = true;
        let polled = app.match_groups.generation;
        app.match_groups.groups_offset = 64;
        app.match_groups.groups = serde_json::Value::Null;
        app.restart_match_group_reads();
        assert!(!app.match_groups.groups_loading);
        app.match_groups.groups_loading = true;
        app.apply_match_group_work(&ctx, polled, MatchGroupWork::Groups, Ok(page(0)));
        assert!(app.match_groups.groups.is_null());
        assert_eq!(app.match_groups.groups_offset, 64);
        assert!(app.match_groups.groups_loading);
        let current = app.match_groups.generation;
        app.apply_match_group_work(&ctx, current, MatchGroupWork::Groups, Ok(page(64)));
        assert_eq!(app.match_groups.groups["offset"], 64);
        assert!(!app.match_groups.groups_loading);

        // A group that cannot be read is not a group that is gone: the view,
        // the faces left out and the chosen Person stay.
        let cluster_id = "fixture-group".to_string();
        app.set_match_groups_view(MatchGroupsView::Group(cluster_id.clone()));
        app.match_groups.excluded = BTreeSet::from(["face-7".to_string()]);
        app.match_groups.target = Some(("person-1".to_string(), "Person 1".to_string()));
        let current = app.match_groups.generation;
        app.apply_match_group_work(
            &ctx,
            current,
            MatchGroupWork::Detail(cluster_id.clone()),
            Err("safe_unit_timeout: database owner queue deadline".to_string()),
        );
        assert_eq!(
            app.match_groups.view,
            MatchGroupsView::Group(cluster_id.clone())
        );
        assert!(app.match_groups.detail_failed);
        assert_eq!(app.match_groups.excluded.len(), 1);
        assert!(app.match_groups.target.is_some());
        // Only the store saying that the group does not exist leaves it.
        app.apply_match_group_work(
            &ctx,
            current,
            MatchGroupWork::Detail(cluster_id.clone()),
            Err(format!("unnamed group {cluster_id} does not exist")),
        );
        assert_eq!(app.match_groups.view, MatchGroupsView::Groups);
        assert!(app.match_groups.excluded.is_empty());

        // A preview of a group that changed since it was shown is not
        // adopted; the group is read again first.
        app.set_match_groups_view(MatchGroupsView::Group(cluster_id.clone()));
        app.match_groups.detail = serde_json::json!({"cluster_id": cluster_id, "face_count": 5});
        app.match_groups.plan_loading = true;
        let (current, sequence) = (app.match_groups.generation, app.match_groups.plan_sequence);
        let plan = |group_faces: u64| serde_json::json!({"cluster_id": "fixture-group", "group_faces": group_faces, "run_faces": 5});
        app.apply_match_group_work(
            &ctx,
            current,
            MatchGroupWork::Plan {
                cluster_id: cluster_id.clone(),
                sequence,
            },
            Ok(plan(6)),
        );
        assert!(app.match_groups.plan.is_null());
        assert!(app.match_groups.detail.is_null());
        assert!(app.match_groups.plan_error.is_some());
        app.match_groups.detail = serde_json::json!({"cluster_id": cluster_id, "face_count": 6});
        app.apply_match_group_work(
            &ctx,
            current,
            MatchGroupWork::Plan {
                cluster_id,
                sequence,
            },
            Ok(plan(6)),
        );
        assert_eq!(app.match_groups.plan["run_faces"], 5);

        // Another workspace starts empty, with counters past every value
        // handed out so far, so a late result of this one is never adopted.
        app.match_groups.undo_runs.push(UndoRun {
            label: "ignoring 1 faces".to_string(),
            operations: vec!["operation-1".to_string()],
        });
        let before = app.match_groups.generation;
        let fresh = app.match_groups.fresh();
        assert_eq!(fresh.generation, before + 1);
        assert_eq!(fresh.plan_sequence, app.match_groups.plan_sequence + 1);
        assert!(fresh.undo_runs.is_empty() && fresh.plan.is_null());

        // The ungrouped receipt carries the continuation of the next page.
        let receipt = match_ungrouped_receipt(&serde_json::json!({
            "after": "",
            "limit": 256,
            "has_more": true,
            "next_after": "fixture/loose-1.jpg",
            "media_keys": ["fixture/loose-0.jpg", "fixture/loose-1.jpg"],
        }));
        assert_eq!(receipt["navigation"]["applied_after"], "");
        assert_eq!(receipt["next_after"], "fixture/loose-1.jpg");
        assert_eq!(receipt["rows_on_page"], 2);
    }
}
