//! WP-089: the unnamed-group background worker and the read and naming
//! routes over unnamed face groups. Grouping never touches identity truth;
//! naming goes through the existing previewed batch-correction route.
use super::*;
use crate::match_store::{
    GroupSelectionScope, GroupingPreset, GroupingRunCache, GroupingStep, HoldReason, MatchStore,
    ResourceRequest, GROUP_SELECTION_LIMIT,
};

const GROUPING_WORKER_NAME: &str = "facial-match-grouping";
/// Durable label for a grouping failure in the pending-failure diagnostics.
const GROUPING_FAILURE_OWNER: &str = "unnamed-grouping";
const GROUPING_ERROR_LIMIT: u32 = 8;
/// Longest time maintenance waits for an already admitted grouping unit.
const GROUPING_SETTLE_WAIT_MS: u64 = 3_000;
/// Faces considered for one naming step. One persisted correction operation
/// is bounded in serialized size, which a few dozen faces already reach, so
/// a step is sized exactly from these candidates and is usually smaller.
const GROUP_STEP_CANDIDATES: usize = 96;

enum GroupingUnit {
    Idle,
    Held,
    Pressure,
    Advanced,
}

fn grouping_resource_request() -> ResourceRequest {
    ResourceRequest {
        worker_memory_bytes: 0,
        admitted_items: 1,
        queued_items: 1,
        queued_bytes: 64 * 1024,
        cpu_inference: 0,
        decoded_bytes: 0,
        gpu_vram_bytes: 0,
        surreal_writes: 1,
        vector_index_builds: 0,
    }
}

/// A database request that ran out of time before it was dispatched. Nothing
/// was written and the outcome is known, so the unit can simply be repeated.
/// A timeout after dispatch always carries `commit_outcome_unknown`.
fn grouping_unit_not_dispatched(error: &str) -> bool {
    error.contains("safe_unit_timeout")
        && !match_database_outcome_unknown(error)
        && !error.contains("database_owner_exit_pending")
        && !error.contains("database_owner_epoch_changed")
}

/// The unit never got the database lane: foreground work, such as a naming
/// preview or a Media read, held it for the whole unit deadline.
fn grouping_unit_starved(error: &str) -> bool {
    grouping_unit_not_dispatched(error) && error.contains("database owner queue deadline")
}

/// Only an unknown commit outcome or a lost database owner needs operator
/// recovery. A unit that merely ran out of time must not quarantine Match
/// while the operator is naming groups.
fn grouping_requires_recovery(error: &str) -> bool {
    match_database_requires_recovery(error) && !grouping_unit_not_dispatched(error)
}

/// One bounded unit. The unit opens first, so the admission read runs on the
/// background database lane and inside the 2,000 ms deadline. Admission is
/// decided before any grouping work, so no unit does work after operator
/// pause or a transient hold. The resource lease and the database unit are
/// released on every path by RAII.
fn run_match_grouping_unit(
    store: &MatchStore,
    cache: &mut GroupingRunCache,
) -> Result<GroupingUnit, String> {
    let _unit = store.begin_database_unit()?;
    if !store.grouping_admission_open()? {
        return Ok(GroupingUnit::Held);
    }
    let _lease = match store.governor().try_acquire(grouping_resource_request()) {
        Ok(lease) => lease,
        Err(error) if error == "resource_pressure" => return Ok(GroupingUnit::Pressure),
        Err(error) => return Err(error),
    };
    Ok(match store.grouping_step(cache)? {
        GroupingStep::Idle => GroupingUnit::Idle,
        GroupingStep::Advanced(_) => GroupingUnit::Advanced,
    })
}

/// Run units until nothing is requested, admission closes, or shutdown.
pub(super) fn run_match_grouping(store: &MatchStore, cancelled: &AtomicBool) -> Result<(), String> {
    let mut cache = GroupingRunCache::default();
    let mut backoff = MATCH_RESOURCE_BACKOFF_INITIAL_MS;
    let mut failures = 0_u32;
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Ok(());
        }
        match run_match_grouping_unit(store, &mut cache) {
            Ok(GroupingUnit::Idle | GroupingUnit::Held) => return Ok(()),
            Ok(GroupingUnit::Advanced) => {
                backoff = MATCH_RESOURCE_BACKOFF_INITIAL_MS;
                failures = 0;
                continue;
            }
            Ok(GroupingUnit::Pressure) => {}
            // Foreground work owns the database lane. Yield and try again;
            // cancellation and admission are re-read before the next unit.
            Err(error) if grouping_unit_starved(&error) => {}
            Err(error) => {
                failures += 1;
                if grouping_requires_recovery(&error) || failures >= GROUPING_ERROR_LIMIT {
                    return Err(error);
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(backoff));
        backoff = (backoff * 2).min(MATCH_RESOURCE_BACKOFF_MAX_MS);
    }
}

/// Start the single grouping worker, or wake the one that is running. The
/// wake flag and the active flag change under the one runtime mutex, so a
/// request can never be lost between a worker finishing and a new one starting.
pub(super) fn ensure_match_grouping_worker(
    runtime: &Arc<Mutex<MatchStoreRuntime>>,
    store: MatchStore,
) -> Result<bool, String> {
    // A running worker is woken first, under the lock and before anything
    // that can fail or say no: it reads admission itself, and a trigger that
    // arrives while it is ending must not be lost to an admission read that
    // errors or is closed for a moment.
    {
        let mut state = runtime
            .lock()
            .map_err(|_| "Match store runtime lock is poisoned".to_string())?;
        if state.cancelled.load(Ordering::Acquire) {
            return Ok(false);
        }
        if state.grouping_active {
            state.grouping_wake = true;
            return Ok(false);
        }
    }
    // A closed gate means there is nothing to start; resume re-enters here.
    if !store.grouping_admission_open()? {
        return Ok(false);
    }
    let cancelled = {
        let mut state = runtime
            .lock()
            .map_err(|_| "Match store runtime lock is poisoned".to_string())?;
        if state.cancelled.load(Ordering::Acquire) {
            return Ok(false);
        }
        if state.grouping_active {
            state.grouping_wake = true;
            return Ok(false);
        }
        state.grouping_active = true;
        state.grouping_wake = false;
        Arc::clone(&state.cancelled)
    };
    let worker_runtime = Arc::clone(runtime);
    let (start_tx, start_rx) = std::sync::mpsc::sync_channel::<()>(0);
    let spawned = std::thread::Builder::new()
        .name(GROUPING_WORKER_NAME.to_string())
        .spawn(move || {
            // Armed until the worker has cleared the active flag itself.
            let mut guard = GroupingWorkerGuard {
                runtime: Arc::clone(&worker_runtime),
                armed: true,
            };
            if start_rx.recv().is_err() {
                return;
            }
            loop {
                let outcome = run_match_grouping(&store, &cancelled);
                // What stopped the worker stays readable in status until a
                // later run ends without an error.
                if let Ok(mut state) = worker_runtime.lock() {
                    state.grouping_failure_code = outcome
                        .as_ref()
                        .err()
                        .map(|error| match_failure_code(error).to_string());
                }
                if let Err(error) = outcome {
                    if grouping_requires_recovery(&error) {
                        store.record_pending_database_failure(
                            GROUPING_FAILURE_OWNER,
                            match_failure_code(&error),
                            &error,
                        );
                        let _ = store.add_hold(HoldReason::DatabaseOwnerQuarantined);
                    }
                    // Only the closed failure code is logged; error text can
                    // carry stable identifiers.
                    eprintln!(
                        "Match grouping worker stopped: {}",
                        match_failure_code(&error)
                    );
                }
                let rerun = worker_runtime
                    .lock()
                    .map(|mut state| settle_match_grouping_worker(&mut state))
                    .unwrap_or(false);
                if !rerun {
                    guard.armed = false;
                    break;
                }
            }
        });
    match spawned {
        Ok(handle) => {
            runtime
                .lock()
                .map_err(|_| "Match store runtime lock is poisoned".to_string())?
                .grouping_worker = Some(handle);
            let _ = start_tx.send(());
            Ok(true)
        }
        Err(error) => {
            if let Ok(mut state) = runtime.lock() {
                state.grouping_active = false;
            }
            Err(format!("spawn Match grouping worker: {error}"))
        }
    }
}

/// Decide, under the runtime mutex, whether the worker runs again. A trigger
/// that arrived while it ran is consumed here; otherwise the worker gives up
/// its claim in the same step, so the next trigger starts a new one.
/// Shutdown wins over a pending wake.
fn settle_match_grouping_worker(state: &mut MatchStoreRuntime) -> bool {
    if state.grouping_wake && !state.cancelled.load(Ordering::Acquire) {
        state.grouping_wake = false;
        true
    } else {
        state.grouping_active = false;
        state.grouping_wake = false;
        state.grouping_worker = None;
        false
    }
}

/// Clears the active flag when the worker thread ends without having done so
/// itself, so a panic or a failed start cannot leave grouping marked active
/// and block every later trigger and every maintenance action.
struct GroupingWorkerGuard {
    runtime: Arc<Mutex<MatchStoreRuntime>>,
    armed: bool,
}

impl Drop for GroupingWorkerGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        if let Ok(mut state) = self.runtime.lock() {
            state.grouping_active = false;
            state.grouping_wake = false;
            state.grouping_worker = None;
        }
    }
}

/// Queue one pass and make sure a worker serves it. When the durable request
/// cannot be written now, the trigger is remembered and the next resume
/// writes it; it is never dropped.
pub(super) fn request_match_grouping(runtime: &Arc<Mutex<MatchStoreRuntime>>, store: &MatchStore) {
    let written = store.request_grouping_pass().is_ok();
    if let Ok(mut state) = runtime.lock() {
        state.grouping_request_owed = !written;
        state.grouping_armed = true;
    }
    if written {
        let _ = ensure_match_grouping_worker(runtime, store.clone());
    }
}

/// Grouping may run in this session from now on. Set by everything that is
/// allowed to start it: a trigger of this session, opening Match ->
/// Unidentified, and an explicit operator resume.
pub(super) fn arm_match_grouping(runtime: &Arc<Mutex<MatchStoreRuntime>>) {
    if let Ok(mut state) = runtime.lock() {
        state.grouping_armed = true;
    }
}

/// Continue a pass that pause or a hold interrupted, and write a request
/// that an earlier trigger could not write. A pass that is pending from an
/// earlier session is not continued here unless this session armed grouping:
/// this runs whenever a hold ends, also after a video played in Media, and
/// ordinary Media use must start no grouping work.
pub(super) fn resume_match_grouping(runtime: &Arc<Mutex<MatchStoreRuntime>>, store: &MatchStore) {
    let (owed, armed) = runtime
        .lock()
        .map(|state| (state.grouping_request_owed, state.grouping_armed))
        .unwrap_or((false, false));
    if owed {
        request_match_grouping(runtime, store);
    } else if armed && store.grouping_pending().unwrap_or(false) {
        let _ = ensure_match_grouping_worker(runtime, store.clone());
    }
}

/// After a correction was applied. A correction that took a face out of a
/// group without giving it a Person, such as a video track split, queued the
/// next pass in its own transaction; this starts the worker for it.
pub(super) fn continue_match_grouping_after_correction(
    runtime: &Arc<Mutex<MatchStoreRuntime>>,
    store: &MatchStore,
) {
    if store.grouping_pending().unwrap_or(false) {
        arm_match_grouping(runtime);
        let _ = ensure_match_grouping_worker(runtime, store.clone());
    }
}

/// After Pause all, an already admitted grouping unit ends within its safe
/// unit. Maintenance waits for exactly that, bounded, and then decides.
pub(super) fn wait_for_match_grouping_settle(runtime: &Arc<Mutex<MatchStoreRuntime>>) -> bool {
    let deadline =
        std::time::Instant::now() + std::time::Duration::from_millis(GROUPING_SETTLE_WAIT_MS);
    loop {
        let active = runtime
            .lock()
            .map(|state| state.grouping_active)
            .unwrap_or(true);
        if !active {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Corrections that return faces to the unassigned pool.
pub(super) fn correction_frees_faces(action: crate::api::MatchCorrectionAction) -> bool {
    use crate::api::MatchCorrectionAction as Action;
    matches!(
        action,
        Action::Different
            | Action::ThisIsNot
            | Action::RemoveAssignment
            | Action::RemovePerson
            | Action::Undo
    )
}

impl FacialService {
    /// Initialized store handle for work that must not hold the service
    /// mutex while it runs, such as the calibration dry run.
    pub(crate) fn match_store_handle(&self) -> Result<MatchStore, String> {
        self.ready_match_store()
    }

    /// The operator or a model opened Match -> Unidentified. A store that
    /// holds analysed faces but was never grouped queues its first pass here,
    /// and a pass that a restart interrupted continues here. Store
    /// initialization never does either: it is lazy and is reached from
    /// ordinary Media reads and from read-only commands.
    fn enter_match_groups_surface(&self, store: &MatchStore) {
        let _ = store.bootstrap_grouping_request();
        arm_match_grouping(&self.match_store);
        resume_match_grouping(&self.match_store, store);
    }

    /// The worker as this session sees it: whether it runs, and the closed
    /// failure code of its last stop, if it stopped on an error.
    fn match_grouping_worker_status(&self) -> serde_json::Value {
        let (active, failure) = self
            .match_store
            .lock()
            .map(|state| (state.grouping_active, state.grouping_failure_code.clone()))
            .unwrap_or((false, None));
        json!({"active": active, "last_failure_code": failure})
    }

    pub fn match_unnamed_groups(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<serde_json::Value, String> {
        let store = self.ready_match_store()?;
        self.enter_match_groups_surface(&store);
        let mut page = serde_json::to_value(store.unnamed_groups_page(offset, limit)?)
            .map_err(|error| error.to_string())?;
        page["worker"] = self.match_grouping_worker_status();
        Ok(page)
    }

    pub fn match_unnamed_group(
        &self,
        cluster_id: &str,
        offset: usize,
        limit: usize,
    ) -> Result<serde_json::Value, String> {
        serde_json::to_value(
            self.ready_match_store()?
                .unnamed_group_detail(cluster_id, offset, limit)?,
        )
        .map_err(|error| error.to_string())
    }

    /// One page of ungrouped media. `after` is empty for the first page and
    /// the `next_after` of the page before for every later one.
    pub fn match_ungrouped_media(
        &self,
        after: &str,
        limit: usize,
    ) -> Result<serde_json::Value, String> {
        let store = self.ready_match_store()?;
        self.enter_match_groups_surface(&store);
        serde_json::to_value(store.ungrouped_media_page(after, limit)?)
            .map_err(|error| error.to_string())
    }

    /// The redacted grouping block of `match_status` for the live route:
    /// while a GUI owns the store, `match_status` cannot open it. The live
    /// route also says whether the worker runs and why it last stopped.
    pub fn match_unnamed_grouping_status(&self) -> Result<serde_json::Value, String> {
        let mut status = self.ready_match_store()?.unnamed_grouping_status()?;
        status["worker"] = self.match_grouping_worker_status();
        Ok(status)
    }

    /// Person ids for the display-order hint. No score leaves the store.
    pub fn match_group_likely_people(&self, cluster_id: &str) -> Result<Vec<String>, String> {
        self.ready_match_store()?
            .unnamed_group_likely_person_ids(cluster_id)
    }

    pub fn match_group_naming_autocomplete(
        &self,
        likely_person_ids: &[String],
        query: &str,
        expected_catalog_revision: u64,
        limit: usize,
    ) -> Result<serde_json::Value, String> {
        serde_json::to_value(self.ready_match_store()?.group_naming_autocomplete(
            likely_person_ids,
            query,
            expected_catalog_revision,
            limit,
        )?)
        .map_err(|error| error.to_string())
    }

    /// Everything one confirmation covers: the exact faces selected now, at
    /// most `GROUP_SELECTION_LIMIT`, in the order in which they are applied,
    /// and their distinct media. A face that joins the group later is not
    /// part of it. Naming takes a video face with its whole track (decision
    /// D-089-7, option A), so `run_faces` also counts the stored faces of
    /// those tracks that the group does not show; `run_members` counts the
    /// selected faces of the group it covers. The faces of a track that the
    /// group lists come after its other faces, so a naming that stops inside
    /// a track leaves the track listed. `run_track_of` gives the track of
    /// every video face, and `partial_tracks` counts the tracks this
    /// confirmation covers only in part because of the limit.
    pub fn match_group_naming_run(
        &self,
        cluster_id: &str,
        excluded_face_ids: &BTreeSet<String>,
        action: crate::api::MatchCorrectionAction,
        target_person_id: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let selection = self.ready_match_store()?.unnamed_group_selection(
            cluster_id,
            GroupSelectionScope::AllExcept(excluded_face_ids),
            action == crate::api::MatchCorrectionAction::AssignPerson,
            target_person_id,
            GROUP_SELECTION_LIMIT,
        )?;
        let media = selection
            .faces
            .iter()
            .map(|face| face.media_key.as_str())
            .collect::<BTreeSet<_>>()
            .len();
        Ok(json!({
            "cluster_id": selection.cluster_id,
            "selectable_faces": selection.selectable_faces,
            "group_faces": selection.group_faces,
            "skipped_stale_faces": selection.skipped_stale,
            "skipped_tracks": selection.skipped_tracks,
            "partial_tracks": selection.partial_tracks,
            "run_track_of": selection
                .faces
                .iter()
                .filter_map(|face| Some((face.face_id.clone(), face.track_id.clone()?)))
                .collect::<BTreeMap<_, _>>(),
            "run_face_ids": selection
                .faces
                .iter()
                .map(|face| face.face_id.clone())
                .collect::<Vec<_>>(),
            "run_faces": selection.faces.len(),
            "run_members": selection.covered_faces,
            "run_video_tracks": selection.video_tracks,
            "run_media": media,
            "run_limit": GROUP_SELECTION_LIMIT,
        }))
    }

    /// Build the exact, preview-ready correction request for the next step
    /// of one group: the first faces of the scope that fit one persisted
    /// correction operation. Naming takes a video face with its whole track
    /// (decision D-089-7, option A); a track that does not fit one operation
    /// continues in the next step.
    /// The request still has to pass `match_batch_correction_preflight` and
    /// an explicit confirmation. With no face left to take, `request` is
    /// null and `batch_faces` is zero.
    pub fn match_group_correction_request(
        &self,
        cluster_id: &str,
        scope: GroupSelectionScope<'_>,
        action: crate::api::MatchCorrectionAction,
        target_person_id: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        use crate::api::MatchCorrectionAction as Action;
        match (action, target_person_id) {
            (Action::AssignPerson, Some(_)) | (Action::IgnoreFace | Action::NotAFace, None) => {}
            (Action::AssignPerson, None) => {
                return Err("naming a group requires a target Person".to_string())
            }
            _ => {
                return Err(
                    "group actions are assign_person, ignore_face, and not_a_face".to_string(),
                )
            }
        }
        let store = self.ready_match_store()?;
        let mut selection = store.unnamed_group_selection(
            cluster_id,
            scope,
            action == Action::AssignPerson,
            target_person_id,
            GROUP_STEP_CANDIDATES,
        )?;
        if action == Action::AssignPerson || selection.faces.len() > 1 {
            let batch_action =
                match_batch_action(action).ok_or("unsupported unnamed group correction action")?;
            let people = target_person_id
                .map(str::to_string)
                .into_iter()
                .collect::<Vec<_>>();
            // One face per unit, in selection order: a video track may
            // continue in the next step.
            let units = selection
                .faces
                .iter()
                .map(|face| vec![face.face_id.clone()])
                .collect::<Vec<_>>();
            let fences = selection
                .faces
                .iter()
                .map(|face| {
                    store
                        .correction_fence_for(&face.face_id, people.clone())
                        .map(|fence| (face.face_id.clone(), fence))
                })
                .collect::<Result<BTreeMap<_, _>, _>>()?;
            // A unit that alone exceeds one stored operation can never be
            // applied through a group. It is reported and the next is tried.
            let mut first = 0;
            let mut taken = 0;
            while first < units.len() {
                taken = store.batch_correction_fitting_units(
                    batch_action,
                    None,
                    target_person_id,
                    &units[first..],
                    &fences,
                )?;
                if taken > 0 {
                    break;
                }
                selection
                    .skipped_face_ids
                    .extend(units[first].iter().cloned());
                first += 1;
            }
            let keep = units[first..first + taken]
                .iter()
                .flatten()
                .collect::<BTreeSet<_>>();
            selection.faces.retain(|face| keep.contains(&face.face_id));
            selection.skipped_stale = selection.skipped_face_ids.len() as u64;
        }
        if selection.faces.is_empty() {
            return Ok(json!({
                "cluster_id": selection.cluster_id,
                "selectable_faces": selection.selectable_faces,
                "skipped_stale_faces": selection.skipped_stale,
                "skipped_face_ids": selection.skipped_face_ids,
                "batch_faces": 0,
                "batch_limit": GROUP_STEP_CANDIDATES,
                "requires_batch_preflight": false,
                "request": serde_json::Value::Null,
            }));
        }
        // Canonical FaceId order, the order a batch correction requires.
        selection
            .faces
            .sort_by(|left, right| left.face_id.cmp(&right.face_id));
        let status = store.status()?;
        let schema_generation = status
            .get("schema_generation")
            .and_then(serde_json::Value::as_str)
            .ok_or("Match status omitted schema_generation")?
            .to_string();
        let model_generation = status
            .get("active_model_generation")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("match-model-unconfigured")
            .to_string();
        let catalog_revision = status
            .pointer("/execution/catalog_revision")
            .and_then(serde_json::Value::as_u64)
            .ok_or("Match status omitted catalog_revision")?;
        let mut person_revisions = BTreeMap::new();
        if let Some(person_id) = target_person_id {
            person_revisions.insert(
                person_id.to_string(),
                store.unnamed_group_target_revision(person_id)?,
            );
        }
        let faces = &selection.faces;
        let request = crate::api::MatchCorrectionRequest {
            action,
            face_ids: faces.iter().map(|face| face.face_id.clone()).collect(),
            person_id: None,
            target_person_id: target_person_id.map(str::to_string),
            look_id: None,
            look_name: None,
            operation_id: None,
            batch_preview: None,
            media_key: None,
            media_fingerprint: None,
            face_media: faces
                .iter()
                .map(|face| {
                    (
                        face.face_id.clone(),
                        crate::api::MatchFaceMediaFence {
                            media_key: face.media_key.clone(),
                            media_fingerprint: face.media_fingerprint.clone(),
                        },
                    )
                })
                .collect(),
            normalized_bounds: None,
            exif_orientation: None,
            expected_revisions: crate::api::MatchCorrectionExpectedRevisions {
                schema_generation,
                model_generation,
                catalog_revision,
                person_revisions,
                face_revisions: faces
                    .iter()
                    .map(|face| (face.face_id.clone(), face.face_revision))
                    .collect(),
            },
            confirmed: false,
        };
        Ok(json!({
            "cluster_id": selection.cluster_id,
            "selectable_faces": selection.selectable_faces,
            "skipped_stale_faces": selection.skipped_stale,
            "skipped_face_ids": selection.skipped_face_ids,
            "batch_faces": request.face_ids.len(),
            "batch_limit": GROUP_STEP_CANDIDATES,
            // One face cannot be a batch for ignore_face/not_a_face; it goes
            // through the confirmed single-face correction instead.
            "requires_batch_preflight": action == Action::AssignPerson
                || request.face_ids.len() > 1,
            "request": request,
        }))
    }

    /// Explicit maintenance: delete every group row and start a full regroup.
    /// The confirmation is checked here as well as at enqueue, because the
    /// GUI applies queued intents without validating them again.
    pub fn match_regroup_unnamed(
        &self,
        preset: Option<&str>,
        link_similarity: Option<f32>,
        confirmed: bool,
    ) -> Result<serde_json::Value, String> {
        if !confirmed {
            return Err("regroup_unnamed requires confirmed: true".to_string());
        }
        let preset = preset.map(GroupingPreset::parse).transpose()?;
        // WP-089: the Match settings slider value, checked here as well.
        let hundredths = link_similarity
            .map(|value| {
                crate::match_store::link_similarity_hundredths(value).ok_or_else(|| {
                    "regroup_unnamed link_similarity must be 0.50 to 0.70 in steps of 0.01"
                        .to_string()
                })
            })
            .transpose()?;
        let store = self.ready_match_store()?;
        let receipt = store.regroup_unnamed(preset, hundredths)?;
        // A confirmed regroup is a trigger of this session.
        arm_match_grouping(&self.match_store);
        let _ = ensure_match_grouping_worker(&self.match_store, store);
        Ok(receipt)
    }

    /// Read-only calibration dry run through an initialized service. It
    /// ends early when the service shuts down.
    pub fn match_grouping_dry_run(
        &self,
        link_similarities: &[f32],
        seed_limit: usize,
    ) -> Result<serde_json::Value, String> {
        let cancelled = self.match_store_cancel_flag();
        self.ready_match_store()?
            .grouping_dry_run(link_similarities, seed_limit, &cancelled)
    }

    /// The flag a shutdown or workspace switch sets, for long read-only work
    /// that runs outside the service mutex.
    pub(crate) fn match_store_cancel_flag(&self) -> Arc<AtomicBool> {
        self.match_store
            .lock()
            .map(|state| Arc::clone(&state.cancelled))
            .unwrap_or_else(|_| Arc::new(AtomicBool::new(true)))
    }

    /// Remove the regenerable face-crop cache after analysis was rebuilt or
    /// cleared. Ordinary thumbnails are untouched.
    pub(crate) fn purge_match_face_crop_cache(&self) -> Result<u64, String> {
        crate::media_thumbs::purge_face_crop_cache(&self.config.workspace_root)
    }

    /// Purge the face-crop cache and state the outcome in the maintenance
    /// receipt. A crop that could not be removed is never reported as removed.
    pub(crate) fn purge_match_face_crops_into(&self, receipt: &mut serde_json::Value) {
        let outcome = match self.purge_match_face_crop_cache() {
            Ok(removed) => json!({"complete": true, "removed_files": removed}),
            Err(_) => json!({
                "complete": false,
                "removed_files": 0,
                "error_code": "face_crop_purge_failed",
            }),
        };
        if let Some(object) = receipt.as_object_mut() {
            object.insert("face_crop_cache".to_string(), outcome);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Service-level proof of the grouping worker: which calls start it,
    //! that pause, shutdown and a busy worker start nothing, that every
    //! lease returns, and that naming and regroup pass through the routes
    //! the view uses. Faces are synthetic vectors.
    use super::super::tests::{test_config, test_root};
    use super::*;
    use crate::api::{MatchCorrectionAction as Action, MatchCorrectionRequest};
    use crate::match_store::BatchCorrectionPreview;
    use std::time::{Duration, Instant};

    /// Generous bound for one background pass over a handful of faces.
    const SETTLE: Duration = Duration::from_secs(180);

    struct Bench {
        root: std::path::PathBuf,
        service: FacialService,
        store: MatchStore,
        /// Track id and faces of the seeded video track, in time order.
        track: Option<(String, Vec<String>)>,
    }

    /// A service over a new workspace whose store already holds analysed,
    /// unassigned faces: one synthetic person per entry of `photos`, each
    /// photo its own image. Nothing is grouped yet, and the index job is
    /// settled so that resuming Match starts no index worker.
    fn open_bench(name: &str, photos: &[usize]) -> Bench {
        open_bench_with(name, photos, None)
    }

    /// Like `open_bench`. `track` adds one closed video track of that many
    /// stored faces whose exemplar is a face of the first person.
    fn open_bench_with(name: &str, photos: &[usize], track: Option<usize>) -> Bench {
        let root = test_root(name);
        let service = FacialService::new(test_config(&root, None));
        let store = service.ready_match_store().unwrap();
        let job_id = store.grouping_test_job();
        for (axis, count) in photos.iter().enumerate() {
            store.grouping_test_person(&job_id, &format!("person{axis}"), axis, *count);
        }
        let track = track.map(|stored| store.grouping_test_track(&job_id, "person0", 0, stored));
        store.grouping_test_job_completed(&job_id);
        Bench {
            root,
            service,
            store,
            track,
        }
    }

    fn close(bench: Bench) {
        let Bench {
            root,
            service,
            store,
            ..
        } = bench;
        let db_path = crate::media_db::MediaDb::db_path(&root);
        drop(store);
        // Dropping the service cancels and joins the grouping worker.
        drop(service);
        crate::surreal_store::wait_until_closed(&db_path).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    fn worker_active(bench: &Bench) -> bool {
        bench.service.match_store.lock().unwrap().grouping_active
    }

    fn request_owed(bench: &Bench) -> bool {
        bench
            .service
            .match_store
            .lock()
            .unwrap()
            .grouping_request_owed
    }

    fn grouping(bench: &Bench) -> serde_json::Value {
        bench.store.status().unwrap()["grouping"].clone()
    }

    fn acquisitions(bench: &Bench) -> u64 {
        bench.store.governor().telemetry().unwrap().acquisitions
    }

    fn assert_leases_returned(bench: &Bench) {
        let telemetry = bench.store.governor().telemetry().unwrap();
        assert_eq!(telemetry.current_usage, ResourceRequest::default());
    }

    /// Group ids with their face counts, read without entering the surface.
    fn groups(bench: &Bench) -> Vec<(String, u64)> {
        bench
            .store
            .unnamed_groups_page(0, 50)
            .unwrap()
            .rows
            .into_iter()
            .map(|row| (row.cluster_id, row.face_count))
            .collect()
    }

    /// Wait until the worker has stopped with nothing left to do. Only the
    /// in-memory flag is polled while it runs, so the wait never takes the
    /// database lane from the worker.
    fn wait_until_grouped(bench: &Bench) {
        let deadline = Instant::now() + SETTLE;
        loop {
            if !worker_active(bench) && !bench.store.grouping_pending().unwrap() {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "grouping did not settle: {}",
                grouping(bench)
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn wp089_only_an_unknown_outcome_or_a_lost_owner_needs_recovery() {
        // Messages of the database owner client.
        let starved = "safe_unit_timeout: database owner queue deadline";
        let unit_expired = "safe_unit_timeout: database unit deadline expired";
        let before_dispatch = "safe_unit_timeout: database deadline before dispatch";
        let unknown = format!("{before_dispatch}; commit_outcome_unknown; operation_id=fixture");
        let exit_pending = "database_owner_exit_pending: replacement blocked";
        let epoch_changed = "database_owner_epoch_changed: stale operation rejected";

        for error in [starved, unit_expired, before_dispatch] {
            assert!(grouping_unit_not_dispatched(error), "{error}");
            assert!(!grouping_requires_recovery(error), "{error}");
            // The shared classifier would quarantine Match for the same text.
            assert!(match_database_requires_recovery(error), "{error}");
        }
        assert!(grouping_unit_starved(starved));
        assert!(!grouping_unit_starved(unit_expired));
        assert!(!grouping_unit_starved(before_dispatch));
        for error in [unknown.as_str(), exit_pending, epoch_changed] {
            assert!(!grouping_unit_not_dispatched(error), "{error}");
            assert!(!grouping_unit_starved(error), "{error}");
            assert!(grouping_requires_recovery(error), "{error}");
        }
        for error in ["resource_pressure", "decode Match grouping counts: bad row"] {
            assert!(!grouping_unit_not_dispatched(error), "{error}");
            assert!(!grouping_requires_recovery(error), "{error}");
        }
    }

    #[test]
    fn wp089_worker_settlement_keeps_a_wake_and_yields_to_shutdown() {
        let root = test_root("wp089-settlement");
        let mut runtime = MatchStoreRuntime::dormant(root.clone());
        runtime.grouping_active = true;
        runtime.grouping_wake = true;

        // A trigger that arrived during the pass makes the worker run again.
        assert!(settle_match_grouping_worker(&mut runtime));
        assert!(runtime.grouping_active);
        assert!(!runtime.grouping_wake);
        // With nothing new the worker gives up its claim in the same step.
        assert!(!settle_match_grouping_worker(&mut runtime));
        assert!(!runtime.grouping_active);

        runtime.grouping_active = true;
        runtime.grouping_wake = true;
        runtime.cancelled.store(true, Ordering::Release);
        assert!(!settle_match_grouping_worker(&mut runtime));
        assert!(!runtime.grouping_active);
        assert!(!runtime.grouping_wake);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn wp089_worker_guard_clears_the_active_flag_when_the_thread_unwinds() {
        let root = test_root("wp089-worker-guard");
        let runtime = match_store_runtime(root.clone());
        {
            let mut state = runtime.lock().unwrap();
            state.grouping_active = true;
            state.grouping_wake = true;
        }
        let guarded = Arc::clone(&runtime);
        let unwound = std::thread::spawn(move || {
            let _guard = GroupingWorkerGuard {
                runtime: guarded,
                armed: true,
            };
            panic!("fixture: the grouping worker unwinds");
        })
        .join();
        assert!(unwound.is_err());
        {
            let mut state = runtime.lock().unwrap();
            assert!(!state.grouping_active);
            assert!(!state.grouping_wake);
            assert!(state.grouping_worker.is_none());
            state.grouping_active = true;
        }
        // A worker that settled by itself has disarmed the guard.
        drop(GroupingWorkerGuard {
            runtime: Arc::clone(&runtime),
            armed: false,
        });
        assert!(runtime.lock().unwrap().grouping_active);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn wp089_only_opening_unidentified_starts_the_first_pass() {
        let bench = open_bench("wp089-first-pass", &[3, 3, 2]);
        // Initialization, status, a snapshot and a Media face read start nothing.
        bench.service.match_status().unwrap();
        bench.service.match_public_snapshot().unwrap();
        bench.store.media_faces("fixture/person0-0.jpg").unwrap();
        assert!(!worker_active(&bench));
        assert!(!bench.store.grouping_pending().unwrap());
        assert!(groups(&bench).is_empty());
        let acquired = acquisitions(&bench);

        // Opening Match -> Unidentified queues the first pass and serves it.
        bench.service.match_ungrouped_media("", 50).unwrap();
        wait_until_grouped(&bench);
        let grouped = groups(&bench);
        assert_eq!(grouped.len(), 2);
        assert!(grouped.iter().all(|(_, faces)| *faces == 3));
        // Two photos are below the density floor and stay ungrouped.
        let ungrouped = bench.service.match_ungrouped_media("", 50).unwrap();
        assert_eq!(ungrouped["media_keys"].as_array().unwrap().len(), 2);
        assert_eq!(ungrouped["has_more"], false);
        wait_until_grouped(&bench);

        assert!(acquisitions(&bench) > acquired);
        assert_leases_returned(&bench);
        {
            let state = bench.service.match_store.lock().unwrap();
            assert!(!state.grouping_active);
            assert!(!state.grouping_wake);
            assert!(!state.grouping_request_owed);
            assert!(state.grouping_worker.is_none());
        }
        assert_eq!(grouping(&bench)["passes_completed"], 1);
        close(bench);
    }

    #[test]
    fn wp089_pause_admits_no_unit_and_resume_continues_the_pending_pass() {
        let bench = open_bench("wp089-pause", &[3]);
        bench.service.match_set_operator_paused(true).unwrap();

        // A trigger during pause is recorded durably and starts no worker.
        request_match_grouping(&bench.service.match_store, &bench.store);
        assert!(bench.store.grouping_pending().unwrap());
        assert!(!worker_active(&bench));
        assert!(!request_owed(&bench));

        // A unit attempted while paused ends before any grouping work.
        let before = grouping(&bench);
        let acquired = acquisitions(&bench);
        let mut cache = GroupingRunCache::default();
        assert!(matches!(
            run_match_grouping_unit(&bench.store, &mut cache),
            Ok(GroupingUnit::Held)
        ));
        run_match_grouping(&bench.store, &AtomicBool::new(false)).unwrap();
        assert_eq!(grouping(&bench), before);
        assert_eq!(acquisitions(&bench), acquired);
        assert_leases_returned(&bench);

        // Resume continues the pass without a new trigger.
        bench.service.match_set_operator_paused(false).unwrap();
        wait_until_grouped(&bench);
        assert_eq!(groups(&bench).len(), 1);
        assert_leases_returned(&bench);
        close(bench);
    }

    #[test]
    fn wp089_a_pass_requested_without_an_active_model_waits_and_says_so() {
        let root = test_root("wp089-no-model");
        let service = FacialService::new(test_config(&root, None));
        let store = service.ready_match_store().unwrap();
        let bench = Bench {
            root,
            service,
            store,
            track: None,
        };
        // A confirmed regroup on a store that has no recognition model yet:
        // the request is kept, no worker runs, and the page says why.
        let acquired = acquisitions(&bench);
        bench
            .service
            .match_regroup_unnamed(None, None, true)
            .unwrap();
        assert!(bench.store.grouping_pending().unwrap());
        assert!(!worker_active(&bench));
        let page = bench.service.match_unnamed_groups(0, 50).unwrap();
        assert_eq!(page["pending"], true);
        assert_eq!(page["model_ready"], false);
        assert!(!worker_active(&bench));
        let status = bench.service.match_unnamed_grouping_status().unwrap();
        assert_eq!(status["model_ready"], false);
        assert_eq!(status["pending"], true);
        assert_eq!(acquisitions(&bench), acquired);

        // Once a model is active the same request is served.
        let job_id = bench.store.grouping_test_job();
        bench.store.grouping_test_person(&job_id, "person0", 0, 3);
        bench.store.grouping_test_job_completed(&job_id);
        let page = bench.service.match_unnamed_groups(0, 50).unwrap();
        assert_eq!(page["model_ready"], true);
        wait_until_grouped(&bench);
        assert_eq!(groups(&bench).len(), 1);
        assert_leases_returned(&bench);
        close(bench);
    }

    #[test]
    fn wp089_an_owed_trigger_is_written_by_the_next_resume() {
        let bench = open_bench("wp089-owed", &[3]);
        // The durable request of an earlier trigger could not be written.
        bench
            .service
            .match_store
            .lock()
            .unwrap()
            .grouping_request_owed = true;
        assert!(!bench.store.grouping_pending().unwrap());
        resume_match_grouping(&bench.service.match_store, &bench.store);
        assert!(!request_owed(&bench));
        wait_until_grouped(&bench);
        assert_eq!(groups(&bench).len(), 1);

        // Nothing owed and nothing pending: resume starts nothing.
        let before = grouping(&bench);
        resume_match_grouping(&bench.service.match_store, &bench.store);
        assert!(!worker_active(&bench));
        assert_eq!(grouping(&bench), before);
        close(bench);
    }

    #[test]
    fn wp089_a_pass_left_pending_by_an_earlier_session_is_not_started_by_a_hold_ending() {
        let bench = open_bench("wp089-earlier", &[3]);
        // A request this session did not make: an earlier one wrote it.
        bench.store.request_grouping_pass().unwrap();
        assert!(bench.store.grouping_pending().unwrap());
        let acquired = acquisitions(&bench);
        // A hold ends, as after a video played in Media. Ordinary Media use
        // starts no grouping work.
        bench
            .service
            .reconcile_match_external_holds(Arc::new(crate::media_io::MediaIoCoordinator::new()))
            .unwrap();
        resume_match_grouping(&bench.service.match_store, &bench.store);
        assert!(!worker_active(&bench));
        assert_eq!(acquisitions(&bench), acquired);
        assert!(groups(&bench).is_empty());
        assert!(bench.store.grouping_pending().unwrap());

        // Opening Match -> Unidentified continues it, and from then on a
        // hold that ends continues a pending pass as well.
        bench.service.match_unnamed_groups(0, 50).unwrap();
        wait_until_grouped(&bench);
        assert_eq!(groups(&bench).len(), 1);
        bench.store.request_grouping_pass().unwrap();
        bench
            .service
            .reconcile_match_external_holds(Arc::new(crate::media_io::MediaIoCoordinator::new()))
            .unwrap();
        wait_until_grouped(&bench);
        assert!(!bench.store.grouping_pending().unwrap());
        assert_leases_returned(&bench);
        close(bench);
    }

    #[test]
    fn wp089_resume_all_continues_a_pass_left_pending_by_an_earlier_session() {
        let bench = open_bench("wp089-resume-all", &[3]);
        bench.service.match_set_operator_paused(true).unwrap();
        bench.store.request_grouping_pass().unwrap();
        assert!(!worker_active(&bench));
        // Resume all is the operator asking for Match work to go on.
        bench.service.match_set_operator_paused(false).unwrap();
        wait_until_grouped(&bench);
        assert_eq!(groups(&bench).len(), 1);
        assert_leases_returned(&bench);
        close(bench);
    }

    #[test]
    fn wp089_live_status_and_the_group_list_say_how_the_worker_stands() {
        let bench = open_bench("wp089-worker-status", &[3]);
        bench.service.match_unnamed_groups(0, 50).unwrap();
        wait_until_grouped(&bench);
        let status = bench.service.match_unnamed_grouping_status().unwrap();
        assert_eq!(status["worker"]["active"], false);
        assert!(status["worker"]["last_failure_code"].is_null());
        assert_eq!(status["counts"]["groups"], 1);
        assert_eq!(status["counts"]["grouped_faces"], 3);
        // A stop on an error stays readable, by its closed code only.
        bench
            .service
            .match_store
            .lock()
            .unwrap()
            .grouping_failure_code = Some("database_unavailable".to_string());
        let page = bench.service.match_unnamed_groups(0, 50).unwrap();
        assert_eq!(page["worker"]["last_failure_code"], "database_unavailable");
        assert_eq!(page["total_groups"], 1);
        close(bench);
    }

    #[test]
    fn wp089_a_trigger_during_a_pass_leaves_a_wake_and_shutdown_starts_nothing() {
        let bench = open_bench("wp089-wake", &[3]);
        bench.store.request_grouping_pass().unwrap();
        // A worker holds the claim: a second trigger only leaves a wake.
        bench.service.match_store.lock().unwrap().grouping_active = true;
        let started = ensure_match_grouping_worker(&bench.service.match_store, bench.store.clone());
        assert!(!started.unwrap());
        {
            let mut state = bench.service.match_store.lock().unwrap();
            assert!(state.grouping_wake);
            assert!(state.grouping_worker.is_none());
            state.grouping_active = false;
            state.grouping_wake = false;
            state.cancelled.store(true, Ordering::Release);
        }

        // After shutdown no worker starts and no unit runs.
        let before = grouping(&bench);
        let started = ensure_match_grouping_worker(&bench.service.match_store, bench.store.clone());
        assert!(!started.unwrap());
        assert!(!worker_active(&bench));
        run_match_grouping(&bench.store, &AtomicBool::new(true)).unwrap();
        assert_eq!(grouping(&bench), before);
        assert_leases_returned(&bench);
        close(bench);
    }

    #[test]
    fn wp089_regroup_needs_confirmation_and_reproduces_the_same_groups() {
        let bench = open_bench("wp089-regroup", &[3, 3]);
        bench.service.match_unnamed_groups(0, 50).unwrap();
        wait_until_grouped(&bench);
        let grouped = groups(&bench);
        assert_eq!(grouped.len(), 2);
        let before = grouping(&bench);

        let error = bench
            .service
            .match_regroup_unnamed(None, None, false)
            .unwrap_err();
        assert!(error.contains("confirmed: true"), "{error}");
        let error = bench
            .service
            .match_regroup_unnamed(Some("loose"), None, true)
            .unwrap_err();
        assert!(error.contains("unknown unnamed grouping preset"), "{error}");
        // WP-089: the Match settings slider value is bounded here as well.
        let error = bench
            .service
            .match_regroup_unnamed(Some("strict"), Some(0.705), true)
            .unwrap_err();
        assert!(error.contains("0.50 to 0.70"), "{error}");
        assert!(!worker_active(&bench));
        assert_eq!(grouping(&bench), before);

        let custom = bench
            .service
            .match_regroup_unnamed(Some("strict"), Some(0.63), true)
            .unwrap();
        assert_eq!(custom["link_similarity_hundredths"], 63);
        assert_eq!(custom["custom_link_similarity"], true);
        wait_until_grouped(&bench);
        let status = bench.service.match_unnamed_grouping_status().unwrap();
        assert_eq!(status["custom_link_similarity"], true);
        assert_eq!(status["link_similarity_hundredths"], 63);

        // Reset to the default regroups with plain Strict.
        bench
            .service
            .match_regroup_unnamed(Some("strict"), Some(0.60), true)
            .unwrap();
        wait_until_grouped(&bench);
        let status = bench.service.match_unnamed_grouping_status().unwrap();
        assert_eq!(status["custom_link_similarity"], false);
        assert_eq!(status["link_similarity_hundredths"], 60);
        assert_eq!(groups(&bench), grouped);
        assert_leases_returned(&bench);
        close(bench);
    }

    #[test]
    fn wp089_naming_through_the_service_applies_the_previewed_step_and_undo_regroups() {
        let mut bench = open_bench("wp089-name", &[3]);
        bench.service.match_unnamed_groups(0, 50).unwrap();
        wait_until_grouped(&bench);
        let grouped = groups(&bench);
        assert_eq!(grouped.len(), 1);
        let cluster_id = grouped[0].0.clone();
        let person = bench
            .service
            .match_create_person("Fixture Person", Vec::new())
            .unwrap();
        let person_id = person["person_id"].as_str().unwrap().to_string();

        let nobody = BTreeSet::new();
        let all = GroupSelectionScope::AllExcept(&nobody);
        let run = bench
            .service
            .match_group_naming_run(&cluster_id, &nobody, Action::AssignPerson, Some(&person_id))
            .unwrap();
        assert_eq!(run["run_faces"], 3);
        assert_eq!(run["run_media"], 3);
        assert_eq!(run["skipped_stale_faces"], 0);

        // Only the closed group actions are built, and naming needs a Person.
        let step = |service: &FacialService, action, target| {
            service.match_group_correction_request(&cluster_id, all, action, target)
        };
        for (action, target) in [
            (Action::AssignPerson, None),
            (Action::Undo, None),
            (Action::IgnoreFace, Some(person_id.as_str())),
        ] {
            assert!(step(&bench.service, action, target).is_err());
        }

        let first = step(
            &bench.service,
            Action::AssignPerson,
            Some(person_id.as_str()),
        );
        let first = first.unwrap();
        assert_eq!(first["batch_faces"], 3);
        assert_eq!(first["requires_batch_preflight"], true);
        let mut request: MatchCorrectionRequest =
            serde_json::from_value(first["request"].clone()).unwrap();
        assert!(!request.confirmed);
        let preview = bench
            .service
            .match_batch_correction_preflight(&request)
            .unwrap();
        let preview: BatchCorrectionPreview = serde_json::from_value(preview).unwrap();
        assert!(preview.within_limit);
        assert_eq!(preview.face_ids, request.face_ids);
        request.operation_id = Some(preview.preview_id.clone());
        request.batch_preview = Some(preview);
        request.confirmed = true;
        let receipt = bench.service.match_apply_correction(&request).unwrap();
        assert_eq!(receipt["kind"], "batch_assign_person");
        // The group left with its faces inside the naming transaction, and
        // naming frees no face, so it queues no pass.
        assert!(groups(&bench).is_empty());
        assert!(!worker_active(&bench));
        assert!(!bench.store.grouping_pending().unwrap());

        // Undo frees the faces and queues the next pass by itself.
        let catalog_revision = bench
            .store
            .status()
            .unwrap()
            .pointer("/execution/catalog_revision")
            .and_then(serde_json::Value::as_u64)
            .unwrap();
        let undo = MatchCorrectionRequest {
            action: Action::Undo,
            face_ids: Vec::new(),
            target_person_id: None,
            operation_id: Some(receipt["operation_id"].as_str().unwrap().to_string()),
            batch_preview: None,
            face_media: BTreeMap::new(),
            expected_revisions: crate::api::MatchCorrectionExpectedRevisions {
                catalog_revision,
                person_revisions: BTreeMap::new(),
                face_revisions: BTreeMap::new(),
                ..request.expected_revisions.clone()
            },
            ..request.clone()
        };
        bench.service.match_apply_correction(&undo).unwrap();
        wait_until_grouped(&bench);
        assert_eq!(groups(&bench), grouped);
        assert_leases_returned(&bench);
        close(bench);
    }

    #[test]
    fn wp089_naming_through_the_service_takes_a_video_track_whole() {
        // Two photos and a closed track of three stored faces of one person.
        let mut bench = open_bench_with("wp089-track", &[2], Some(3));
        let (_, track_faces) = bench.track.clone().unwrap();
        bench.service.match_unnamed_groups(0, 50).unwrap();
        wait_until_grouped(&bench);
        let grouped = groups(&bench);
        assert_eq!(grouped.len(), 1);
        assert_eq!(grouped[0].1, 3);
        let cluster_id = grouped[0].0.clone();
        let person = bench
            .service
            .match_create_person("Track Person", Vec::new())
            .unwrap();
        let person_id = person["person_id"].as_str().unwrap().to_string();
        let nobody = BTreeSet::new();

        // The group page tells the view which listed face is a video track.
        let detail = bench
            .service
            .match_unnamed_group(&cluster_id, 0, 50)
            .unwrap();
        let listed_tracks = detail["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["track_id"].is_string())
            .count();
        assert_eq!(listed_tracks, 1);

        // Ignoring acts on the three listed faces. Naming takes the track:
        // the listed face and the two stored faces the group does not show.
        let ignore = bench
            .service
            .match_group_naming_run(&cluster_id, &nobody, Action::IgnoreFace, None)
            .unwrap();
        assert_eq!(ignore["run_faces"], 3);
        assert_eq!(ignore["run_video_tracks"], 0);
        let run = bench
            .service
            .match_group_naming_run(&cluster_id, &nobody, Action::AssignPerson, Some(&person_id))
            .unwrap();
        assert_eq!(run["run_faces"], 5);
        assert_eq!(run["run_members"], 3);
        assert_eq!(run["run_video_tracks"], 1);
        assert_eq!(run["skipped_tracks"], 0);
        assert_eq!(run["partial_tracks"], 0);
        assert_eq!(run["run_track_of"].as_object().unwrap().len(), 3);
        let ordered = run["run_face_ids"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|face_id| face_id.as_str().map(str::to_string))
            .collect::<Vec<_>>();
        // The face of the track that the group shows is applied after the
        // faces of the track it does not show.
        let position = |face: &String| ordered.iter().position(|id| id == face).unwrap();
        assert!(position(&track_faces[0]) > position(&track_faces[1]));
        assert!(position(&track_faces[0]) > position(&track_faces[2]));

        /// One step: build it for exactly these faces, preview it, apply it.
        fn apply(service: &mut FacialService, cluster_id: &str, person_id: &str, faces: &[String]) {
            let step = service
                .match_group_correction_request(
                    cluster_id,
                    GroupSelectionScope::Only(faces),
                    Action::AssignPerson,
                    Some(person_id),
                )
                .unwrap();
            assert_eq!(step["batch_faces"], faces.len());
            let mut request: MatchCorrectionRequest =
                serde_json::from_value(step["request"].clone()).unwrap();
            let preview = service.match_batch_correction_preflight(&request).unwrap();
            let preview: BatchCorrectionPreview = serde_json::from_value(preview).unwrap();
            request.operation_id = Some(preview.preview_id.clone());
            request.batch_preview = Some(preview);
            request.confirmed = true;
            service.match_apply_correction(&request).unwrap();
        }
        // A naming that stops after one face of the track. The store takes
        // the part, the track stays listed in its group, and the next
        // preview continues with exactly what is left.
        apply(
            &mut bench.service,
            &cluster_id,
            &person_id,
            &[track_faces[1].clone()],
        );
        assert_eq!(groups(&bench)[0].1, 3);
        let rest = bench
            .service
            .match_group_naming_run(&cluster_id, &nobody, Action::AssignPerson, Some(&person_id))
            .unwrap();
        assert_eq!(rest["run_faces"], 4);
        assert_eq!(rest["run_video_tracks"], 1);
        assert_eq!(rest["skipped_tracks"], 0);
        // Another Person cannot be put on the track that is named in part:
        // for that Person the track is left out and reported.
        let other = bench
            .service
            .match_create_person("Other Person", Vec::new())
            .unwrap();
        let other_id = other["person_id"].as_str().unwrap().to_string();
        let blocked = bench
            .service
            .match_group_naming_run(&cluster_id, &nobody, Action::AssignPerson, Some(&other_id))
            .unwrap();
        assert_eq!(blocked["run_faces"], 2);
        assert_eq!(blocked["skipped_tracks"], 1);
        let remaining = rest["run_face_ids"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|face_id| face_id.as_str().map(str::to_string))
            .collect::<Vec<_>>();
        apply(&mut bench.service, &cluster_id, &person_id, &remaining);
        assert!(groups(&bench).is_empty());
        assert_leases_returned(&bench);
        close(bench);
    }
}
