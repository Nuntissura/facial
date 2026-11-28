//! WP-089 store-boundary proof on synthetic vectors. These tests prove the
//! grouping rules and storage contracts; they make no accuracy claim about
//! real faces.
use super::*;

struct Fixture {
    root: std::path::PathBuf,
    store: MatchStore,
    job: IndexJob,
}

const GENERATION: &str = "grouping-model";

fn fixture(name: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!(
        "facial-wp089-{name}-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let store = MatchStore::open(&root).unwrap();
    store.register_model_generation(GENERATION, true).unwrap();
    store.activate_model_generation(GENERATION).unwrap();
    store.set_desired_mode(DesiredMode::Running).unwrap();
    let job = store.create_job("fixture-root", GENERATION).unwrap();
    let job = store
        .set_job_lifecycle(&job.job_id, JobLifecycle::Running)
        .unwrap();
    Fixture { root, store, job }
}

/// A fixture whose index job is created after a Person exists. An index job
/// is bound to the catalog revision it was created at and creating a Person
/// moves that revision, so a test that seeds faces after it needs a Person
/// starts here.
fn fixture_with_person(name: &str) -> (Fixture, Person) {
    let root = std::env::temp_dir().join(format!(
        "facial-wp089-{name}-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let store = MatchStore::open(&root).unwrap();
    store.register_model_generation(GENERATION, true).unwrap();
    store.activate_model_generation(GENERATION).unwrap();
    store.set_desired_mode(DesiredMode::Running).unwrap();
    let person = store
        .create_person(&format!("{name} fixture"), Vec::new())
        .unwrap();
    let job = store.create_job("fixture-root", GENERATION).unwrap();
    let job = store
        .set_job_lifecycle(&job.job_id, JobLifecycle::Running)
        .unwrap();
    (Fixture { root, store, job }, person)
}

fn close(fixture: Fixture) {
    let Fixture { root, store, .. } = fixture;
    drop(store);
    surreal_store::wait_until_closed(&MediaDb::db_path(&root)).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
}

fn reopen(fixture: Fixture) -> Fixture {
    let Fixture { root, store, job } = fixture;
    drop(store);
    surreal_store::wait_until_closed(&MediaDb::db_path(&root)).unwrap();
    let store = MatchStore::open(&root).unwrap();
    Fixture { root, store, job }
}

/// Unit vector with cosine `along` to `axis` and the rest on `noise`.
/// Two faces of one axis with different noise axes have cosine `along`^2.
fn vector(axis: usize, noise: usize, along: f32) -> Vec<f32> {
    assert!(axis != noise && axis < EMBEDDING_DIM && noise < EMBEDDING_DIM);
    let mut value = vec![0.0; EMBEDDING_DIM];
    value[axis] = along;
    value[noise] = (1.0 - along * along).sqrt();
    value
}

fn content(index: u64) -> String {
    format!("{index:064x}")
}

struct Seed<'a> {
    media_key: &'a str,
    content: u64,
    source_index: u32,
    vector: Vec<f32>,
    quality: f32,
    side_px: u32,
}

impl<'a> Seed<'a> {
    fn new(media_key: &'a str, content: u64, vector: Vec<f32>) -> Self {
        Self {
            media_key,
            content,
            source_index: 0,
            vector,
            quality: 0.9,
            side_px: 200,
        }
    }
}

fn seed(fixture: &Fixture, seed: Seed<'_>) -> String {
    seed_into(&fixture.store, &fixture.job.job_id, seed)
}

fn seed_into(store: &MatchStore, job_id: &str, seed: Seed<'_>) -> String {
    let fingerprint = content(seed.content);
    if store
        .canonical_job_asset_for_media_unlocked(seed.media_key)
        .unwrap()
        .is_none()
    {
        store
            .enqueue_asset(job_id, seed.media_key, &fingerprint)
            .unwrap();
    }
    let face_id = derived_face_id(
        seed.media_key,
        &fingerprint,
        seed.source_index,
        MATCH_SCHEMA_GENERATION,
    );
    let face = FaceObservation {
        face_id: face_id.clone(),
        media_key: seed.media_key.to_string(),
        media_fingerprint: fingerprint.clone(),
        source_index: seed.source_index,
        source_width: Some(1000),
        source_height: Some(1000),
        exif_orientation: None,
        bounds_normalized: vec![
            0.1 + 0.3 * seed.source_index as f32,
            0.1,
            seed.side_px as f32 / 1000.0,
            seed.side_px as f32 / 1000.0,
        ],
        landmarks_normalized: Vec::new(),
        alignment_valid: true,
        quality: seed.quality,
        pose_bucket: "frontal".to_string(),
        operator_owned: false,
        schema_generation: MATCH_SCHEMA_GENERATION.to_string(),
        face_revision: 1,
        created_at: now(),
        updated_at: now(),
    };
    let embedding = FaceEmbedding {
        embedding_id: embedding_id(&face_id, GENERATION),
        face_id: face_id.clone(),
        vector: seed.vector,
        model_generation: GENERATION.to_string(),
        schema_generation: MATCH_SCHEMA_GENERATION.to_string(),
        media_fingerprint: fingerprint,
        face_revision: 1,
        job_id: job_id.to_string(),
        active: true,
        created_at: now(),
    };
    store.upsert_json(FACE_TABLE, &face_id, &face).unwrap();
    store
        .upsert_json(EMBEDDING_TABLE, &embedding.embedding_id, &embedding)
        .unwrap();
    face_id
}

/// `count` faces of one synthetic person, each in its own image.
fn seed_person(fixture: &Fixture, label: &str, axis: usize, count: usize) -> Vec<String> {
    fixture
        .store
        .grouping_test_person(&fixture.job.job_id, label, axis, count)
}

/// Seeding for the service-level worker tests, which cannot reach the
/// private store writers.
impl MatchStore {
    /// Activate the synthetic model generation and open one running job.
    pub(crate) fn grouping_test_job(&self) -> String {
        self.register_model_generation(GENERATION, true).unwrap();
        self.activate_model_generation(GENERATION).unwrap();
        self.set_desired_mode(DesiredMode::Running).unwrap();
        let job = self.create_job("fixture-root", GENERATION).unwrap();
        self.set_job_lifecycle(&job.job_id, JobLifecycle::Running)
            .unwrap()
            .job_id
    }

    /// `count` unassigned faces of one synthetic person, each in its own
    /// image.
    pub(crate) fn grouping_test_person(
        &self,
        job_id: &str,
        label: &str,
        axis: usize,
        count: usize,
    ) -> Vec<String> {
        (0..count)
            .map(|index| {
                let key = format!("fixture/{label}-{index}.jpg");
                seed_into(
                    self,
                    job_id,
                    Seed::new(
                        &key,
                        (axis * 1000 + index) as u64 + 1,
                        vector(axis, 200 + axis * 10 + index, 0.92),
                    ),
                )
            })
            .collect()
    }

    /// One closed video track of `stored` faces whose exemplar is a face of
    /// the synthetic person on `axis`. Returns the track id and its faces.
    pub(crate) fn grouping_test_track(
        &self,
        job_id: &str,
        label: &str,
        axis: usize,
        stored: usize,
    ) -> (String, Vec<String>) {
        seed_track(
            self,
            job_id,
            &format!("fixture/{label}.mp4"),
            (axis * 1000 + 900) as u64,
            vector(axis, 200 + axis * 10 + 5, 0.92),
            stored,
            true,
        )
    }

    /// Settle the job, so that resuming Match starts no index worker for it.
    pub(crate) fn grouping_test_job_completed(&self, job_id: &str) {
        self.set_job_lifecycle(job_id, JobLifecycle::Completed)
            .unwrap();
    }
}

fn run_pass(store: &MatchStore) -> Vec<&'static str> {
    let mut cache = GroupingRunCache::default();
    let mut labels = Vec::new();
    for _ in 0..10_000 {
        match store.grouping_step(&mut cache).unwrap() {
            GroupingStep::Idle => return labels,
            GroupingStep::Advanced(label) => labels.push(label),
        }
    }
    panic!("grouping pass did not settle: {labels:?}");
}

fn group_and_run(store: &MatchStore) -> Vec<&'static str> {
    store.request_grouping_pass().unwrap();
    run_pass(store)
}

fn members(store: &MatchStore) -> BTreeMap<String, String> {
    store
        .list::<MachineClusterMember>(MACHINE_CLUSTER_MEMBER_TABLE)
        .unwrap()
        .into_iter()
        .map(|member| (member.face_id, member.cluster_id))
        .collect()
}

fn clusters(store: &MatchStore) -> Vec<MachineCluster> {
    let mut rows = store.list::<MachineCluster>(MACHINE_CLUSTER_TABLE).unwrap();
    rows.sort_by(|left, right| left.cluster_id.cmp(&right.cluster_id));
    rows
}

/// Everything grouping must never write.
fn operator_truth(store: &MatchStore) -> Vec<Vec<Value>> {
    [
        FACE_TABLE,
        EMBEDDING_TABLE,
        ASSIGNMENT_TABLE,
        CONSTRAINT_TABLE,
        PERSON_TABLE,
        LOOK_TABLE,
        TRUSTED_MEMBER_TABLE,
        TRUSTED_SEARCH_TABLE,
        SUGGESTION_TABLE,
        OPERATION_TABLE,
        EXECUTION_TABLE,
    ]
    .into_iter()
    .map(|table| {
        let mut rows = store.list::<Value>(table).unwrap();
        rows.sort_by_key(Value::to_string);
        rows
    })
    .collect()
}

fn confirm(store: &MatchStore, face_id: &str, person: &Person) {
    let face: FaceObservation = store.require(FACE_TABLE, face_id, "face").unwrap();
    let assignment = Assignment {
        assignment_id: face_id.to_string(),
        face_id: face_id.to_string(),
        person_id: person.person_id.clone(),
        media_key: face.media_key,
        look_id: None,
        placement: "unsorted".to_string(),
        state: "operator_confirmed".to_string(),
        provenance: "fixture".to_string(),
        locked: true,
        model_generation: None,
        calibration_generation: None,
        envelope_hash: None,
        face_revision: face.face_revision,
        person_revision: person.revision,
        operation_id: "fixture-operation".to_string(),
        created_at: now(),
        updated_at: now(),
    };
    store
        .upsert_json(ASSIGNMENT_TABLE, face_id, &assignment)
        .unwrap();
}

/// One video track with `stored` observations at 500 ms steps. The first
/// is the exemplar and carries the embedding; the others are the plain
/// stored observations a finalized track keeps. Returns the track id and
/// the face ids in time order.
fn seed_track(
    store: &MatchStore,
    job_id: &str,
    media_key: &str,
    content_index: u64,
    vector: Vec<f32>,
    stored: usize,
    closed: bool,
) -> (String, Vec<String>) {
    use crate::match_video::{VideoDetection, VideoFrame, VideoPolicy, VideoTime, VideoTracker};
    let fingerprint = content(content_index);
    store
        .enqueue_asset(job_id, media_key, &fingerprint)
        .unwrap();
    let mut tracker = VideoTracker::new(fingerprint.clone(), 0, VideoPolicy::default()).unwrap();
    let mut observations = Vec::new();
    for step in 0..stored {
        observations.extend(
            tracker
                .ingest(VideoFrame {
                    stream_index: 0,
                    playback_origin: VideoTime::default(),
                    time: VideoTime {
                        pts: step as i64 * 500,
                        numerator: 1,
                        denominator: 1000,
                    },
                    frame_sha256: format!("{:064x}", content_index * 1000 + step as u64 + 1),
                    scene_score: 0.0,
                    detections: vec![VideoDetection {
                        source_index: 0,
                        bounds: [0.1, 0.1, 0.3, 0.3],
                        quality: 0.9,
                        pose_bucket: "frontal".into(),
                        detector_generation: "fixture-detector".into(),
                    }],
                })
                .unwrap()
                .observations,
        );
    }
    assert_eq!(observations.len(), stored);
    let track_id = observations[0].track_id.clone();
    let mut rows = Vec::new();
    let mut face_ids = Vec::new();
    for (index, observation) in observations.iter().enumerate() {
        assert_eq!(observation.track_id, track_id);
        let face_id = format!("video-face-{}", observation.observation_id);
        let face = FaceObservation {
            face_id: face_id.clone(),
            media_key: media_key.to_string(),
            media_fingerprint: fingerprint.clone(),
            source_index: index as u32,
            source_width: Some(1000),
            source_height: Some(1000),
            exif_orientation: None,
            bounds_normalized: observation.detection.bounds.to_vec(),
            landmarks_normalized: Vec::new(),
            alignment_valid: index == 0,
            quality: 0.9,
            pose_bucket: "frontal".to_string(),
            operator_owned: false,
            schema_generation: MATCH_SCHEMA_GENERATION.to_string(),
            face_revision: 1,
            created_at: now(),
            updated_at: now(),
        };
        let stored_row = StoredVideoObservation {
            observation_id: observation.observation_id.clone(),
            face_id: face_id.clone(),
            track_id: track_id.clone(),
            media_key: media_key.to_string(),
            media_fingerprint: fingerprint.clone(),
            revision: 1,
            closed: closed && index + 1 == stored,
            exemplar: index == 0,
            payload: serde_json::to_string(observation).unwrap(),
        };
        rows.push((
            FACE_TABLE.to_string(),
            face_id.clone(),
            serde_json::to_value(face).unwrap(),
        ));
        rows.push((
            video::VIDEO_OBSERVATION_TABLE.to_string(),
            stored_row.observation_id.clone(),
            serde_json::to_value(stored_row).unwrap(),
        ));
        face_ids.push(face_id);
    }
    {
        let _guard = store
            .mutation_write_guard("video grouping fixture")
            .unwrap();
        store.commit_owned_unlocked(&rows, &[]).unwrap();
    }
    let embedding = FaceEmbedding {
        embedding_id: embedding_id(&face_ids[0], GENERATION),
        face_id: face_ids[0].clone(),
        vector,
        model_generation: GENERATION.to_string(),
        schema_generation: MATCH_SCHEMA_GENERATION.to_string(),
        media_fingerprint: fingerprint,
        face_revision: 1,
        job_id: job_id.to_string(),
        active: true,
        created_at: now(),
    };
    store
        .upsert_json(EMBEDDING_TABLE, &embedding.embedding_id, &embedding)
        .unwrap();
    (track_id, face_ids)
}

/// Mark the track of this face finished, as finalizing video tracking does.
fn close_track(fixture: &Fixture, face_id: &str) {
    set_track_closed(fixture, face_id, true);
}

/// Set or clear the finished mark that the last observation of a track
/// carries.
fn set_track_closed(fixture: &Fixture, face_id: &str, closed: bool) {
    let observation_id = face_id.strip_prefix("video-face-").unwrap();
    let mut row: StoredVideoObservation = fixture
        .store
        .require(
            video::VIDEO_OBSERVATION_TABLE,
            observation_id,
            "observation",
        )
        .unwrap();
    row.closed = closed;
    fixture
        .store
        .upsert_json(video::VIDEO_OBSERVATION_TABLE, observation_id, &row)
        .unwrap();
}

/// The counts every writer keeps in the state row equal the tables.
fn assert_kept_counts(store: &MatchStore) {
    assert_eq!(
        store.grouping_state().unwrap().counts_json(),
        store.grouping_row_counts_unlocked().unwrap()
    );
}

fn kept_counts(store: &MatchStore) -> (u64, u64, u64) {
    let state = store.grouping_state().unwrap();
    (state.groups, state.grouped_faces, state.deferred_faces)
}

/// Name faces through the real previewed batch correction.
fn name_faces(fixture: &Fixture, person: &Person, faces: &[String]) -> CorrectionReceipt {
    let mut faces = faces.to_vec();
    faces.sort();
    let fences = faces
        .iter()
        .map(|face| {
            fixture
                .store
                .correction_fence_for(face, vec![person.person_id.clone()])
                .unwrap()
        })
        .collect::<Vec<_>>();
    let preview = fixture
        .store
        .batch_correction_preflight(
            BatchCorrectionAction::AssignPerson,
            None,
            Some(&person.person_id),
            faces,
            fences,
        )
        .unwrap();
    fixture.store.apply_batch_correction(&preview).unwrap()
}

fn group_counts(group: &MachineCluster) -> (u64, u64, u64) {
    (group.face_count, group.media_count, group.family_count)
}

#[test]
fn wp089_policy_presets_are_versioned_and_strict_is_tighter() {
    let strict = GroupingPolicy::for_preset(GroupingPreset::Strict);
    let balanced = GroupingPolicy::for_preset(GroupingPreset::Balanced);
    assert_eq!(strict.version, UNNAMED_GROUPING_POLICY_VERSION);
    assert!(strict.link_similarity > balanced.link_similarity);
    assert_eq!(strict.minimum_independent_families, 3);
    assert_eq!(strict.minimum_face_side_px, 112);
    assert_eq!(strict.exemplars_per_group, 16);
    assert_ne!(strict.digest(), balanced.digest());
    assert_eq!(
        GroupingPreset::parse("strict").unwrap(),
        GroupingPreset::Strict
    );
    assert!(GroupingPreset::parse("loose").is_err());
}

#[test]
fn wp089_scene_conflicts_only_inside_one_image_or_overlapping_tracks() {
    let still = |content: &str, slot: &str| GroupingScene {
        kind: SceneKind::Still,
        content: content.into(),
        slot: slot.into(),
        stream: 0,
        start_ms: 0,
        end_ms: 0,
    };
    let track = |slot: &str, start: u64, end: u64| GroupingScene {
        kind: SceneKind::Video,
        content: "clip".into(),
        slot: slot.into(),
        stream: 0,
        start_ms: start,
        end_ms: end,
    };
    assert!(still("a", "0").conflicts(&still("a", "1")));
    // The same detected face in a byte-identical copy is not a conflict.
    assert!(!still("a", "0").conflicts(&still("a", "0")));
    assert!(!still("a", "0").conflicts(&still("b", "1")));
    assert!(track("t1", 0, 1000).conflicts(&track("t2", 500, 1500)));
    assert!(!track("t1", 0, 1000).conflicts(&track("t2", 1001, 2000)));
    assert!(!track("t1", 0, 1000).conflicts(&track("t1", 0, 1000)));
    assert!(!still("clip", "0").conflicts(&track("t1", 0, 1000)));
}

#[test]
fn wp089_groups_dense_faces_defers_sparse_ones_and_writes_no_identity_truth() {
    let fx = fixture("dense");
    let dense = seed_person(&fx, "dense", 0, 4);
    let sparse = seed_person(&fx, "sparse", 1, 2);
    let small = seed(
        &fx,
        Seed {
            side_px: 60,
            ..Seed::new("fixture/small.jpg", 9001, vector(0, 300, 0.92))
        },
    );
    let blurry = seed(
        &fx,
        Seed {
            quality: 0.4,
            ..Seed::new("fixture/blurry.jpg", 9002, vector(0, 301, 0.92))
        },
    );
    let before = operator_truth(&fx.store);
    let labels = group_and_run(&fx.store);
    assert!(labels.contains(&"create"), "{labels:?}");
    assert!(labels.contains(&"pass_complete"), "{labels:?}");
    assert_eq!(before, operator_truth(&fx.store));

    let membership = members(&fx.store);
    let groups = clusters(&fx.store);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].face_count, 4);
    assert_eq!(groups[0].family_count, 4);
    assert_eq!(groups[0].media_count, 4);
    assert_eq!(groups[0].preset, "strict");
    assert_eq!(groups[0].model_generation, GENERATION);
    for face in &dense {
        assert_eq!(membership.get(face), Some(&groups[0].cluster_id));
    }
    for face in sparse.iter().chain([&small, &blurry]) {
        assert!(!membership.contains_key(face));
    }
    let deferred = fx
        .store
        .list::<GroupingDeferred>(GROUPING_DEFERRED_TABLE)
        .unwrap()
        .into_iter()
        .map(|row| (row.face_id, row.reason))
        .collect::<BTreeMap<_, _>>();
    for face in &sparse {
        assert_eq!(
            deferred.get(face).map(String::as_str),
            Some("insufficient_density")
        );
    }
    assert_eq!(
        deferred.get(&small).map(String::as_str),
        Some("below_floor")
    );
    assert_eq!(
        deferred.get(&blurry).map(String::as_str),
        Some("below_floor")
    );

    let status = fx.store.status().unwrap();
    let grouping = &status["grouping"];
    assert_eq!(grouping["counts"]["groups"], 1);
    assert_eq!(grouping["counts"]["grouped_faces"], 4);
    assert_eq!(grouping["phase"], "idle");
    assert_eq!(grouping["pending"], false);
    assert_eq!(grouping["policy_version"], UNNAMED_GROUPING_POLICY_VERSION);
    let rendered = grouping.to_string();
    for face in dense.iter().chain(&sparse) {
        assert!(!rendered.contains(face.as_str()));
    }
    assert!(!rendered.contains("fixture/"));
    close(fx);
}

#[test]
fn wp089_same_image_faces_never_share_a_group() {
    let fx = fixture("same-image");
    let mut faces = seed_person(&fx, "twin", 2, 3);
    // Two near-identical faces inside one photograph are two people.
    let first = seed(
        &fx,
        Seed::new("fixture/pair.jpg", 7000, vector(2, 400, 0.92)),
    );
    let second = seed(
        &fx,
        Seed {
            source_index: 1,
            ..Seed::new("fixture/pair.jpg", 7000, vector(2, 401, 0.92))
        },
    );
    faces.push(first.clone());
    group_and_run(&fx.store);
    let membership = members(&fx.store);
    let both = [membership.get(&first), membership.get(&second)];
    assert!(
        both[0].is_none() || both[1].is_none() || both[0] != both[1],
        "same-image faces shared a group: {both:?}"
    );
    assert!(
        both.iter().any(Option::is_some),
        "one of the pair should group"
    );
    close(fx);
}

#[test]
fn wp089_duplicate_copies_count_once_and_still_join_without_the_index() {
    let fx = fixture("duplicates");
    // Three byte-identical copies of one image are one density family.
    let copies = (0..3)
        .map(|index| {
            let key = format!("fixture/copy-{index}.jpg");
            seed(&fx, Seed::new(&key, 5000, vector(3, 500, 0.92)))
        })
        .collect::<Vec<_>>();
    let other = seed(
        &fx,
        Seed::new("fixture/other.jpg", 5001, vector(3, 501, 0.92)),
    );
    group_and_run(&fx.store);
    assert!(
        clusters(&fx.store).is_empty(),
        "two families must not form a group"
    );

    let third = seed(
        &fx,
        Seed::new("fixture/third.jpg", 5002, vector(3, 502, 0.92)),
    );
    // The index now hides two of the copies; content identity still finds them.
    fx.store
        .grouping_neighbour_omissions
        .lock()
        .unwrap()
        .extend(copies[1..].iter().cloned());
    group_and_run(&fx.store);
    group_and_run(&fx.store);
    let groups = clusters(&fx.store);
    assert_eq!(groups.len(), 1, "{groups:?}");
    assert_eq!(groups[0].family_count, 3);
    assert_eq!(groups[0].face_count, 5);
    assert_eq!(groups[0].media_count, 5);
    let membership = members(&fx.store);
    for face in copies.iter().chain([&other, &third]) {
        assert_eq!(membership.get(face), Some(&groups[0].cluster_id));
    }
    close(fx);
}

#[test]
fn wp089_scan_page_never_splits_the_generations_of_one_face() {
    let ids = |values: &[&str]| {
        values
            .iter()
            .map(|value| value.to_string())
            .collect::<Vec<_>>()
    };
    // A short page is the end of the scan and is consumed whole.
    assert_eq!(scan_page_keep(&ids(&[]), 3), 0);
    assert_eq!(scan_page_keep(&ids(&["a", "b"]), 3), 2);
    // A full page leaves its last face to the next page, whether or not
    // another generation row of that face follows.
    assert_eq!(scan_page_keep(&ids(&["a", "b", "b"]), 3), 1);
    assert_eq!(scan_page_keep(&ids(&["a", "b", "c"]), 3), 2);
    // One face filling the page is consumed so the cursor still advances.
    assert_eq!(scan_page_keep(&ids(&["a", "a", "a"]), 3), 3);
}

#[test]
fn wp089_join_needs_every_exemplar_and_ambiguity_records_similar_groups() {
    let fx = fixture("ambiguous");
    let left = seed_person(&fx, "left", 4, 3);
    let right = seed_person(&fx, "right", 5, 3);
    group_and_run(&fx.store);
    assert_eq!(clusters(&fx.store).len(), 2);

    // A face halfway between both people agrees with every exemplar of both.
    let mut bridge = vec![0.0; EMBEDDING_DIM];
    bridge[4] = 0.70;
    bridge[5] = 0.70;
    bridge[300] = (1.0_f32 - 0.98).sqrt();
    let bridge = seed(&fx, Seed::new("fixture/bridge.jpg", 6000, bridge));
    // A face that matches only the left axis joins the left group.
    let joiner = seed(
        &fx,
        Seed::new("fixture/joiner.jpg", 6001, vector(4, 301, 0.92)),
    );
    group_and_run(&fx.store);

    let membership = members(&fx.store);
    assert!(
        !membership.contains_key(&bridge),
        "an ambiguous face must join nothing"
    );
    assert_eq!(membership.get(&joiner), membership.get(&left[0]));
    assert_ne!(membership.get(&left[0]), membership.get(&right[0]));
    let links = fx
        .store
        .list::<MachineClusterLink>(MACHINE_CLUSTER_LINK_TABLE)
        .unwrap();
    assert_eq!(links.len(), 1);
    let detail = fx
        .store
        .unnamed_group_detail(membership.get(&left[0]).unwrap(), 0, 256)
        .unwrap();
    assert_eq!(detail.similar.len(), 1);
    assert_eq!(
        &detail.similar[0].cluster_id,
        membership.get(&right[0]).unwrap()
    );
    assert_eq!(detail.face_count, 4);
    close(fx);
}

#[test]
fn wp089_incremental_pass_keeps_members_and_full_regroup_reproduces_groups() {
    let fx = fixture("stable");
    seed_person(&fx, "one", 6, 5);
    seed_person(&fx, "two", 7, 4);
    group_and_run(&fx.store);
    let first = members(&fx.store);
    let first_groups = clusters(&fx.store);
    assert_eq!(first_groups.len(), 2);

    // New analysis arrives; existing members never move or renumber.
    seed(
        &fx,
        Seed::new("fixture/one-late.jpg", 6900, vector(6, 310, 0.92)),
    );
    seed_person(&fx, "three", 8, 3);
    group_and_run(&fx.store);
    let second = members(&fx.store);
    for (face, cluster) in &first {
        assert_eq!(second.get(face), Some(cluster));
    }
    assert_eq!(clusters(&fx.store).len(), 3);

    // The full regroup is the deterministic reference: run it twice.
    let before = operator_truth(&fx.store);
    let receipt = fx.store.regroup_unnamed(None, None).unwrap();
    assert_eq!(receipt["action"], "regroup_unnamed");
    // The regroup itself writes one row; the pass that follows removes the
    // old groups in pages before it groups again.
    assert_eq!(receipt["rows_to_remove"]["groups"], 3);
    assert_eq!(members(&fx.store), second);
    let labels = run_pass(&fx.store);
    assert!(labels.contains(&"reset"), "{labels:?}");
    let reference = members(&fx.store);
    let reference_groups = clusters(&fx.store)
        .into_iter()
        .map(|group| (group.cluster_id, group.face_count, group.exemplar_face_ids))
        .collect::<Vec<_>>();
    fx.store.regroup_unnamed(None, None).unwrap();
    run_pass(&fx.store);
    assert_eq!(reference, members(&fx.store));
    assert_eq!(
        reference_groups,
        clusters(&fx.store)
            .into_iter()
            .map(|group| (group.cluster_id, group.face_count, group.exemplar_face_ids))
            .collect::<Vec<_>>()
    );
    assert_eq!(before, operator_truth(&fx.store));
    close(fx);
}

#[test]
fn wp089_pass_resumes_from_its_durable_cursor_after_restart() {
    let mut fx = fixture("resume");
    seed_person(&fx, "one", 9, 4);
    seed_person(&fx, "two", 10, 4);
    fx.store.request_grouping_pass().unwrap();
    let mut cache = GroupingRunCache::default();
    let mut steps = 0;
    // Stop in the middle of the seed phase.
    loop {
        fx.store.grouping_step(&mut cache).unwrap();
        steps += 1;
        let state = fx.store.grouping_state().unwrap();
        if state.phase == "seed" && state.pass_seeds >= 2 {
            break;
        }
        assert!(steps < 200);
    }
    fx = reopen(fx);
    assert!(fx.store.grouping_pending().unwrap());
    run_pass(&fx.store);
    assert_eq!(clusters(&fx.store).len(), 2);
    assert_eq!(members(&fx.store).len(), 8);
    assert!(!fx.store.grouping_pending().unwrap());
    close(fx);
}

#[test]
fn wp089_named_and_ignored_faces_are_pruned_and_empty_groups_disappear() {
    let fx = fixture("prune");
    let faces = seed_person(&fx, "named", 11, 4);
    group_and_run(&fx.store);
    assert_eq!(clusters(&fx.store)[0].face_count, 4);
    let person = fx.store.create_person("Prune fixture", Vec::new()).unwrap();
    // Identity changed outside the correction path: the next pass repairs it.
    confirm(&fx.store, &faces[0], &person);
    group_and_run(&fx.store);
    let groups = clusters(&fx.store);
    assert_eq!(groups[0].face_count, 3);
    assert!(!members(&fx.store).contains_key(&faces[0]));
    assert!(!groups[0].exemplar_face_ids.contains(&faces[0]));
    for face in &faces[1..] {
        confirm(&fx.store, face, &person);
    }
    group_and_run(&fx.store);
    assert!(clusters(&fx.store).is_empty());
    assert!(members(&fx.store).is_empty());
    close(fx);
}

#[test]
fn wp089_naming_steps_are_sized_to_fit_one_stored_operation() {
    let fx = fixture("sizing");
    // One person in 96 different photos: far more than one stored correction
    // operation can hold, and far below the reversible-row limit.
    let mut faces = seed_person(&fx, "many", 1, 96);
    faces.sort();
    group_and_run(&fx.store);
    let groups = clusters(&fx.store);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].face_count, 96);
    let person = fx
        .store
        .create_person("Sizing fixture", Vec::new())
        .unwrap();
    let target = Some(person.person_id.as_str());
    let fences = faces
        .iter()
        .map(|face| {
            fx.store
                .correction_fence_for(face, vec![person.person_id.clone()])
                .unwrap()
        })
        .collect::<Vec<_>>();

    // All 96 at once preview as within the row limit, yet cannot be stored.
    let whole = fx
        .store
        .batch_correction_preflight(
            BatchCorrectionAction::AssignPerson,
            None,
            target,
            faces.clone(),
            fences.clone(),
        )
        .unwrap();
    assert!(whole.within_limit);
    let error = fx.store.apply_batch_correction(&whole).unwrap_err();
    assert!(error.contains("nested-string limit"), "{error}");
    assert!(fx
        .store
        .list::<Assignment>(ASSIGNMENT_TABLE)
        .unwrap()
        .is_empty());

    // The sized step is smaller, and it applies.
    let fence_of = faces
        .iter()
        .cloned()
        .zip(fences.iter().cloned())
        .collect::<BTreeMap<_, _>>();
    let single = faces
        .iter()
        .map(|face| vec![face.clone()])
        .collect::<Vec<_>>();
    let fitting = fx
        .store
        .batch_correction_fitting_units(
            BatchCorrectionAction::AssignPerson,
            None,
            target,
            &single,
            &fence_of,
        )
        .unwrap();
    assert!((1..96).contains(&fitting), "{fitting}");
    // Units that must stay together are counted whole: the same faces in
    // units of 18 fit as fewer units, never as a part of one.
    let grouped = faces.chunks(18).map(<[String]>::to_vec).collect::<Vec<_>>();
    let fitting_units = fx
        .store
        .batch_correction_fitting_units(
            BatchCorrectionAction::AssignPerson,
            None,
            target,
            &grouped,
            &fence_of,
        )
        .unwrap();
    // All 96 faces do not fit, so neither do all six units; one unit does.
    assert!(
        (1..grouped.len()).contains(&fitting_units),
        "{fitting_units}"
    );
    let step = fx
        .store
        .batch_correction_preflight(
            BatchCorrectionAction::AssignPerson,
            None,
            target,
            faces[..fitting].to_vec(),
            fences[..fitting].to_vec(),
        )
        .unwrap();
    fx.store.apply_batch_correction(&step).unwrap();
    assert_eq!(
        fx.store.list::<Assignment>(ASSIGNMENT_TABLE).unwrap().len(),
        fitting
    );

    // A later step takes only faces of the previewed set that are still
    // unnamed members; everything else is reported as skipped, never taken.
    let cluster_id = &groups[0].cluster_id;
    // The confirmed list is taken in its own order, not in FaceId order.
    let allowed = vec![faces[fitting + 1].clone(), faces[fitting].clone()];
    let next = fx
        .store
        .unnamed_group_selection(
            cluster_id,
            GroupSelectionScope::Only(&allowed),
            true,
            None,
            1024,
        )
        .unwrap();
    assert_eq!(next.selectable_faces, 2);
    assert_eq!(
        next.faces
            .iter()
            .map(|face| face.face_id.clone())
            .collect::<Vec<_>>(),
        allowed
    );
    assert!(next.skipped_face_ids.is_empty());
    let stale = vec![faces[0].clone(), "face-that-does-not-exist".to_string()];
    let skipped = fx
        .store
        .unnamed_group_selection(
            cluster_id,
            GroupSelectionScope::Only(&stale),
            true,
            None,
            1024,
        )
        .unwrap();
    assert!(skipped.faces.is_empty());
    assert_eq!(skipped.skipped_stale, 2);
    assert_eq!(
        skipped
            .skipped_face_ids
            .into_iter()
            .collect::<BTreeSet<_>>(),
        stale.iter().cloned().collect::<BTreeSet<_>>()
    );
    close(fx);
}

#[test]
fn wp089_naming_takes_a_video_face_with_every_stored_face_of_its_closed_track() {
    let fx = fixture("track");
    // Two photos and one video track of the same synthetic person: three
    // independent families, of which the track contributes its exemplar.
    let stills = seed_person(&fx, "clip", 30, 2);
    let (track_id, track_faces) = seed_track(
        &fx.store,
        &fx.job.job_id,
        "fixture/clip.mp4",
        30_900,
        vector(30, 505, 0.92),
        3,
        false,
    );
    // While the track is still being followed its face is not grouped: its
    // time range is not final. Two photos alone are below the density floor.
    group_and_run(&fx.store);
    assert!(clusters(&fx.store).is_empty());
    // The waiting face is not recorded, so waiting uses up no retry.
    let deferred = fx
        .store
        .list::<GroupingDeferred>(GROUPING_DEFERRED_TABLE)
        .unwrap();
    assert_eq!(deferred.len(), 2);
    assert!(deferred.iter().all(|row| stills.contains(&row.face_id)));
    // Tracking finishes; the next pass groups the three families.
    close_track(&fx, &track_faces[2]);
    group_and_run(&fx.store);
    let group = clusters(&fx.store).remove(0);
    assert_eq!(group.face_count, 3);
    assert_kept_counts(&fx.store);
    let person = fx.store.create_person("Track fixture", Vec::new()).unwrap();
    let nobody = BTreeSet::new();
    let select = |scope: GroupSelectionScope<'_>, whole_tracks: bool| {
        fx.store
            .unnamed_group_selection(
                &group.cluster_id,
                scope,
                whole_tracks,
                Some(&person.person_id),
                1024,
            )
            .unwrap()
    };
    let taken = |selection: &GroupSelection| {
        selection
            .faces
            .iter()
            .map(|face| face.face_id.clone())
            .collect::<BTreeSet<_>>()
    };
    let still_set = stills.iter().cloned().collect::<BTreeSet<_>>();
    let everything = stills
        .iter()
        .chain(&track_faces)
        .cloned()
        .collect::<BTreeSet<_>>();

    // A track that is being followed again can still gain observations:
    // naming leaves it out whole.
    set_track_closed(&fx, &track_faces[2], false);
    let open = select(GroupSelectionScope::AllExcept(&nobody), true);
    assert_eq!(taken(&open), still_set);
    assert_eq!((open.video_tracks, open.skipped_tracks), (0, 1));
    assert_eq!(open.skipped_face_ids, vec![track_faces[0].clone()]);
    close_track(&fx, &track_faces[2]);

    // Closed: the one listed face stands for all three stored faces.
    let whole = select(GroupSelectionScope::AllExcept(&nobody), true);
    assert_eq!(taken(&whole), everything);
    assert_eq!(
        (
            whole.covered_faces,
            whole.video_tracks,
            whole.partial_tracks,
            whole.skipped_tracks
        ),
        (3, 1, 0, 0)
    );
    // The face of the track that the group lists comes after the faces it
    // does not list, so a naming that stops inside the track leaves the
    // track listed in its group.
    let position = |face_id: &String| {
        whole
            .faces
            .iter()
            .position(|face| &face.face_id == face_id)
            .unwrap()
    };
    assert!(position(&track_faces[0]) > position(&track_faces[1]));
    assert!(position(&track_faces[0]) > position(&track_faces[2]));
    for face in &whole.faces {
        let in_track = track_faces.contains(&face.face_id);
        assert_eq!(
            face.track_id.as_deref(),
            in_track.then_some(track_id.as_str())
        );
    }
    // Ignore and Not a face act on the listed faces only.
    let listed = select(GroupSelectionScope::AllExcept(&nobody), false);
    assert_eq!(listed.faces.len(), 3);
    assert!(listed.faces.iter().all(|face| face.track_id.is_none()));
    // A track with a face that is left out is left out whole.
    let partial = BTreeSet::from([track_faces[1].clone()]);
    let left_out = select(GroupSelectionScope::AllExcept(&partial), true);
    assert_eq!(taken(&left_out), still_set);
    assert_eq!(left_out.skipped_tracks, 1);
    // A confirmed list is taken face by face, in its order; a track may be
    // applied in parts.
    let part = vec![track_faces[1].clone(), stills[0].clone()];
    let listed_part = select(GroupSelectionScope::Only(&part), true);
    assert_eq!(
        listed_part
            .faces
            .iter()
            .map(|face| face.face_id.clone())
            .collect::<Vec<_>>(),
        part
    );
    assert_eq!(listed_part.video_tracks, 1);
    assert!(listed_part.skipped_face_ids.is_empty());

    let fence = |face: &String| {
        fx.store
            .correction_fence_for(face, vec![person.person_id.clone()])
            .unwrap()
    };
    let preflight = |faces: &BTreeSet<String>| {
        let faces = faces.iter().cloned().collect::<Vec<_>>();
        let fences = faces.iter().map(fence).collect::<Vec<_>>();
        fx.store.batch_correction_preflight(
            BatchCorrectionAction::AssignPerson,
            None,
            Some(&person.person_id),
            faces,
            fences,
        )
    };
    // The store accepts a name for part of a closed track: one confirmed
    // naming may apply a track over several operations.
    let mut lacking = everything.clone();
    lacking.remove(&track_faces[2]);
    assert_eq!(preflight(&lacking).unwrap().face_ids.len(), 4);
    // It never puts a second Person on a track.
    let other = fx.store.create_person("Other fixture", Vec::new()).unwrap();
    confirm(&fx.store, &track_faces[2], &other);
    let error = preflight(&lacking).unwrap_err();
    assert!(error.contains("already holds another Person"), "{error}");
    // The selection leaves such a track out whole instead of failing.
    let mixed = select(GroupSelectionScope::AllExcept(&nobody), true);
    assert_eq!(taken(&mixed), still_set);
    assert_eq!(mixed.skipped_tracks, 1);
    fx.store
        .transactional_upserts_deletes(&[], &[(ASSIGNMENT_TABLE, track_faces[2].as_str())])
        .unwrap();
    // A face of the track that already has this Person is the work of an
    // earlier step: the rest of the track is still taken.
    confirm(&fx.store, &track_faces[1], &person);
    let continued = select(GroupSelectionScope::AllExcept(&nobody), true);
    let mut rest = everything.clone();
    rest.remove(&track_faces[1]);
    assert_eq!(taken(&continued), rest);
    assert_eq!((continued.video_tracks, continued.skipped_tracks), (1, 0));
    fx.store
        .transactional_upserts_deletes(&[], &[(ASSIGNMENT_TABLE, track_faces[1].as_str())])
        .unwrap();

    // Sizing takes units in order and never splits one.
    let units = vec![
        vec![stills[0].clone()],
        track_faces.clone(),
        vec![stills[1].clone()],
    ];
    let fences = everything
        .iter()
        .map(|face| (face.clone(), fence(face)))
        .collect::<BTreeMap<_, _>>();
    let fitting = fx
        .store
        .batch_correction_fitting_units(
            BatchCorrectionAction::AssignPerson,
            None,
            Some(&person.person_id),
            &units,
            &fences,
        )
        .unwrap();
    assert_eq!(fitting, 3);

    let preview = preflight(&everything).unwrap();
    assert_eq!(preview.face_ids.len(), 5);
    let receipt = fx.store.apply_batch_correction(&preview).unwrap();
    assert!(clusters(&fx.store).is_empty());
    let assignments = fx.store.list::<Assignment>(ASSIGNMENT_TABLE).unwrap();
    assert_eq!(assignments.len(), 5);
    assert!(assignments.iter().all(|assignment| {
        assignment.person_id == person.person_id
            && assignment.provenance == "operator_group_assignment_v1"
    }));

    // The track is wholly assigned to one Person: the state the track
    // corrections require of a track before they reassign or remove it.
    let track = fx.store.video_track_snapshot(&track_id).unwrap();
    assert_eq!(track.face_ids.len(), 3);
    assert!(track.face_ids.iter().all(|face_id| {
        assignments
            .iter()
            .any(|assignment| &assignment.face_id == face_id)
    }));

    fx.store.undo_correction(&receipt.operation_id).unwrap();
    assert!(fx
        .store
        .list::<Assignment>(ASSIGNMENT_TABLE)
        .unwrap()
        .is_empty());
    close(fx);
}

#[test]
fn wp089_kept_row_counts_match_the_tables_through_every_kind_of_change() {
    let fx = fixture("counts");
    let first = seed_person(&fx, "one", 10, 5);
    seed_person(&fx, "two", 11, 4);
    let loose = seed_person(&fx, "loose", 12, 2);
    group_and_run(&fx.store);
    assert_kept_counts(&fx.store);
    assert_eq!(kept_counts(&fx.store), (2, 9, 2));
    // The group list and status read the kept counts; neither counts a table.
    let page = fx.store.unnamed_groups_page(0, 64).unwrap();
    assert_eq!((page.total_groups, page.total_grouped_faces), (2, 9));
    assert_eq!(
        fx.store.status().unwrap()["grouping"]["counts"],
        fx.store.grouping_state().unwrap().counts_json()
    );

    // A correction: two faces of the first group and one loose face are named.
    let person = fx
        .store
        .create_person("Counts fixture", Vec::new())
        .unwrap();
    let receipt = name_faces(
        &fx,
        &person,
        &[first[0].clone(), first[1].clone(), loose[0].clone()],
    );
    assert_kept_counts(&fx.store);
    assert_eq!(kept_counts(&fx.store), (2, 7, 1));
    // Naming gives the faces a Person, so it queues no pass of its own.
    assert!(!fx.store.grouping_pending().unwrap());

    // Undo returns them to the pool and the next pass takes them back.
    fx.store.undo_correction(&receipt.operation_id).unwrap();
    assert_kept_counts(&fx.store);
    group_and_run(&fx.store);
    assert_kept_counts(&fx.store);
    assert_eq!(kept_counts(&fx.store), (2, 9, 2));

    // Prune: a face named behind grouping's back leaves at the next pass.
    confirm(&fx.store, &first[2], &person);
    group_and_run(&fx.store);
    assert_kept_counts(&fx.store);
    assert_eq!(kept_counts(&fx.store), (2, 8, 2));

    // A regroup writes one row. The old groups stay until the next pass
    // removes them in pages; the counts then start again from zero.
    let before = fx.store.grouping_state().unwrap().counts_json();
    let receipt = fx.store.regroup_unnamed(None, None).unwrap();
    assert_eq!(receipt["rows_to_remove"], before);
    assert_eq!(clusters(&fx.store).len(), 2);
    assert_kept_counts(&fx.store);
    let labels = run_pass(&fx.store);
    assert!(labels.contains(&"reset"), "{labels:?}");
    assert_kept_counts(&fx.store);
    assert_eq!(kept_counts(&fx.store), (2, 8, 2));

    // An offset past the end shows the last page, not an empty one.
    let past = fx.store.unnamed_groups_page(640, 64).unwrap();
    assert_eq!((past.offset, past.rows.len()), (0, 2));
    let group = clusters(&fx.store).remove(0);
    let detail = fx
        .store
        .unnamed_group_detail(&group.cluster_id, 512, 2)
        .unwrap();
    assert_eq!(detail.offset, 2);
    assert_eq!(detail.rows.len(), 2);
    close(fx);
}

#[test]
fn wp089_a_track_split_takes_its_face_out_of_the_group_and_queues_the_next_pass() {
    let fx = fixture("requeue");
    seed_person(&fx, "split", 13, 2);
    let (track_id, track_faces) = seed_track(
        &fx.store,
        &fx.job.job_id,
        "fixture/split.mp4",
        13_900,
        vector(13, 340, 0.92),
        3,
        true,
    );
    group_and_run(&fx.store);
    assert_eq!(clusters(&fx.store)[0].face_count, 3);
    assert!(!fx.store.grouping_pending().unwrap());
    // The last stored observation is split off into a track of its own.
    let last = track_faces[2]
        .strip_prefix("video-face-")
        .unwrap()
        .to_string();
    let preview = fx
        .store
        .preview_video_track_split(&track_id, &[last])
        .unwrap();
    fx.store.apply_video_track_split(&preview).unwrap();
    // The grouped face of the track left its group in the split's own
    // transaction, because its track changed under it, and it still has no
    // Person: the same transaction queued the pass that looks at it again.
    assert!(!members(&fx.store).contains_key(&track_faces[0]));
    assert!(fx.store.grouping_pending().unwrap());
    assert_kept_counts(&fx.store);
    run_pass(&fx.store);
    assert!(members(&fx.store).contains_key(&track_faces[0]));
    assert_kept_counts(&fx.store);
    close(fx);
}

#[test]
fn wp089_a_group_that_loses_exemplars_takes_other_members_in_their_place() {
    let (fx, person) = fixture_with_person("exemplars");
    seed_person(&fx, "many", 14, 20);
    group_and_run(&fx.store);
    let group = clusters(&fx.store).remove(0);
    assert_eq!(group.face_count, 20);
    assert_eq!(group.exemplar_face_ids.len(), 16);
    // Fourteen exemplars are named behind grouping's back; two stay.
    for face_id in &group.exemplar_face_ids[..14] {
        confirm(&fx.store, face_id, &person);
    }
    group_and_run(&fx.store);
    let group = clusters(&fx.store).remove(0);
    assert_eq!(group_counts(&group), (6, 6, 6));
    // Two exemplars are fewer than the family floor, so the group would take
    // no new face. The four other members took the place of the lost ones.
    assert_eq!(group.exemplar_face_ids.len(), 6);
    assert_eq!(group.exemplar_family_ids.len(), 6);
    let listed = members(&fx.store);
    assert!(group
        .exemplar_face_ids
        .iter()
        .all(|face_id| listed.get(face_id) == Some(&group.cluster_id)));
    assert!(listed.contains_key(&group.cover_face_id));
    assert_kept_counts(&fx.store);
    // The group still takes a new face of the same person.
    seed(
        &fx,
        Seed::new("fixture/many-new.jpg", 14_999, vector(14, 370, 0.92)),
    );
    group_and_run(&fx.store);
    assert_eq!(clusters(&fx.store).remove(0).face_count, 7);
    assert_kept_counts(&fx.store);
    close(fx);
}

#[test]
fn wp089_departures_keep_media_and_family_counts_exact() {
    let fx = fixture("recount");
    let faces = seed_person(&fx, "dup", 15, 4);
    // A byte-identical copy of the first photo under another path: one more
    // media file of the same density family.
    let copy = seed(
        &fx,
        Seed::new("fixture/dup-copy.jpg", 15 * 1000 + 1, vector(15, 350, 0.92)),
    );
    group_and_run(&fx.store);
    assert_eq!(group_counts(&clusters(&fx.store)[0]), (5, 5, 4));
    let person = fx
        .store
        .create_person("Recount fixture", Vec::new())
        .unwrap();
    // The copy leaves: its media file goes, its family stays with the original.
    confirm(&fx.store, &copy, &person);
    group_and_run(&fx.store);
    assert_eq!(group_counts(&clusters(&fx.store)[0]), (4, 4, 4));
    // The original leaves as well: now the family goes too.
    confirm(&fx.store, &faces[0], &person);
    group_and_run(&fx.store);
    assert_eq!(group_counts(&clusters(&fx.store)[0]), (3, 3, 3));
    assert_kept_counts(&fx.store);
    close(fx);
}

#[test]
fn wp089_ungrouped_media_lists_only_eligible_faces_left_without_a_group() {
    let fx = fixture("ungrouped");
    seed_person(&fx, "grouped", 16, 4);
    let loose = seed_person(&fx, "loose", 17, 2);
    // Below the size floor: never eligible, never listed.
    let mut small = Seed::new("fixture/small.jpg", 18_001, vector(18, 380, 0.92));
    small.side_px = 50;
    seed(&fx, small);
    // A finished video track of one person: its exemplar is eligible and
    // alone; its two other stored observations are not eligible at all.
    seed_track(
        &fx.store,
        &fx.job.job_id,
        "fixture/alone.mp4",
        19_900,
        vector(19, 390, 0.92),
        3,
        true,
    );
    group_and_run(&fx.store);
    assert_eq!(clusters(&fx.store).len(), 1);
    let all = vec![
        "fixture/alone.mp4".to_string(),
        "fixture/loose-0.jpg".to_string(),
        "fixture/loose-1.jpg".to_string(),
    ];
    let page = fx.store.ungrouped_media_page("", 256).unwrap();
    assert_eq!(page.media_keys, all);
    assert!(!page.has_more && page.next_after.is_none());
    // One row at a time reaches every row and then ends.
    let mut walked = Vec::new();
    let mut after = String::new();
    loop {
        let page = fx.store.ungrouped_media_page(&after, 1).unwrap();
        walked.extend(page.media_keys.clone());
        assert_eq!(page.has_more, page.next_after.is_some());
        match page.next_after {
            Some(next) => after = next,
            None => break,
        }
    }
    assert_eq!(walked, all);
    // A face that is named leaves the page together with its record.
    let person = fx
        .store
        .create_person("Ungrouped fixture", Vec::new())
        .unwrap();
    name_faces(&fx, &person, &[loose[0].clone()]);
    assert_eq!(
        fx.store.ungrouped_media_page("", 256).unwrap().media_keys,
        vec![all[0].clone(), all[2].clone()]
    );
    assert_kept_counts(&fx.store);
    assert!(fx.store.ungrouped_media_page("bad\nkey", 10).is_err());
    assert!(fx.store.ungrouped_media_page("", 257).is_err());
    close(fx);
}

#[test]
fn wp089_a_video_track_that_cannot_be_read_does_not_stall_a_seed() {
    let fx = fixture("badtracks");
    // More unreadable tracks beside one photo than one unit may read.
    for index in 0..TRACK_LOADS_PER_UNIT + 1 {
        let (_, faces) = seed_track(
            &fx.store,
            &fx.job.job_id,
            &format!("fixture/bad-{index}.mp4"),
            20_100 + index as u64,
            vector(20, 400 + index, 0.92),
            2,
            true,
        );
        // The second observation of the track no longer decodes.
        let observation_id = faces[1].strip_prefix("video-face-").unwrap();
        let mut row: StoredVideoObservation = fx
            .store
            .require(
                video::VIDEO_OBSERVATION_TABLE,
                observation_id,
                "observation",
            )
            .unwrap();
        row.payload = "{}".to_string();
        fx.store
            .upsert_json(video::VIDEO_OBSERVATION_TABLE, observation_id, &row)
            .unwrap();
    }
    let photo = seed(
        &fx,
        Seed::new("fixture/near.jpg", 20_001, vector(20, 430, 0.92)),
    );
    // The pass settles. Each failed read is remembered for the seed, so the
    // next unit gets further instead of reading the same tracks again.
    let labels = group_and_run(&fx.store);
    let warm = labels.iter().filter(|label| **label == "warm").count();
    assert!(warm <= 2, "{labels:?}");
    assert!(clusters(&fx.store).is_empty());
    let deferred = fx
        .store
        .list::<GroupingDeferred>(GROUPING_DEFERRED_TABLE)
        .unwrap();
    assert!(deferred
        .iter()
        .any(|row| row.face_id == photo && row.reason == REASON_DENSITY));
    assert_kept_counts(&fx.store);
    close(fx);
}

#[test]
fn wp089_a_seed_reaches_eligible_faces_behind_many_named_neighbours() {
    let (fx, person) = fixture_with_person("crowded");
    // More named faces than the per-seed limit, each nearer to the free
    // faces than the free faces are to each other.
    let policy = GroupingPolicy::for_preset(GroupingPreset::Strict);
    for index in 0..policy.neighbours_per_seed + 2 {
        let face = seed(
            &fx,
            Seed::new(
                &format!("fixture/named-{index}.jpg"),
                21_100 + index as u64,
                vector(21, 300 + index, 0.99),
            ),
        );
        confirm(&fx.store, &face, &person);
    }
    seed_person(&fx, "free", 21, 4);
    group_and_run(&fx.store);
    // The limit is applied to eligible neighbours, so the four free faces
    // find each other behind the named ones.
    let groups = clusters(&fx.store);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].face_count, 4);
    assert_kept_counts(&fx.store);
    close(fx);
}

#[test]
fn wp089_selection_reads_past_stale_members_and_skips_what_the_target_excludes() {
    let fx = fixture("selection");
    seed_person(&fx, "sel", 22, 6);
    group_and_run(&fx.store);
    let group = clusters(&fx.store).remove(0);
    let person = fx
        .store
        .create_person("Selection fixture", Vec::new())
        .unwrap();
    // Weakest match first, as the store lists the group.
    let order = fx
        .store
        .unnamed_group_detail(&group.cluster_id, 0, 256)
        .unwrap()
        .rows
        .into_iter()
        .map(|row| row.face_id)
        .collect::<Vec<_>>();
    // The three weakest members were named behind grouping's back and are
    // not pruned yet.
    for face_id in &order[..3] {
        confirm(&fx.store, face_id, &person);
    }
    let nobody = BTreeSet::new();
    let select = |whole_tracks: bool, target: Option<&str>, limit: usize| {
        fx.store
            .unnamed_group_selection(
                &group.cluster_id,
                GroupSelectionScope::AllExcept(&nobody),
                whole_tracks,
                target,
                limit,
            )
            .unwrap()
    };
    let ids = |selection: &GroupSelection| {
        selection
            .faces
            .iter()
            .map(|face| face.face_id.clone())
            .collect::<Vec<_>>()
    };
    // A limit of two is met from the members behind the stale ones.
    let step = select(true, Some(&person.person_id), 2);
    assert_eq!(ids(&step), order[3..5].to_vec());
    assert_eq!(
        step.skipped_face_ids
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>(),
        order[..3].iter().cloned().collect::<BTreeSet<_>>()
    );
    assert_eq!(step.group_faces, Some(6));

    // A face the operator excluded from the target Person is skipped. It
    // does not fail the request, and Ignore can still take it.
    fx.store
        .upsert_json(
            CONSTRAINT_TABLE,
            "fixture-constraint",
            &CannotLinkConstraint {
                constraint_id: "fixture-constraint".to_string(),
                face_id: order[3].clone(),
                person_id: person.person_id.clone(),
                operation_id: "fixture-operation".to_string(),
                operator_owned: true,
                created_at: now(),
            },
        )
        .unwrap();
    let named = select(true, Some(&person.person_id), 1024);
    assert_eq!(ids(&named), order[4..].to_vec());
    assert!(named.skipped_face_ids.contains(&order[3]));
    let ignored = select(false, None, 1024);
    assert_eq!(ids(&ignored), order[3..].to_vec());
    close(fx);
}

#[test]
fn wp089_a_long_video_track_is_named_over_several_steps_and_a_shared_one_is_left_out() {
    let (fx, person) = fixture_with_person("trackrules");
    // Two people, two photos each, and two finished tracks of the first:
    // one far longer than one stored operation holds, and a short one.
    let stills = seed_person(&fx, "alpha", 23, 2);
    seed_person(&fx, "beta", 24, 2);
    let (long_id, long_track) = seed_track(
        &fx.store,
        &fx.job.job_id,
        "fixture/long.mp4",
        23_900,
        vector(23, 440, 0.92),
        90,
        true,
    );
    let (_, shared_track) = seed_track(
        &fx.store,
        &fx.job.job_id,
        "fixture/shared.mp4",
        23_901,
        vector(23, 441, 0.92),
        3,
        true,
    );
    // The second stored face of the shared track is an exemplar too and
    // looks like the other person.
    let second = shared_track[1].strip_prefix("video-face-").unwrap();
    let mut row: StoredVideoObservation = fx
        .store
        .require(video::VIDEO_OBSERVATION_TABLE, second, "observation")
        .unwrap();
    row.exemplar = true;
    fx.store
        .upsert_json(video::VIDEO_OBSERVATION_TABLE, second, &row)
        .unwrap();
    let mut face: FaceObservation = fx
        .store
        .require(FACE_TABLE, &shared_track[1], "face")
        .unwrap();
    face.alignment_valid = true;
    fx.store
        .upsert_json(FACE_TABLE, &shared_track[1], &face)
        .unwrap();
    let embedding = FaceEmbedding {
        embedding_id: embedding_id(&shared_track[1], GENERATION),
        face_id: shared_track[1].clone(),
        vector: vector(24, 450, 0.92),
        model_generation: GENERATION.to_string(),
        schema_generation: MATCH_SCHEMA_GENERATION.to_string(),
        media_fingerprint: face.media_fingerprint.clone(),
        face_revision: 1,
        job_id: fx.job.job_id.clone(),
        active: true,
        created_at: now(),
    };
    fx.store
        .upsert_json(EMBEDDING_TABLE, &embedding.embedding_id, &embedding)
        .unwrap();
    group_and_run(&fx.store);
    let listed = members(&fx.store);
    let alpha = listed[&stills[0]].clone();
    assert_eq!(listed.get(&long_track[0]), Some(&alpha));
    assert_eq!(listed.get(&shared_track[0]), Some(&alpha));
    assert!(listed
        .get(&shared_track[1])
        .is_some_and(|group| *group != alpha));

    let nobody = BTreeSet::new();
    let select = |scope: GroupSelectionScope<'_>, limit: usize| {
        fx.store
            .unnamed_group_selection(&alpha, scope, true, Some(&person.person_id), limit)
            .unwrap()
    };
    let ids = |selection: &GroupSelection| {
        selection
            .faces
            .iter()
            .map(|face| face.face_id.clone())
            .collect::<Vec<_>>()
    };
    // One confirmation covers the two photos and all 90 stored faces of the
    // long track. The track with a face of the other group is left out.
    let run = select(GroupSelectionScope::AllExcept(&nobody), 1024);
    let ordered = ids(&run);
    assert_eq!(
        ordered.iter().cloned().collect::<BTreeSet<_>>(),
        stills
            .iter()
            .chain(&long_track)
            .cloned()
            .collect::<BTreeSet<_>>()
    );
    assert_eq!(
        (run.video_tracks, run.partial_tracks, run.skipped_tracks),
        (1, 0, 1)
    );
    assert_eq!(run.covered_faces, 3);
    // The listed face of the long track is the last face of that track.
    let last_of_track = ordered
        .iter()
        .rposition(|face_id| long_track.contains(face_id))
        .unwrap();
    assert_eq!(ordered[last_of_track], long_track[0]);
    // A smaller budget ends inside the track and says so; the listed face
    // of the track is not among what it takes.
    let short = select(GroupSelectionScope::AllExcept(&nobody), 50);
    assert_eq!(short.faces.len(), 50);
    assert_eq!(short.partial_tracks, 1);
    assert!(!ids(&short).contains(&long_track[0]));

    // The run: successive steps, each the first faces of what is left that
    // fit one stored operation, each previewed and applied on its own.
    let mut remaining = ordered.clone();
    let mut steps = 0;
    while !remaining.is_empty() {
        let step = select(GroupSelectionScope::Only(&remaining), 96);
        assert!(step.skipped_face_ids.is_empty());
        let step_ids = ids(&step);
        let units = step_ids
            .iter()
            .map(|face_id| vec![face_id.clone()])
            .collect::<Vec<_>>();
        let fences = step_ids
            .iter()
            .map(|face_id| {
                (
                    face_id.clone(),
                    fx.store
                        .correction_fence_for(face_id, vec![person.person_id.clone()])
                        .unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let fitting = fx
            .store
            .batch_correction_fitting_units(
                BatchCorrectionAction::AssignPerson,
                None,
                Some(&person.person_id),
                &units,
                &fences,
            )
            .unwrap();
        assert!(fitting > 0);
        let named = step_ids[..fitting].to_vec();
        name_faces(&fx, &person, &named);
        remaining.retain(|face_id| !named.contains(face_id));
        steps += 1;
        if remaining.contains(&long_track[0]) {
            // The track is named in part and is still listed in its group.
            assert_eq!(members(&fx.store).get(&long_track[0]), Some(&alpha));
        }
        if !remaining.is_empty() {
            // A new preview continues with exactly what is left.
            let again = select(GroupSelectionScope::AllExcept(&nobody), 1024);
            assert_eq!(
                ids(&again).into_iter().collect::<BTreeSet<_>>(),
                remaining.iter().cloned().collect::<BTreeSet<_>>()
            );
        }
    }
    // 92 assignments do not fit one stored operation.
    assert!(steps >= 3, "{steps}");
    // The track is wholly assigned to one Person: the state the track
    // corrections require of a track.
    let assignments = fx.store.list::<Assignment>(ASSIGNMENT_TABLE).unwrap();
    assert_eq!(assignments.len(), 92);
    assert!(assignments
        .iter()
        .all(|assignment| assignment.person_id == person.person_id));
    let track = fx.store.video_track_snapshot(&long_id).unwrap();
    assert_eq!(track.face_ids.len(), 90);
    assert!(track.face_ids.iter().all(|face_id| assignments
        .iter()
        .any(|assignment| &assignment.face_id == face_id)));
    assert!(!members(&fx.store).contains_key(&long_track[0]));
    assert_kept_counts(&fx.store);
    close(fx);
}

#[test]
fn wp089_the_dry_run_stops_when_asked_and_runs_while_match_is_paused() {
    let fx = fixture("drystop");
    seed_person(&fx, "dry", 25, 4);
    let stop = std::sync::atomic::AtomicBool::new(true);
    assert_eq!(
        fx.store.grouping_dry_run(&[0.60], 100, &stop).unwrap_err(),
        "grouping_dry_run_stopped"
    );
    // Started while Match is paused, it runs to its end.
    fx.store
        .set_desired_mode(DesiredMode::OperatorPaused)
        .unwrap();
    let running = std::sync::atomic::AtomicBool::new(false);
    let report = fx.store.grouping_dry_run(&[0.60], 100, &running).unwrap();
    assert_eq!(report["eligible_seeds"], 4);
    assert_eq!(report["writes"], 0);
    close(fx);
}

#[test]
fn wp089_assign_person_previews_applies_evicts_and_undoes_after_restart() {
    let mut fx = fixture("assign");
    let mut faces = seed_person(&fx, "assign", 12, 4);
    faces.sort();
    group_and_run(&fx.store);
    let group = clusters(&fx.store).remove(0);
    let person = fx
        .store
        .create_person("Assign fixture", Vec::new())
        .unwrap();
    let selection = fx
        .store
        .unnamed_group_selection(
            &group.cluster_id,
            GroupSelectionScope::AllExcept(&BTreeSet::from([faces[3].clone()])),
            true,
            None,
            1024,
        )
        .unwrap();
    assert_eq!(selection.selectable_faces, 3);
    let mut selected = selection
        .faces
        .iter()
        .map(|face| face.face_id.clone())
        .collect::<Vec<_>>();
    selected.sort();
    assert_eq!(selected, faces[..3].to_vec());
    let fences = selected
        .iter()
        .map(|face| {
            fx.store
                .correction_fence_for(face, vec![person.person_id.clone()])
                .unwrap()
        })
        .collect::<Vec<_>>();
    let preview = fx
        .store
        .batch_correction_preflight(
            BatchCorrectionAction::AssignPerson,
            None,
            Some(&person.person_id),
            selected.clone(),
            fences.clone(),
        )
        .unwrap();
    assert_eq!(preview.affected_counts.faces, 3);
    assert_eq!(preview.affected_counts.media, 3);
    assert_eq!(preview.affected_counts.persons, 1);
    assert_eq!(preview.delta_counts.assignments, 3);
    assert_eq!(preview.required_reversible_rows, 3);
    assert!(preview.within_limit);
    // A preview writes nothing.
    assert!(fx
        .store
        .list::<Assignment>(ASSIGNMENT_TABLE)
        .unwrap()
        .is_empty());
    // A source Person is not accepted and a stale fence fails closed.
    assert!(fx
        .store
        .batch_correction_preflight(
            BatchCorrectionAction::AssignPerson,
            Some(&person.person_id),
            Some(&person.person_id),
            selected.clone(),
            fences.clone(),
        )
        .is_err());
    let mut stale = fences.clone();
    stale[0].face_revision += 1;
    assert!(fx
        .store
        .batch_correction_preflight(
            BatchCorrectionAction::AssignPerson,
            None,
            Some(&person.person_id),
            selected.clone(),
            stale,
        )
        .is_err());

    let receipt = fx.store.apply_batch_correction(&preview).unwrap();
    assert_eq!(receipt.kind, "batch_assign_person");
    assert_eq!(receipt.changed_rows, 3);
    let assignments = fx.store.list::<Assignment>(ASSIGNMENT_TABLE).unwrap();
    assert_eq!(assignments.len(), 3);
    for assignment in &assignments {
        assert_eq!(assignment.state, "operator_confirmed");
        assert_eq!(assignment.provenance, GROUP_ASSIGNMENT_PROVENANCE);
        assert_eq!(assignment.placement, "unsorted");
        assert!(assignment.locked && assignment.look_id.is_none());
        assert_eq!(assignment.person_id, person.person_id);
    }
    // A group name never enrolls a trusted reference.
    assert!(fx
        .store
        .list::<Value>(TRUSTED_MEMBER_TABLE)
        .unwrap()
        .is_empty());
    // The named faces left the group in the same transaction.
    let membership = members(&fx.store);
    assert_eq!(membership.len(), 1);
    assert!(membership.contains_key(&faces[3]));
    assert_eq!(clusters(&fx.store)[0].face_count, 1);
    // Already assigned faces are refused, not replaced.
    assert!(fx.store.apply_batch_correction(&preview).is_err());

    fx = reopen(fx);
    let undo = fx.store.undo_correction(&receipt.operation_id).unwrap();
    assert_eq!(undo.kind, "undo_correction");
    assert!(fx
        .store
        .list::<Assignment>(ASSIGNMENT_TABLE)
        .unwrap()
        .is_empty());
    // The one face left behind is below the density floor, so the next
    // pass dissolves that group and the four faces form one group again.
    group_and_run(&fx.store);
    assert_eq!(members(&fx.store).len(), 4);
    assert_eq!(clusters(&fx.store).len(), 1);
    close(fx);
}

#[test]
fn wp089_assign_person_rejects_assigned_ignored_and_cannot_linked_faces() {
    let fx = fixture("assign-reject");
    let mut faces = seed_person(&fx, "reject", 13, 3);
    faces.sort();
    let person = fx
        .store
        .create_person("Reject fixture", Vec::new())
        .unwrap();
    let other = fx.store.create_person("Other fixture", Vec::new()).unwrap();
    let plan = |store: &MatchStore, face: &str| {
        let fence = store
            .correction_fence_for(face, vec![person.person_id.clone()])
            .unwrap();
        store.batch_correction_preflight(
            BatchCorrectionAction::AssignPerson,
            None,
            Some(&person.person_id),
            vec![face.to_string()],
            vec![fence],
        )
    };
    assert!(plan(&fx.store, &faces[0]).is_ok());
    confirm(&fx.store, &faces[0], &other);
    assert!(plan(&fx.store, &faces[0])
        .unwrap_err()
        .contains("already has an assignment"));
    let constraint = CannotLinkConstraint {
        constraint_id: cannot_link_id(&faces[1], &person.person_id),
        face_id: faces[1].clone(),
        person_id: person.person_id.clone(),
        operation_id: "fixture-operation".into(),
        operator_owned: true,
        created_at: now(),
    };
    fx.store
        .upsert_json(CONSTRAINT_TABLE, &constraint.constraint_id, &constraint)
        .unwrap();
    assert!(plan(&fx.store, &faces[1])
        .unwrap_err()
        .contains("cannot-linked"));
    let disposition = FaceDisposition {
        face_id: faces[2].clone(),
        media_key: "fixture/reject-2.jpg".into(),
        disposition: "ignored".into(),
        operation_id: "fixture-operation".into(),
        face_revision: 1,
        created_at: now(),
        updated_at: now(),
    };
    fx.store
        .upsert_json(FACE_DISPOSITION_TABLE, &faces[2], &disposition)
        .unwrap();
    assert!(plan(&fx.store, &faces[2])
        .unwrap_err()
        .contains("ignored or marked not a face"));
    close(fx);
}

#[test]
fn wp089_rebuild_removes_every_group_row_and_keeps_operator_truth() {
    let fx = fixture("rebuild");
    let faces = seed_person(&fx, "rebuild", 14, 4);
    seed_person(&fx, "sparse", 15, 1);
    let person = fx
        .store
        .create_person("Rebuild fixture", Vec::new())
        .unwrap();
    group_and_run(&fx.store);
    assert_eq!(members(&fx.store).len(), 4);
    confirm(&fx.store, &faces[0], &person);
    let people = fx.store.list::<Value>(PERSON_TABLE).unwrap();
    let assignments = fx.store.list::<Value>(ASSIGNMENT_TABLE).unwrap();

    fx.store
        .set_desired_mode(DesiredMode::OperatorPaused)
        .unwrap();
    let preview = fx.store.preview_rebuild_match_analysis().unwrap();
    assert!(
        preview.affected.machine_clusters >= 6,
        "{:?}",
        preview.affected
    );
    for (table, _) in GROUPING_TABLES {
        assert!(preview.manifests.iter().any(|manifest| {
            manifest.table == table
                && manifest.state_class == MatchStateClass::Regenerable
                && manifest.selected_for_rebuild
        }));
    }
    fx.store.rebuild_match_analysis(&preview).unwrap();
    for (table, _) in GROUPING_TABLES {
        assert_eq!(fx.store.count(table).unwrap(), 0, "{table}");
    }
    assert_eq!(people, fx.store.list::<Value>(PERSON_TABLE).unwrap());
    assert_eq!(
        assignments,
        fx.store.list::<Value>(ASSIGNMENT_TABLE).unwrap()
    );
    close(fx);
}

#[test]
fn wp089_index_omission_is_reported_and_never_causes_a_wrong_join() {
    let fx = fixture("omission");
    let faces = seed_person(&fx, "probe", 16, 6);
    seed_person(&fx, "other", 17, 4);
    {
        let _guard = fx.store.database_read_guard("probe").unwrap();
        let policy = GroupingPolicy::for_preset(GroupingPreset::Strict);
        let clean = fx
            .store
            .grouping_probe_unlocked(GENERATION, &policy)
            .unwrap();
        assert!(clean.plan_uses_hnsw, "{clean:?}");
        assert_eq!(clean.state, "passed", "{clean:?}");
        assert!(clean.expected > 0);
    }
    fx.store
        .grouping_neighbour_omissions
        .lock()
        .unwrap()
        .insert(faces[1].clone());
    group_and_run(&fx.store);
    let state = fx.store.grouping_state().unwrap();
    assert_eq!(state.probe_state, "index_omission_suspected");
    assert!(state.probe_omitted > 0);
    assert_eq!(
        fx.store.status().unwrap()["grouping"]["index_probe"]["state"],
        "index_omission_suspected"
    );
    // The hidden face is merely missing from its group; no group mixes people.
    let membership = members(&fx.store);
    let mut by_group: BTreeMap<&String, BTreeSet<&str>> = BTreeMap::new();
    for (face, cluster) in &membership {
        let person = if faces.contains(face) {
            "probe"
        } else {
            "other"
        };
        by_group.entry(cluster).or_default().insert(person);
    }
    assert!(
        by_group.values().all(|people| people.len() == 1),
        "{by_group:?}"
    );
    close(fx);
}

#[test]
fn wp089_batched_eligibility_matches_the_explicit_review_adapter() {
    let fx = fixture("parity");
    let faces = seed_person(&fx, "parity", 18, 4);
    let person = fx
        .store
        .create_person("Parity fixture", Vec::new())
        .unwrap();
    confirm(&fx.store, &faces[0], &person);
    let constraint = CannotLinkConstraint {
        constraint_id: cannot_link_id(&faces[1], &person.person_id),
        face_id: faces[1].clone(),
        person_id: person.person_id.clone(),
        operation_id: "fixture-operation".into(),
        operator_owned: true,
        created_at: now(),
    };
    fx.store
        .upsert_json(CONSTRAINT_TABLE, &constraint.constraint_id, &constraint)
        .unwrap();
    let mut embedding: FaceEmbedding = fx
        .store
        .require(
            EMBEDDING_TABLE,
            &embedding_id(&faces[2], GENERATION),
            "embedding",
        )
        .unwrap();
    embedding.face_revision += 1;
    fx.store
        .upsert_json(EMBEDDING_TABLE, &embedding.embedding_id, &embedding)
        .unwrap();
    let mut ids = faces.clone();
    ids.push("face-does-not-exist".to_string());
    ids.sort();
    let policy = GroupingPolicy {
        minimum_face_side_px: 0,
        ..GroupingPolicy::for_preset(GroupingPreset::Strict)
    };
    let review = fx
        .store
        .review_unnamed_clusters(&UnnamedClusterReviewRequest {
            face_ids: ids.clone(),
            model_generation: GENERATION.into(),
            similarity_threshold: policy.link_similarity,
            minimum_quality: policy.minimum_quality,
            minimum_independent_families: 1,
        })
        .unwrap();
    let verdicts = {
        let _guard = fx.store.database_read_guard("parity").unwrap();
        fx.store
            .grouping_faces_unlocked(
                &ids,
                GENERATION,
                &policy,
                &mut HashMap::new(),
                &mut TrackSceneCache::unbounded(),
            )
            .unwrap()
    };
    for row in review.rows {
        let expected = row.exclusion_reason.as_deref();
        match verdicts.get(&row.face_id).unwrap() {
            FaceVerdict::Eligible(_) => assert_eq!(expected, None, "{}", row.face_id),
            FaceVerdict::Ineligible(reason) => {
                assert_eq!(expected, Some(*reason), "{}", row.face_id)
            }
        }
    }
    close(fx);
}

#[test]
fn wp089_scan_and_member_queries_use_their_indexes() {
    let fx = fixture("plans");
    seed_person(&fx, "plan", 19, 4);
    group_and_run(&fx.store);
    let cluster = clusters(&fx.store).remove(0).cluster_id;
    let db = fx.store.store.db();
    let plans: Vec<Vec<Value>> = surreal_store::run(async move {
        let mut response = db
            .query(format!(
                "SELECT face_id FROM {EMBEDDING_TABLE} WITH INDEX match_embedding_face_generation WHERE face_id > $after ORDER BY face_id ASC LIMIT 128 EXPLAIN FULL; SELECT * OMIT id FROM {MACHINE_CLUSTER_MEMBER_TABLE} WITH INDEX match_machine_cluster_member_weakest WHERE cluster_id = $cluster ORDER BY similarity ASC, face_id ASC LIMIT 256 START 0 EXPLAIN FULL; SELECT * OMIT id FROM {MACHINE_CLUSTER_MEMBER_TABLE} WITH INDEX match_machine_cluster_member_face WHERE face_id > $after ORDER BY face_id ASC LIMIT 64 EXPLAIN FULL;"
            ))
            .bind(("after", String::new()))
            .bind(("cluster", cluster))
            .await
            .map_err(|error| error.to_string())?;
        let mut out = Vec::new();
        for index in 0..3 {
            out.push(response.take::<Vec<Value>>(index).map_err(|e| e.to_string())?);
        }
        Ok::<_, String>(out)
    })
    .unwrap();
    for (plan, index) in plans.iter().zip([
        "match_embedding_face_generation",
        "match_machine_cluster_member_weakest",
        "match_machine_cluster_member_face",
    ]) {
        let plan = Value::Array(plan.clone());
        assert!(json_contains(&plan, index), "{index}: {plan}");
        assert!(!json_contains(&plan, "TableScan"), "{index}: {plan}");
    }
    close(fx);
}

#[test]
fn wp089_pages_are_bounded_ordered_and_reach_the_last_row() {
    let fx = fixture("pages");
    seed_person(&fx, "big", 20, 6);
    seed_person(&fx, "mid", 21, 4);
    seed_person(&fx, "low", 22, 3);
    seed_person(&fx, "loose", 23, 2);
    group_and_run(&fx.store);
    let page = fx.store.unnamed_groups_page(0, 2).unwrap();
    assert_eq!(page.total_groups, 3);
    assert_eq!(page.total_grouped_faces, 13);
    assert_eq!(
        page.rows
            .iter()
            .map(|row| row.face_count)
            .collect::<Vec<_>>(),
        vec![6, 4]
    );
    let cover = page.rows[0].cover.as_ref().unwrap();
    assert_eq!(cover.kind, "image");
    assert_eq!(cover.bounds_normalized.len(), 4);
    let last = fx.store.unnamed_groups_page(2, 2).unwrap();
    assert_eq!(last.rows.len(), 1);
    assert_eq!(last.rows[0].face_count, 3);
    assert!(fx.store.unnamed_groups_page(0, 65).is_err());

    let detail = fx
        .store
        .unnamed_group_detail(&page.rows[0].cluster_id, 4, 4)
        .unwrap();
    assert_eq!(detail.face_count, 6);
    assert_eq!(detail.rows.len(), 2);
    assert!(detail.rows.iter().all(|row| row.face_revision == 1));
    // Weakest-first order is the stored order; no similarity leaves the store.
    assert!(!serde_json::to_string(&detail)
        .unwrap()
        .contains("similarity"));

    let ungrouped = fx.store.ungrouped_media_page("", 1).unwrap();
    assert_eq!(ungrouped.media_keys.len(), 1);
    assert!(ungrouped.has_more);
    assert_eq!(ungrouped.next_after.as_ref(), ungrouped.media_keys.last());
    let rest = fx
        .store
        .ungrouped_media_page(ungrouped.next_after.as_deref().unwrap(), 256)
        .unwrap();
    assert_eq!(rest.media_keys.len(), 1);
    assert!(!rest.has_more);
    assert!(rest.next_after.is_none());
    assert_ne!(ungrouped.media_keys, rest.media_keys);
    assert!(ungrouped
        .media_keys
        .iter()
        .chain(&rest.media_keys)
        .all(|key| key.starts_with("fixture/loose-")));
    close(fx);
}

#[test]
fn wp089_likely_people_order_the_naming_list_and_write_nothing() {
    let fx = fixture("hint");
    seed_person(&fx, "unknown", 24, 4);
    // Faces of two named People near the unknown group, at different distances.
    let near = seed(
        &fx,
        Seed::new("fixture/near.jpg", 8000, vector(24, 330, 0.95)),
    );
    let far = seed(
        &fx,
        Seed::new("fixture/far.jpg", 8001, vector(24, 331, 0.80)),
    );
    let automatic = seed(
        &fx,
        Seed::new("fixture/auto.jpg", 8002, vector(24, 332, 0.97)),
    );
    let near_person = fx.store.create_person("Zed Near", Vec::new()).unwrap();
    let far_person = fx.store.create_person("Amy Far", Vec::new()).unwrap();
    let auto_person = fx.store.create_person("Bob Auto", Vec::new()).unwrap();
    fx.store.create_person("Cal Unrelated", Vec::new()).unwrap();
    confirm(&fx.store, &near, &near_person);
    confirm(&fx.store, &far, &far_person);
    // A strict-automatic assignment is not operator truth and never counts.
    confirm(&fx.store, &automatic, &auto_person);
    let mut assignment: Assignment = fx
        .store
        .require(ASSIGNMENT_TABLE, &automatic, "assignment")
        .unwrap();
    assignment.state = "committed_strict_automatic".into();
    assignment.locked = false;
    fx.store
        .upsert_json(ASSIGNMENT_TABLE, &automatic, &assignment)
        .unwrap();
    group_and_run(&fx.store);
    let group = clusters(&fx.store).remove(0);
    assert_eq!(group.face_count, 4);

    let before = operator_truth(&fx.store);
    let likely = fx
        .store
        .unnamed_group_likely_person_ids(&group.cluster_id)
        .unwrap();
    assert_eq!(
        likely,
        vec![near_person.person_id.clone(), far_person.person_id.clone()]
    );
    let revision = fx.store.execution_state().unwrap().catalog_revision;
    let listed = fx
        .store
        .group_naming_autocomplete(&likely, "", revision, 32)
        .unwrap();
    assert_eq!(
        listed
            .likely
            .iter()
            .map(|row| row.display_name.as_str())
            .collect::<Vec<_>>(),
        vec!["Zed Near", "Amy Far"]
    );
    // The rest keeps the existing alphabetical order without duplicates.
    assert_eq!(
        listed
            .rows
            .iter()
            .map(|row| row.display_name.as_str())
            .collect::<Vec<_>>(),
        vec!["Bob Auto", "Cal Unrelated"]
    );
    // Typed text filters likely People exactly like every other row.
    let filtered = fx
        .store
        .group_naming_autocomplete(&likely, "amy", revision, 32)
        .unwrap();
    assert_eq!(filtered.likely.len(), 1);
    assert_eq!(filtered.likely[0].person_id, far_person.person_id);
    assert!(filtered.rows.is_empty());
    assert!(fx
        .store
        .group_naming_autocomplete(&likely, "", revision + 1, 32)
        .is_err());
    assert!(!serde_json::to_string(&listed).unwrap().contains("0."));
    assert_eq!(before, operator_truth(&fx.store));
    assert_eq!(members(&fx.store).len(), 4);
    close(fx);
}

#[test]
fn wp089_dry_run_reports_counts_only_and_writes_nothing() {
    let fx = fixture("dry-run");
    let faces = seed_person(&fx, "dry", 25, 5);
    // Pairwise cosine near 0.55: grouped at 0.50 only.
    for index in 0..3 {
        let key = format!("fixture/loose-{index}.jpg");
        seed(
            &fx,
            Seed::new(&key, 8100 + index, vector(26, 340 + index as usize, 0.745)),
        );
    }
    let before = operator_truth(&fx.store);
    let rows_before = fx.store.grouping_row_counts_unlocked().unwrap();
    let running = std::sync::atomic::AtomicBool::new(false);
    let report = fx
        .store
        .grouping_dry_run(&[0.60, 0.50], 10_000, &running)
        .unwrap();
    assert_eq!(report["scope"], "read_only_calibration_dry_run");
    assert_eq!(report["writes"], 0);
    assert_eq!(report["eligible_seeds"], 8);
    assert_eq!(report["truncated_at_seed_limit"], false);
    assert_eq!(report["lanes"][0]["groups"], 1);
    assert_eq!(report["lanes"][0]["grouped_faces"], 5);
    assert_eq!(report["lanes"][1]["groups"], 2);
    assert_eq!(report["lanes"][1]["grouped_faces"], 8);
    assert_eq!(report["lanes"][0]["group_size_histogram"]["5_9"], 1);
    assert!(report["index_probe"]["state"].is_string());
    let rendered = report.to_string();
    assert!(!rendered.contains("fixture/"));
    for face in &faces {
        assert!(!rendered.contains(face.as_str()));
    }
    assert_eq!(before, operator_truth(&fx.store));
    assert_eq!(
        rows_before,
        fx.store.grouping_row_counts_unlocked().unwrap()
    );
    let limited = fx.store.grouping_dry_run(&[0.60], 2, &running).unwrap();
    assert_eq!(limited["truncated_at_seed_limit"], true);
    assert!(fx.store.grouping_dry_run(&[], 10, &running).is_err());
    assert!(fx.store.grouping_dry_run(&[1.5], 10, &running).is_err());
    close(fx);
}

#[test]
fn wp089_pause_and_holds_close_grouping_admission() {
    let fx = fixture("admission");
    assert!(fx.store.grouping_admission_open().unwrap());
    fx.store.add_hold(HoldReason::ViewerPlayback).unwrap();
    assert!(!fx.store.grouping_admission_open().unwrap());
    fx.store.remove_hold(HoldReason::ViewerPlayback).unwrap();
    fx.store.add_hold(HoldReason::ImmersiveFullscreen).unwrap();
    assert!(!fx.store.grouping_admission_open().unwrap());
    fx.store
        .remove_hold(HoldReason::ImmersiveFullscreen)
        .unwrap();
    fx.store
        .set_desired_mode(DesiredMode::OperatorPaused)
        .unwrap();
    assert!(!fx.store.grouping_admission_open().unwrap());
    fx.store.set_desired_mode(DesiredMode::Running).unwrap();
    assert!(fx.store.grouping_admission_open().unwrap());
    close(fx);
}

#[test]
fn wp089_schema_v22_store_migrates_to_v23_with_empty_group_tables() {
    let fx = fixture("migration");
    seed_person(&fx, "kept", 27, 3);
    let faces_before = fx.store.count(FACE_TABLE).unwrap();
    let db = fx.store.store.db();
    surreal_store::run(async move {
        db.query(format!(
            "BEGIN TRANSACTION; REMOVE TABLE {MACHINE_CLUSTER_TABLE}; REMOVE TABLE {MACHINE_CLUSTER_MEMBER_TABLE}; REMOVE TABLE {MACHINE_CLUSTER_LINK_TABLE}; REMOVE TABLE {GROUPING_DEFERRED_TABLE}; REMOVE TABLE {GROUPING_STATE_TABLE}; UPDATE match_schema_state:global SET schema_version = 22; COMMIT TRANSACTION;"
        ))
        .await
        .map_err(|error| error.to_string())?
        .check()
        .map_err(|error| error.to_string())?;
        Ok::<(), String>(())
    })
    .unwrap();
    let fx = reopen(fx);
    let marker: Value = fx
        .store
        .get_one("match_schema_state", "global")
        .unwrap()
        .unwrap();
    assert_eq!(marker["schema_version"], MATCH_SCHEMA_VERSION);
    // The 22 -> 23 step is followed by the 23 -> 24 step.
    assert_eq!(MATCH_SCHEMA_VERSION, 24);
    assert_eq!(fx.store.count(FACE_TABLE).unwrap(), faces_before);
    for (table, _) in GROUPING_TABLES {
        assert_eq!(fx.store.count(table).unwrap(), 0, "{table}");
    }
    // An upgraded store that never grouped queues its first pass itself.
    assert!(fx.store.bootstrap_grouping_request().unwrap());
    assert!(!fx.store.bootstrap_grouping_request().unwrap());
    run_pass(&fx.store);
    assert_eq!(clusters(&fx.store).len(), 1);
    close(fx);
}

/// WP-089: a schema 23 store without the custom link similarity fields
/// migrates to 24 and then stores a custom value.
#[test]
fn wp089_schema_v23_store_migrates_to_v24_with_the_custom_similarity_field() {
    let fx = fixture("migration-v24");
    let db = fx.store.store.db();
    surreal_store::run(async move {
        db.query(format!(
            "BEGIN TRANSACTION; REMOVE FIELD link_similarity_hundredths ON TABLE {GROUPING_STATE_TABLE}; REMOVE FIELD link_similarity_hundredths ON TABLE {MACHINE_CLUSTER_TABLE}; UPDATE match_schema_state:global SET schema_version = 23; COMMIT TRANSACTION;"
        ))
        .await
        .map_err(|error| error.to_string())?
        .check()
        .map_err(|error| error.to_string())?;
        Ok::<(), String>(())
    })
    .unwrap();
    let fx = reopen(fx);
    let marker: Value = fx
        .store
        .get_one("match_schema_state", "global")
        .unwrap()
        .unwrap();
    assert_eq!(marker["schema_version"], 24);
    fx.store.regroup_unnamed(None, Some(65)).unwrap();
    assert_eq!(
        fx.store
            .grouping_state()
            .unwrap()
            .link_similarity_hundredths,
        Some(65)
    );
    close(fx);
}

/// WP-089: the Match settings slider value. A custom link similarity is
/// stored, kept by a plain regroup, carried by every group formed under it,
/// cleared by a preset or by its own preset value, and bounded.
#[test]
fn wp089_custom_link_similarity_regroups_resets_and_is_bounded() {
    let fx = fixture("custom-similarity");
    seed_person(&fx, "kept", 27, 3);
    let strict = GroupingPolicy::for_preset(GroupingPreset::Strict);
    assert_eq!(
        fx.store
            .grouping_state()
            .unwrap()
            .link_similarity_hundredths,
        None
    );

    let receipt = fx
        .store
        .regroup_unnamed(Some(GroupingPreset::Strict), Some(62))
        .unwrap();
    assert_eq!(receipt["link_similarity_hundredths"], 62);
    assert_eq!(receipt["custom_link_similarity"], true);
    let state = fx.store.grouping_state().unwrap();
    assert_eq!(state.link_similarity_hundredths, Some(62));
    let policy = state.policy().unwrap();
    assert_eq!(policy.link_similarity, 0.62);
    assert_eq!(state.policy_digest, policy.digest());
    assert_ne!(state.policy_digest, strict.digest());
    run_pass(&fx.store);
    let formed = clusters(&fx.store);
    assert!(!formed.is_empty());
    assert!(formed
        .iter()
        .all(|cluster| cluster.link_similarity_hundredths == Some(62)
            && cluster.policy_digest == policy.digest()));

    // A regroup without a choice keeps the custom value.
    fx.store.regroup_unnamed(None, None).unwrap();
    assert_eq!(
        fx.store
            .grouping_state()
            .unwrap()
            .link_similarity_hundredths,
        Some(62)
    );
    // Reset to the default: the preset's own value is no custom value.
    let reset = fx
        .store
        .regroup_unnamed(Some(GroupingPreset::Strict), Some(60))
        .unwrap();
    assert_eq!(reset["custom_link_similarity"], false);
    let state = fx.store.grouping_state().unwrap();
    assert_eq!(state.link_similarity_hundredths, None);
    assert_eq!(state.policy_digest, strict.digest());
    // A preset alone clears a custom value.
    fx.store
        .regroup_unnamed(Some(GroupingPreset::Strict), Some(55))
        .unwrap();
    fx.store
        .regroup_unnamed(Some(GroupingPreset::Balanced), None)
        .unwrap();
    assert_eq!(
        fx.store
            .grouping_state()
            .unwrap()
            .link_similarity_hundredths,
        None
    );
    for value in [49, 71] {
        assert!(fx.store.regroup_unnamed(None, Some(value)).is_err());
    }
    assert_eq!(fx.store.grouping_state().unwrap().preset, "balanced");

    let setting = fx.store.grouping_link_similarity_setting().unwrap();
    assert_eq!(setting["link_similarity_hundredths"], 50);
    assert_eq!(setting["custom"], false);
    assert_eq!(setting["default_hundredths"], 60);
    assert_eq!(setting["minimum_hundredths"], 50);
    assert_eq!(setting["maximum_hundredths"], 70);
    assert_eq!(link_similarity_hundredths(0.62), Some(62));
    assert_eq!(link_similarity_hundredths(0.50), Some(50));
    assert_eq!(link_similarity_hundredths(0.70), Some(70));
    assert_eq!(link_similarity_hundredths(0.625), None);
    assert_eq!(link_similarity_hundredths(0.49), None);
    assert_eq!(link_similarity_hundredths(f32::NAN), None);
    close(fx);
}

/// The canonical job asset of one media key by the ordered query that the
/// forward lookup replaced.
fn ordered_current_asset(store: &MatchStore, media_key: &str) -> Option<JobAsset> {
    let mut batch = LookupBatch::default();
    let name = batch.bind(media_key);
    batch.rows(format!("SELECT * OMIT id FROM {JOB_ASSET_TABLE} WITH INDEX match_job_asset_media WHERE media_key = ${name} ORDER BY {CANONICAL_JOB_ASSET_TIE_BREAK} LIMIT 1;"));
    let results = store.run_lookup_batch_unlocked(batch).unwrap();
    decode_rows::<JobAsset>(&results[0])
        .unwrap()
        .into_iter()
        .next()
}

/// Write job-asset rows of one media key with chosen `updated_at` and
/// `asset_id` values, cloned from a real enqueued row.
fn write_asset_rows(store: &MatchStore, template: &JobAsset, rows: &[(&str, String)]) {
    let rows = rows
        .iter()
        .map(|(updated_at, asset_id)| {
            let mut asset = template.clone();
            asset.updated_at = (*updated_at).to_string();
            asset.asset_id = asset_id.clone();
            (asset_id.clone(), serde_json::to_value(&asset).unwrap())
        })
        .collect::<Vec<_>>();
    let upserts = rows
        .iter()
        .map(|(id, value)| (JOB_ASSET_TABLE, id.as_str(), value.clone()))
        .collect::<Vec<_>>();
    let _guard = store.mutation_write_guard("fixture job assets").unwrap();
    store
        .transactional_upserts_deletes_unlocked(&upserts, &[])
        .unwrap();
}

/// WP-089: the forward current-source lookup picks exactly the row the
/// ordered query picks: newest `updated_at`, then the smallest `asset_id`,
/// also when a key holds more rows than the forward read takes.
#[test]
fn wp089_forward_current_source_lookup_equals_the_ordered_query() {
    let fx = fixture("current-source");
    let template = fx
        .store
        .enqueue_asset(&fx.job.job_id, "media/history.jpg", "sha256:history")
        .unwrap();
    let tie = fx
        .store
        .enqueue_asset(&fx.job.job_id, "media/tie.jpg", "sha256:tie")
        .unwrap();
    let crowded = fx
        .store
        .enqueue_asset(&fx.job.job_id, "media/crowded.jpg", "sha256:crowded")
        .unwrap();
    write_asset_rows(
        &fx.store,
        &template,
        &[
            ("2030-01-01T10:00:00.000Z", "job-asset-b".into()),
            ("2030-01-01T12:00:00.000Z", "job-asset-c".into()),
            ("2030-01-01T11:00:00.000Z", "job-asset-a".into()),
        ],
    );
    write_asset_rows(
        &fx.store,
        &tie,
        &[
            ("2027-01-01T00:00:00.000Z", "job-asset-tie-z".into()),
            ("2027-01-01T00:00:00.000Z", "job-asset-tie-B".into()),
            ("2027-01-01T00:00:00.000Z", "job-asset-tie-a".into()),
        ],
    );
    let many = (0..SOURCE_ROW_LIMIT + 8)
        .map(|index| {
            (
                format!("2026-10-{:02}T08:00:00.000Z", 1 + index % 28),
                index,
            )
        })
        .collect::<Vec<_>>();
    let many_rows = many
        .iter()
        .map(|(updated_at, index)| (updated_at.as_str(), format!("job-asset-crowded-{index:03}")))
        .collect::<Vec<_>>();
    write_asset_rows(&fx.store, &crowded, &many_rows);
    let keys = vec![
        template.media_key.clone(),
        tie.media_key.clone(),
        crowded.media_key.clone(),
        "media/missing.jpg".to_string(),
    ];
    let current = {
        let _guard = fx.store.database_read_guard("test").unwrap();
        fx.store.current_job_assets_unlocked(&keys).unwrap()
    };
    for key in &keys {
        let ordered = {
            let _guard = fx.store.database_read_guard("test").unwrap();
            ordered_current_asset(&fx.store, key)
        };
        assert_eq!(
            current.get(key).map(|asset| asset.asset_id.clone()),
            ordered.map(|asset| asset.asset_id),
            "{key}"
        );
    }
    // Spot checks independent of the database ordering.
    assert_eq!(current[&template.media_key].asset_id, "job-asset-c");
    assert!(!current.contains_key("media/missing.jpg"));
    close(fx);
}
