//! Read-only projections over unnamed face groups: bounded pages for
//! Match -> Unidentified, the naming hint, redacted status, and the
//! counts-only calibration dry run (WP-089).
use super::*;

const GROUP_LIST_LIMIT: usize = 64;
const GROUP_MEMBER_LIMIT: usize = 256;
const UNGROUPED_LIMIT: usize = 256;
const SIMILAR_GROUP_LIMIT: usize = 16;
/// One batch correction request carries at most this many faces.
pub const GROUP_SELECTION_LIMIT: usize = 1024;
const LIKELY_PERSON_CANDIDATES: usize = 16;
/// At most this many likely People are listed first in the naming list.
pub const LIKELY_PERSON_LIMIT: usize = 5;
const DRY_RUN_MAX_LANES: usize = 6;
const DRY_RUN_MAX_SEEDS: usize = 1_000_000;
/// How often one dry-run read is repeated when foreground work held the
/// database lane for the whole unit, before the dry run gives up.
const DRY_RUN_YIELD_LIMIT: u32 = 120;
const VIDEO_FACE_PREFIX: &str = "video-face-";
/// Hard bound of stored observations per track, as in the track snapshot.
const TRACK_FACE_LIMIT: usize = 2048;
/// Candidates resolved per round of a selection.
const SELECTION_CHUNK: usize = 64;
/// Deferral rows read per round of the ungrouped-media page, and the most
/// rounds one page may take. A page that runs out of rounds is returned
/// short, with its continuation.
const UNGROUPED_SCAN_ROWS: usize = 256;
const UNGROUPED_SCAN_ROUNDS: usize = 8;

/// The exact video frame a video face was observed on.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct FaceCropVideoFrame {
    pub pts: i64,
    pub numerator: u32,
    pub denominator: u32,
    pub stream_index: u32,
}

/// What the thumbnail engine needs to cut one face crop off the render
/// thread. A video face is cut from `video_frame`; without it the view shows
/// a placeholder.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct FaceCropRef {
    pub face_id: String,
    pub media_key: String,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_frame: Option<FaceCropVideoFrame>,
    pub bounds_normalized: Vec<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exif_orientation: Option<u8>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct UnnamedGroupRow {
    pub cluster_id: String,
    pub face_count: u64,
    pub media_count: u64,
    pub family_count: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<FaceCropRef>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct UnnamedGroupsPage {
    pub total_groups: u64,
    pub total_grouped_faces: u64,
    pub offset: usize,
    pub limit: usize,
    pub preset: String,
    pub policy_version: String,
    pub pending: bool,
    /// False while no recognition model is active. A requested pass then
    /// waits; it is not running.
    pub model_ready: bool,
    pub rows: Vec<UnnamedGroupRow>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct UnnamedGroupMemberRow {
    pub face_id: String,
    pub face_revision: u64,
    pub media_key: String,
    pub media_fingerprint: String,
    /// The video track of a video face. Naming takes a whole track, so the
    /// view selects and deselects the faces of one track together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_id: Option<String>,
    pub crop: FaceCropRef,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct UnnamedGroupDetail {
    pub cluster_id: String,
    pub face_count: u64,
    pub media_count: u64,
    pub family_count: u64,
    pub offset: usize,
    pub limit: usize,
    pub schema_generation: String,
    pub model_generation: String,
    pub identity_revision: u64,
    pub catalog_revision: u64,
    pub rows: Vec<UnnamedGroupMemberRow>,
    pub similar: Vec<UnnamedGroupRow>,
}

/// One page of media that hold a face grouping looked at and left
/// ungrouped. Pages follow each other by `after`: the first page starts
/// after the empty string, the next one after `next_after`.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct UngroupedMediaPage {
    pub after: String,
    pub limit: usize,
    pub has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_after: Option<String>,
    pub media_keys: Vec<String>,
}

/// Canonical member identity for building one batch correction request.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct GroupSelectionFace {
    pub face_id: String,
    pub face_revision: u64,
    pub media_key: String,
    pub media_fingerprint: String,
    /// The video track of a video face that naming takes as part of its
    /// track. A track may be applied over several operations.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_id: Option<String>,
}

/// A video track as naming sees it (decision D-089-7, option A). A video
/// face stands for its track: one confirmed naming takes every stored face
/// of a closed track, over as many operations as the track needs. The track
/// corrections need a track that is wholly unassigned or wholly assigned to
/// one Person, so a track is partly named only while such a naming is in
/// progress, or after one that was stopped or failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::match_store) struct VideoFaceTrack {
    /// Tracking has finished. An open track can still gain observations.
    pub closed: bool,
    /// Every stored face of the track, in FaceId order.
    pub face_ids: Vec<String>,
}

#[derive(Debug, Default)]
pub(in crate::match_store) struct VideoFaceTracks {
    /// Track of every listed video face whose observation still exists.
    pub track_of: HashMap<String, String>,
    pub tracks: HashMap<String, VideoFaceTrack>,
}

/// What a selection needs to know about one face.
struct SelectionFaceState {
    /// The Person the face is assigned to.
    person: Option<String>,
    disposed: bool,
    /// Absent when the face's analysis no longer exists.
    face: Option<GroupSelectionFace>,
    /// The unnamed group the face is a member of.
    group: Option<String>,
    /// The operator excluded the face from the target Person.
    rejected: bool,
}

/// Which faces one naming request may take.
#[derive(Clone, Copy, Debug)]
pub enum GroupSelectionScope<'a> {
    /// Every current member of the group except the faces the operator left
    /// out, weakest first.
    AllExcept(&'a BTreeSet<String>),
    /// Exactly these faces, in this order: the faces the operator previewed
    /// and confirmed that are still to be applied. A face that joined the
    /// group afterwards is never taken, and a face that grouping has
    /// meanwhile moved or released is still taken while it has no person:
    /// the confirmation was about the faces. The order is the order of the
    /// preview, in which the faces of a video track that the group lists
    /// come after the other faces of that track.
    Only(&'a [String]),
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct GroupSelection {
    pub cluster_id: String,
    /// Faces the scope admits, before the limit: the group's members minus
    /// the excluded ones, or the size of the previewed set.
    pub selectable_faces: u64,
    /// The group's face count when the selection was made. Absent for a
    /// confirmed set, which does not depend on the group still existing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_faces: Option<u64>,
    /// Candidates skipped because they left the group, are no longer
    /// unassigned, are excluded from the target Person, or belong to a video
    /// track that cannot be taken whole.
    pub skipped_stale: u64,
    pub skipped_face_ids: Vec<String>,
    /// Listed candidates that `faces` covers. With whole tracks `faces` also
    /// holds the stored faces of those tracks that were not listed.
    pub covered_faces: u64,
    /// Video tracks of which `faces` holds at least one face.
    pub video_tracks: u64,
    /// Video tracks of which `faces` holds only a part, because the limit
    /// was reached. The next selection continues them.
    pub partial_tracks: u64,
    /// Video tracks left out whole: still being tracked, or holding a face
    /// that has another Person or a disposition, that is excluded from the
    /// target Person, that belongs to another group, or that the operator
    /// left out.
    pub skipped_tracks: u64,
    pub faces: Vec<GroupSelectionFace>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct GroupNamingAutocomplete {
    /// Display order only: nothing here is preselected or written.
    pub likely: Vec<AutocompleteResult>,
    pub rows: Vec<AutocompleteResult>,
}

fn page_bounds(offset: usize, limit: usize, maximum: usize) -> Result<(), String> {
    if !(1..=maximum).contains(&limit) || offset > 10_000_000 {
        return Err(format!(
            "unnamed group page requires limit 1..{maximum} and offset at most 10000000"
        ));
    }
    Ok(())
}

/// The offset to read: the requested one, or the start of the last page
/// when the request lies past the end of `total` rows.
fn last_page_offset(offset: usize, limit: usize, total: u64) -> usize {
    let total = usize::try_from(total).unwrap_or(usize::MAX);
    if offset < total {
        offset
    } else {
        total.saturating_sub(1) / limit * limit
    }
}

fn histogram_bucket(value: u64) -> &'static str {
    match value {
        0..=2 => "under_3",
        3..=4 => "3_4",
        5..=9 => "5_9",
        10..=24 => "10_24",
        25..=99 => "25_99",
        _ => "100_plus",
    }
}

impl MatchStore {
    /// Face-crop references for stable face ids, in the requested order.
    fn face_crop_refs_unlocked(
        &self,
        face_ids: &[String],
    ) -> Result<HashMap<String, (FaceObservation, FaceCropRef)>, String> {
        let mut faces = Vec::new();
        for chunk in face_ids.chunks(LOOKUP_CHUNK_STATEMENTS) {
            let mut batch = LookupBatch::default();
            for face_id in chunk {
                batch.record(FACE_TABLE, face_id);
            }
            for row in self.run_lookup_batch_unlocked(batch)? {
                if let Some(face) = decode::<FaceObservation>(&row)? {
                    faces.push(face);
                }
            }
        }
        let media_keys = faces
            .iter()
            .map(|face| face.media_key.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let mut sources: HashMap<String, Option<String>> = HashMap::new();
        for chunk in media_keys.chunks(LOOKUP_CHUNK_STATEMENTS) {
            let mut batch = LookupBatch::default();
            for media_key in chunk {
                let name = batch.bind(media_key.as_str());
                batch.rows(format!("SELECT * OMIT id FROM {JOB_ASSET_TABLE} WITH INDEX match_job_asset_media WHERE media_key = ${name} ORDER BY updated_at DESC, asset_id ASC LIMIT 1;"));
            }
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (media_key, rows) in chunk.iter().zip(&results) {
                sources.insert(
                    media_key.clone(),
                    decode_rows::<JobAsset>(rows)?
                        .into_iter()
                        .next()
                        .and_then(|asset| asset.source_path),
                );
            }
        }
        // A video face is cut from the frame its observation names. A row
        // that fails validation or belongs to other media yields no frame.
        let video_faces = faces
            .iter()
            .filter_map(|face| {
                face.face_id
                    .strip_prefix("video-face-")
                    .map(|observation_id| (face, observation_id))
            })
            .collect::<Vec<_>>();
        let mut frames: HashMap<String, FaceCropVideoFrame> = HashMap::new();
        for chunk in video_faces.chunks(LOOKUP_CHUNK_STATEMENTS) {
            let mut batch = LookupBatch::default();
            for (_, observation_id) in chunk {
                batch.record(video::VIDEO_OBSERVATION_TABLE, observation_id);
            }
            for ((face, _), row) in chunk.iter().zip(&self.run_lookup_batch_unlocked(batch)?) {
                let Some(stored) = decode::<StoredVideoObservation>(row)? else {
                    continue;
                };
                if stored.face_id != face.face_id
                    || stored.media_key != face.media_key
                    || stored.media_fingerprint != face.media_fingerprint
                {
                    continue;
                }
                if let Ok(observation) = stored.observation() {
                    frames.insert(
                        face.face_id.clone(),
                        FaceCropVideoFrame {
                            pts: observation.time.pts,
                            numerator: observation.time.numerator,
                            denominator: observation.time.denominator,
                            stream_index: observation.stream_index,
                        },
                    );
                }
            }
        }
        Ok(faces
            .into_iter()
            .map(|face| {
                let crop = FaceCropRef {
                    face_id: face.face_id.clone(),
                    media_key: face.media_key.clone(),
                    kind: if face.face_id.starts_with("video-face-") {
                        "video"
                    } else {
                        "image"
                    },
                    source_path: sources.get(&face.media_key).cloned().flatten(),
                    video_frame: frames.get(&face.face_id).copied(),
                    bounds_normalized: face.bounds_normalized.clone(),
                    source_width: face.source_width,
                    source_height: face.source_height,
                    exif_orientation: face.exif_orientation,
                };
                (face.face_id.clone(), (face, crop))
            })
            .collect())
    }

    fn unnamed_group_rows_unlocked(
        &self,
        clusters: Vec<MachineCluster>,
    ) -> Result<Vec<UnnamedGroupRow>, String> {
        let covers = clusters
            .iter()
            .map(|cluster| cluster.cover_face_id.clone())
            .collect::<Vec<_>>();
        let mut crops = self.face_crop_refs_unlocked(&covers)?;
        Ok(clusters
            .into_iter()
            .map(|cluster| UnnamedGroupRow {
                cover: crops.remove(&cluster.cover_face_id).map(|(_, crop)| crop),
                cluster_id: cluster.cluster_id,
                face_count: cluster.face_count,
                media_count: cluster.media_count,
                family_count: cluster.family_count,
            })
            .collect())
    }

    /// Unnamed groups, largest first.
    pub fn unnamed_groups_page(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<UnnamedGroupsPage, String> {
        page_bounds(offset, limit, GROUP_LIST_LIMIT)?;
        let _guard = self.database_read_guard("Match unnamed groups lock is poisoned")?;
        let state = self.grouping_state_unlocked()?;
        let model_ready = self.active_model_generation_unlocked()?.is_some();
        // The totals are the counts every writer keeps in the state row, so
        // no table is counted. An offset past the end shows the last page
        // instead of an empty one with an impossible range.
        let offset = last_page_offset(offset, limit, state.groups);
        let db = self.database();
        let rows: Vec<Value> = surreal_store::run(async move {
            let mut response = db
                .query(format!(
                    "SELECT * OMIT id FROM {MACHINE_CLUSTER_TABLE} ORDER BY face_count DESC, cluster_id ASC LIMIT {limit} START {offset};"
                ))
                .await
                .map_err(|error| format!("query Match unnamed groups: {error}"))?;
            response
                .take(0)
                .map_err(|error| format!("decode Match unnamed groups: {error}"))
        })?;
        let clusters = rows
            .iter()
            .map(|row| decode::<MachineCluster>(row)?.ok_or("empty unnamed group row".to_string()))
            .collect::<Result<Vec<_>, String>>()?;
        Ok(UnnamedGroupsPage {
            total_groups: state.groups,
            total_grouped_faces: state.grouped_faces,
            offset,
            limit,
            preset: state.preset.clone(),
            policy_version: state.policy_version.clone(),
            pending: state.pending(),
            model_ready,
            rows: self.unnamed_group_rows_unlocked(clusters)?,
        })
    }

    fn unnamed_group_members_unlocked(
        &self,
        cluster_id: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<MachineClusterMember>, String> {
        let db = self.database();
        let key = cluster_id.to_string();
        let rows: Vec<Value> = surreal_store::run(async move {
            let mut response = db
                .query(format!(
                    "SELECT * OMIT id FROM {MACHINE_CLUSTER_MEMBER_TABLE} WITH INDEX match_machine_cluster_member_weakest WHERE cluster_id = $cluster ORDER BY similarity ASC, face_id ASC LIMIT {limit} START {offset};"
                ))
                .bind(("cluster", key))
                .await
                .map_err(|error| format!("query Match unnamed group members: {error}"))?;
            response
                .take(0)
                .map_err(|error| format!("decode Match unnamed group members: {error}"))
        })?;
        rows.iter()
            .map(|row| {
                decode::<MachineClusterMember>(row)?.ok_or("empty unnamed group member".to_string())
            })
            .collect()
    }

    /// One group: members weakest match first, plus the groups recorded as
    /// similar. Similarity values never leave the store.
    pub fn unnamed_group_detail(
        &self,
        cluster_id: &str,
        offset: usize,
        limit: usize,
    ) -> Result<UnnamedGroupDetail, String> {
        validate_text("unnamed group id", cluster_id)?;
        page_bounds(offset, limit, GROUP_MEMBER_LIMIT)?;
        let _guard = self.database_read_guard("Match unnamed group lock is poisoned")?;
        let cluster: MachineCluster =
            self.require_unlocked(MACHINE_CLUSTER_TABLE, cluster_id, "unnamed group")?;
        let execution = self.execution_state_unlocked()?;
        let offset = last_page_offset(offset, limit, cluster.face_count);
        let members = self.unnamed_group_members_unlocked(cluster_id, offset, limit)?;
        let ids = members
            .iter()
            .map(|member| member.face_id.clone())
            .collect::<Vec<_>>();
        let mut crops = self.face_crop_refs_unlocked(&ids)?;
        let mut tracks = self
            .video_face_tracks_unlocked(ids.iter().map(String::as_str))?
            .track_of;
        let rows = ids
            .iter()
            .filter_map(|face_id| crops.remove(face_id))
            .map(|(face, crop)| UnnamedGroupMemberRow {
                track_id: tracks.remove(&face.face_id),
                face_id: face.face_id,
                face_revision: face.face_revision,
                media_key: face.media_key,
                media_fingerprint: face.media_fingerprint,
                crop,
            })
            .collect();
        let db = self.database();
        let key = cluster_id.to_string();
        let (low, high): (Vec<Value>, Vec<Value>) = surreal_store::run(async move {
            let mut response = db
                .query(format!(
                    "SELECT VALUE cluster_high FROM {MACHINE_CLUSTER_LINK_TABLE} WITH INDEX match_machine_cluster_link_low WHERE cluster_low = $cluster LIMIT {SIMILAR_GROUP_LIMIT}; SELECT VALUE cluster_low FROM {MACHINE_CLUSTER_LINK_TABLE} WITH INDEX match_machine_cluster_link_high WHERE cluster_high = $cluster LIMIT {SIMILAR_GROUP_LIMIT};"
                ))
                .bind(("cluster", key))
                .await
                .map_err(|error| format!("query Match similar groups: {error}"))?;
            Ok((
                response
                    .take(0)
                    .map_err(|error| format!("decode Match similar groups: {error}"))?,
                response
                    .take(1)
                    .map_err(|error| format!("decode Match similar groups: {error}"))?,
            ))
        })?;
        let similar_ids = low
            .iter()
            .chain(high.iter())
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .take(SIMILAR_GROUP_LIMIT)
            .collect::<Vec<_>>();
        let mut batch = LookupBatch::default();
        for id in &similar_ids {
            batch.record(MACHINE_CLUSTER_TABLE, id);
        }
        let mut similar = Vec::new();
        for row in self.run_lookup_batch_unlocked(batch)? {
            if let Some(cluster) = decode::<MachineCluster>(&row)? {
                similar.push(cluster);
            }
        }
        similar.sort_by(|left, right| {
            right
                .face_count
                .cmp(&left.face_count)
                .then_with(|| left.cluster_id.cmp(&right.cluster_id))
        });
        Ok(UnnamedGroupDetail {
            cluster_id: cluster.cluster_id,
            face_count: cluster.face_count,
            media_count: cluster.media_count,
            family_count: cluster.family_count,
            offset,
            limit,
            schema_generation: MATCH_SCHEMA_GENERATION.to_string(),
            model_generation: cluster.model_generation,
            identity_revision: execution.identity_revision,
            catalog_revision: execution.catalog_revision,
            rows,
            similar: self.unnamed_group_rows_unlocked(similar)?,
        })
    }

    /// Media that hold at least one face grouping looked at and left
    /// ungrouped because it is too sparse or ambiguous, in media-key order.
    /// The page reads the deferral records through their listing index: it
    /// never scans the face table, and a face that is ignored, named, not
    /// eligible, or a stored video observation that is not an exemplar has
    /// no listing key and is not shown. A face that no pass has reached yet
    /// appears once a pass has looked at it.
    pub fn ungrouped_media_page(
        &self,
        after: &str,
        limit: usize,
    ) -> Result<UngroupedMediaPage, String> {
        page_bounds(0, limit, UNGROUPED_LIMIT)?;
        if after.len() > 4096 || after.chars().any(char::is_control) {
            return Err("ungrouped media continuation is not a media key".to_string());
        }
        let _guard = self.database_read_guard("Match ungrouped media lock is poisoned")?;
        let mut media_keys: Vec<String> = Vec::new();
        let mut cursor = after.to_string();
        let mut has_more = false;
        for round in 1..=UNGROUPED_SCAN_ROUNDS {
            let mut batch = LookupBatch::default();
            let name = batch.bind(cursor.as_str());
            batch.rows(format!("SELECT VALUE listed_media_key FROM {GROUPING_DEFERRED_TABLE} WITH INDEX match_grouping_deferred_listed WHERE listed_media_key > ${name} ORDER BY listed_media_key ASC LIMIT {UNGROUPED_SCAN_ROWS};"));
            let rows = self.run_lookup_batch_unlocked(batch)?;
            let rows = rows[0]
                .as_array()
                .ok_or("Match ungrouped media lookup did not return rows")?;
            let mut full = false;
            for media_key in rows.iter().filter_map(Value::as_str) {
                if media_keys.last().map(String::as_str) == Some(media_key) {
                    continue;
                }
                if media_keys.len() == limit {
                    full = true;
                    break;
                }
                media_keys.push(media_key.to_string());
            }
            if full {
                has_more = true;
                break;
            }
            if rows.len() < UNGROUPED_SCAN_ROWS {
                break;
            }
            // Every row read is consumed. The further faces of the last
            // media are skipped by starting the next round after its key.
            match rows.last().and_then(Value::as_str) {
                Some(last) => cursor = last.to_string(),
                None => break,
            }
            // Out of rounds with rows left: the page is short and continues.
            has_more = round == UNGROUPED_SCAN_ROUNDS;
        }
        let next_after = has_more.then(|| media_keys.last().cloned()).flatten();
        Ok(UngroupedMediaPage {
            after: after.to_string(),
            limit,
            has_more: has_more && next_after.is_some(),
            next_after,
            media_keys,
        })
    }

    /// The whole track behind each listed video face, in two round trips per
    /// chunk. Faces that are not video faces are ignored.
    pub(in crate::match_store) fn video_face_tracks_unlocked<'a>(
        &self,
        face_ids: impl IntoIterator<Item = &'a str>,
    ) -> Result<VideoFaceTracks, String> {
        let observation_ids = face_ids
            .into_iter()
            .filter_map(|face_id| face_id.strip_prefix(VIDEO_FACE_PREFIX))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let mut out = VideoFaceTracks::default();
        for chunk in observation_ids.chunks(LOOKUP_CHUNK_STATEMENTS) {
            let mut batch = LookupBatch::default();
            for observation_id in chunk {
                batch.record(video::VIDEO_OBSERVATION_TABLE, observation_id);
            }
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (observation_id, row) in chunk.iter().zip(&results) {
                let Some(stored) = decode::<StoredVideoObservation>(row)? else {
                    continue;
                };
                let face_id = format!("{VIDEO_FACE_PREFIX}{observation_id}");
                // A row that names another face is not this face's track.
                if stored.face_id == face_id {
                    out.track_of.insert(face_id, stored.track_id);
                }
            }
        }
        let track_ids = out
            .track_of
            .values()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        #[derive(Deserialize)]
        struct TrackFace {
            face_id: String,
            closed: bool,
        }
        for chunk in track_ids.chunks(LOOKUP_CHUNK_STATEMENTS) {
            let mut batch = LookupBatch::default();
            for track_id in chunk {
                let name = batch.bind(track_id.as_str());
                batch.rows(format!(
                    "SELECT face_id, closed FROM {} WITH INDEX match_video_observation_track WHERE track_id = ${name} LIMIT {};",
                    video::VIDEO_OBSERVATION_TABLE,
                    TRACK_FACE_LIMIT + 1
                ));
            }
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (track_id, rows) in chunk.iter().zip(&results) {
                let rows = decode_rows::<TrackFace>(rows)?;
                if rows.len() > TRACK_FACE_LIMIT {
                    return Err("video track exceeds the hard observation bound".to_string());
                }
                let closed = rows.iter().any(|row| row.closed);
                let mut face_ids = rows.into_iter().map(|row| row.face_id).collect::<Vec<_>>();
                face_ids.sort();
                face_ids.dedup();
                out.tracks
                    .insert(track_id.clone(), VideoFaceTrack { closed, face_ids });
            }
        }
        Ok(out)
    }

    /// The Person of every listed face that has one, read in bounded batches.
    pub(in crate::match_store) fn assigned_people_unlocked(
        &self,
        face_ids: &[String],
    ) -> Result<HashMap<String, String>, String> {
        let mut people = HashMap::new();
        for chunk in face_ids.chunks(LOOKUP_CHUNK_STATEMENTS) {
            let mut batch = LookupBatch::default();
            for face_id in chunk {
                batch.record(ASSIGNMENT_TABLE, face_id);
            }
            for (face_id, row) in chunk.iter().zip(&self.run_lookup_batch_unlocked(batch)?) {
                if let Some(assignment) = decode::<Assignment>(row)? {
                    people.insert(face_id.clone(), assignment.person_id);
                }
            }
        }
        Ok(people)
    }

    /// Person, disposition, analysis, group and target exclusion of every
    /// listed face, read in bounded batches.
    fn selection_face_states_unlocked(
        &self,
        face_ids: &[String],
        target_person_id: Option<&str>,
    ) -> Result<HashMap<String, SelectionFaceState>, String> {
        let mut states = HashMap::with_capacity(face_ids.len());
        for part in face_ids.chunks(LOOKUP_CHUNK_STATEMENTS / 5) {
            let mut batch = LookupBatch::default();
            for face_id in part {
                batch.record(ASSIGNMENT_TABLE, face_id);
                batch.record(FACE_DISPOSITION_TABLE, face_id);
                batch.record(FACE_TABLE, face_id);
                batch.record(MACHINE_CLUSTER_MEMBER_TABLE, face_id);
                let face = batch.bind(face_id.as_str());
                let person = batch.bind(target_person_id.unwrap_or_default());
                batch.rows(format!("SELECT VALUE face_id FROM {CONSTRAINT_TABLE} WITH INDEX match_constraint_face_person WHERE face_id = ${face} AND person_id = ${person} LIMIT 1;"));
            }
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (index, face_id) in part.iter().enumerate() {
                let base = index * 5;
                states.insert(
                    face_id.clone(),
                    SelectionFaceState {
                        person: decode::<Assignment>(&results[base])?
                            .map(|assignment| assignment.person_id),
                        disposed: !results[base + 1].is_null(),
                        face: decode::<FaceObservation>(&results[base + 2])?.map(|face| {
                            GroupSelectionFace {
                                face_id: face.face_id,
                                face_revision: face.face_revision,
                                media_key: face.media_key,
                                media_fingerprint: face.media_fingerprint,
                                track_id: None,
                            }
                        }),
                        group: decode::<MachineClusterMember>(&results[base + 3])?
                            .map(|member| member.cluster_id),
                        rejected: target_person_id.is_some() && has_rows(&results[base + 4]),
                    },
                );
            }
        }
        Ok(states)
    }

    /// The next faces of one group that a request may take, at most `limit`,
    /// in the order in which they are to be applied.
    ///
    /// A candidate that left the group, or whose identity state changed
    /// since the last prune pass, is skipped and reported, so one stale row
    /// cannot block the rest. Members are read on, page by page, until the
    /// limit is met or the group ends, so skipped members at the front never
    /// hide the faces behind them; at most `GROUP_SELECTION_LIMIT` members
    /// beyond the excluded ones are read.
    ///
    /// With `whole_tracks`, which naming uses, a video face stands for its
    /// track (decision D-089-7, option A). Selecting from the group takes
    /// every stored face of a closed track that has no Person yet, also the
    /// faces the group does not list. Faces of the track that already have
    /// the target Person are the work of an earlier step and are passed
    /// over. The faces the group lists come last, so a naming that stops
    /// half-way through a track leaves the track listed in its group and the
    /// next selection continues it. A track that does not fit the limit is
    /// taken as far as the limit goes (`partial_tracks`). A track is left out
    /// whole while it is still being tracked, when one of its faces has
    /// another Person or a disposition, is excluded from the target Person,
    /// belongs to another group, or was left out by the operator.
    ///
    /// With `target_person_id`, a face the operator excluded from that
    /// Person is skipped instead of failing the request.
    pub fn unnamed_group_selection(
        &self,
        cluster_id: &str,
        scope: GroupSelectionScope<'_>,
        whole_tracks: bool,
        target_person_id: Option<&str>,
        limit: usize,
    ) -> Result<GroupSelection, String> {
        validate_text("unnamed group id", cluster_id)?;
        if let Some(person_id) = target_person_id {
            validate_text("PersonId", person_id)?;
        }
        let scope_len = match scope {
            GroupSelectionScope::AllExcept(set) => set.len(),
            GroupSelectionScope::Only(list) => list.len(),
        };
        if !(1..=GROUP_SELECTION_LIMIT).contains(&limit) || scope_len > GROUP_SELECTION_LIMIT {
            return Err(format!(
                "unnamed group selection requires limit 1..{GROUP_SELECTION_LIMIT} and at most {GROUP_SELECTION_LIMIT} listed faces"
            ));
        }
        let _guard = self.database_read_guard("Match unnamed group lock is poisoned")?;
        let (group_faces, selectable_faces) = match scope {
            GroupSelectionScope::AllExcept(excluded) => {
                let cluster: MachineCluster =
                    self.require_unlocked(MACHINE_CLUSTER_TABLE, cluster_id, "unnamed group")?;
                (
                    Some(cluster.face_count),
                    cluster.face_count.saturating_sub(excluded.len() as u64),
                )
            }
            GroupSelectionScope::Only(listed) => (None, listed.len() as u64),
        };
        let from_group = matches!(scope, GroupSelectionScope::AllExcept(_));
        let left_out = |face_id: &String| match scope {
            GroupSelectionScope::AllExcept(excluded) => excluded.contains(face_id),
            GroupSelectionScope::Only(_) => false,
        };
        let mut faces: Vec<GroupSelectionFace> = Vec::new();
        let mut skipped = BTreeSet::new();
        let mut covered_faces = 0_u64;
        let mut video_tracks = 0_u64;
        let mut partial_tracks = 0_u64;
        let mut skipped_tracks = 0_u64;
        // A track is decided once, with its first listed face.
        let mut decided: HashMap<String, bool> = HashMap::new();
        let mut members_read = 0_usize;
        let mut listed_read = 0_usize;
        'rounds: loop {
            let (chunk, last_round) = match scope {
                GroupSelectionScope::AllExcept(excluded) => {
                    if members_read >= GROUP_SELECTION_LIMIT + excluded.len() {
                        break;
                    }
                    let page = self.unnamed_group_members_unlocked(
                        cluster_id,
                        members_read,
                        SELECTION_CHUNK,
                    )?;
                    members_read += page.len();
                    let last_round = page.len() < SELECTION_CHUNK;
                    (
                        page.into_iter()
                            .map(|member| member.face_id)
                            .filter(|face_id| !excluded.contains(face_id))
                            .collect::<Vec<_>>(),
                        last_round,
                    )
                }
                GroupSelectionScope::Only(listed) => {
                    let chunk = listed
                        .iter()
                        .skip(listed_read)
                        .take(SELECTION_CHUNK)
                        .cloned()
                        .collect::<Vec<_>>();
                    listed_read += chunk.len();
                    (chunk, listed_read >= listed.len())
                }
            };
            let tracks = if whole_tracks {
                self.video_face_tracks_unlocked(chunk.iter().map(String::as_str))?
            } else {
                VideoFaceTracks::default()
            };
            let track_of = |face_id: &String| {
                tracks
                    .track_of
                    .get(face_id)
                    .and_then(|track_id| Some((track_id, tracks.tracks.get(track_id)?)))
            };
            // Every candidate is read, and for a selection from the group
            // every stored face of a candidate's track that is not decided.
            let mut wanted: Vec<String> = Vec::new();
            let mut seen: HashSet<&str> = HashSet::new();
            for face_id in &chunk {
                if seen.insert(face_id.as_str()) {
                    wanted.push(face_id.clone());
                }
                if !from_group {
                    continue;
                }
                if let Some((track_id, track)) = track_of(face_id) {
                    if track.closed && !decided.contains_key(track_id) {
                        for other in &track.face_ids {
                            if seen.insert(other.as_str()) {
                                wanted.push(other.clone());
                            }
                        }
                    }
                }
            }
            let states = self.selection_face_states_unlocked(&wanted, target_person_id)?;
            for face_id in &chunk {
                let video = whole_tracks && face_id.starts_with(VIDEO_FACE_PREFIX);
                let track = if video { track_of(face_id) } else { None };
                if video && track.is_none() {
                    // The observation is gone: the face has no track to name.
                    skipped.insert(face_id.clone());
                    continue;
                }
                if let Some((track_id, track)) = track {
                    if !track.closed {
                        if decided.insert(track_id.clone(), false).is_none() {
                            skipped_tracks += 1;
                        }
                        skipped.insert(face_id.clone());
                        continue;
                    }
                    if from_group {
                        match decided.get(track_id) {
                            Some(true) => continue,
                            Some(false) => {
                                skipped.insert(face_id.clone());
                                continue;
                            }
                            None => {}
                        }
                        // Faces of the track that are still to be named:
                        // the ones the group does not list, then the ones
                        // it lists.
                        let mut outside = Vec::new();
                        let mut listed = Vec::new();
                        let mut blocked = false;
                        for other in &track.face_ids {
                            let Some(state) = states.get(other) else {
                                blocked = true;
                                break;
                            };
                            if state.disposed
                                || state.rejected
                                || state.face.is_none()
                                || left_out(other)
                            {
                                blocked = true;
                                break;
                            }
                            match (state.person.as_deref(), target_person_id) {
                                // Named by an earlier step of this naming.
                                (Some(person), Some(target)) if person == target => continue,
                                (Some(_), _) => {
                                    blocked = true;
                                    break;
                                }
                                (None, _) => {}
                            }
                            match state.group.as_deref() {
                                Some(group) if group == cluster_id => listed.push(other),
                                Some(_) => {
                                    blocked = true;
                                    break;
                                }
                                None => outside.push(other),
                            }
                        }
                        if blocked {
                            decided.insert(track_id.clone(), false);
                            skipped_tracks += 1;
                            skipped.insert(face_id.clone());
                            continue;
                        }
                        decided.insert(track_id.clone(), true);
                        let room = limit - faces.len();
                        let wanted_faces = outside.len() + listed.len();
                        let listed_from = outside.len();
                        let mut taken = 0_usize;
                        for (index, other) in
                            outside.into_iter().chain(listed).take(room).enumerate()
                        {
                            if let Some(mut face) = states[other].face.clone() {
                                face.track_id = Some(track_id.clone());
                                faces.push(face);
                                taken += 1;
                                if index >= listed_from {
                                    covered_faces += 1;
                                }
                            }
                        }
                        if taken > 0 {
                            video_tracks += 1;
                        }
                        if taken < wanted_faces {
                            // This call's budget ends inside the track.
                            partial_tracks += 1;
                            break 'rounds;
                        }
                        continue;
                    }
                }
                // One face on its own: a photo face, a video face when only
                // the listed faces are taken, or one face of a confirmed set.
                let free = states.get(face_id).and_then(|state| {
                    (state.person.is_none() && !state.disposed && !state.rejected)
                        .then(|| state.face.clone())
                        .flatten()
                });
                let Some(mut face) = free else {
                    skipped.insert(face_id.clone());
                    continue;
                };
                if faces.len() == limit {
                    // This call's budget is used up. The rest stays listed.
                    break 'rounds;
                }
                face.track_id = track.map(|(track_id, _)| track_id.clone());
                covered_faces += 1;
                faces.push(face);
            }
            if last_round || faces.len() >= limit {
                break;
            }
        }
        if !from_group {
            video_tracks = faces
                .iter()
                .filter_map(|face| face.track_id.as_deref())
                .collect::<BTreeSet<_>>()
                .len() as u64;
        }
        let skipped_face_ids = skipped.into_iter().collect::<Vec<_>>();
        Ok(GroupSelection {
            cluster_id: cluster_id.to_string(),
            selectable_faces,
            group_faces,
            skipped_stale: skipped_face_ids.len() as u64,
            skipped_face_ids,
            covered_faces,
            video_tracks,
            partial_tracks,
            skipped_tracks,
            faces,
        })
    }

    /// Current revision of the Person a group is about to be assigned to.
    pub fn unnamed_group_target_revision(&self, person_id: &str) -> Result<u64, String> {
        Ok(self
            .require::<Person>(PERSON_TABLE, person_id, "Person")?
            .revision)
    }

    /// People whose operator-confirmed faces sit at or above the group's
    /// link similarity to one of its exemplars, closest first. Display
    /// order only: no score leaves the store and nothing is written.
    pub fn unnamed_group_likely_person_ids(&self, cluster_id: &str) -> Result<Vec<String>, String> {
        validate_text("unnamed group id", cluster_id)?;
        let (cluster, vectors) = {
            let _guard = self.database_read_guard("Match unnamed group lock is poisoned")?;
            let cluster: MachineCluster =
                self.require_unlocked(MACHINE_CLUSTER_TABLE, cluster_id, "unnamed group")?;
            if self.active_model_generation_unlocked()?.as_deref()
                != Some(cluster.model_generation.as_str())
            {
                return Ok(Vec::new());
            }
            let mut batch = LookupBatch::default();
            for face_id in &cluster.exemplar_face_ids {
                batch.record(
                    EMBEDDING_TABLE,
                    &embedding_id(face_id, &cluster.model_generation),
                );
            }
            let mut vectors = Vec::new();
            for row in self.run_lookup_batch_unlocked(batch)? {
                if let Some(embedding) = decode::<FaceEmbedding>(&row)? {
                    if embedding.active && validate_vector(&embedding.vector).is_ok() {
                        vectors.push(embedding.vector);
                    }
                }
            }
            (cluster, vectors)
        };
        let policy = GroupingPolicy::for_preset(GroupingPreset::parse(&cluster.preset)?);
        let mut best: HashMap<String, f32> = HashMap::new();
        for vector in vectors.iter().take(policy.exemplars_per_group) {
            let _guard = self.database_read_guard("Match unnamed group lock is poisoned")?;
            let neighbours = self.grouping_neighbours_unlocked(
                vector,
                &cluster.model_generation,
                policy.candidate_k(),
            )?;
            let near = neighbours
                .into_iter()
                .filter(|(_, score)| *score >= policy.link_similarity)
                .map(|(embedding, score)| (embedding.face_id, score))
                .collect::<Vec<_>>();
            for chunk in near.chunks(LOOKUP_CHUNK_STATEMENTS) {
                let mut batch = LookupBatch::default();
                for (face_id, _) in chunk {
                    batch.record(ASSIGNMENT_TABLE, face_id);
                }
                let results = self.run_lookup_batch_unlocked(batch)?;
                for ((_, score), row) in chunk.iter().zip(&results) {
                    let Some(assignment) = decode::<Assignment>(row)? else {
                        continue;
                    };
                    // Only explicit operator truth may order the list.
                    if assignment.state != AssignmentState::OperatorConfirmed.as_str() {
                        continue;
                    }
                    let entry = best.entry(assignment.person_id).or_insert(*score);
                    *entry = entry.max(*score);
                }
            }
        }
        let mut ranked = best.into_iter().collect::<Vec<_>>();
        ranked.sort_by(|left, right| {
            right
                .1
                .total_cmp(&left.1)
                .then_with(|| left.0.cmp(&right.0))
        });
        Ok(ranked
            .into_iter()
            .take(LIKELY_PERSON_CANDIDATES)
            .map(|(person_id, _)| person_id)
            .collect())
    }

    /// The existing Person autocomplete with up to five likely People listed
    /// first. A likely Person is listed only when the autocomplete's own
    /// filter admits it for the typed text under the same catalog fence.
    pub fn group_naming_autocomplete(
        &self,
        likely_person_ids: &[String],
        query: &str,
        expected_catalog_revision: u64,
        limit: usize,
    ) -> Result<GroupNamingAutocomplete, String> {
        let rows = match self.autocomplete(query, expected_catalog_revision, limit) {
            Err(error) if error == "stale autocomplete catalog revision" => {
                self.refresh_autocomplete()?;
                self.autocomplete(query, expected_catalog_revision, limit)?
            }
            other => other?,
        };
        let needle = query.trim().to_lowercase();
        let caches = self
            .caches
            .read()
            .map_err(|_| "Match autocomplete cache is poisoned".to_string())?;
        let mut likely = Vec::new();
        for person_id in likely_person_ids.iter().take(LIKELY_PERSON_CANDIDATES) {
            if likely.len() == LIKELY_PERSON_LIMIT {
                break;
            }
            if let Some(entry) = caches
                .autocomplete
                .entries
                .iter()
                .find(|entry| entry.person_id == *person_id)
            {
                if needle.is_empty() || entry.search.contains(&needle) {
                    likely.push(AutocompleteResult {
                        person_id: entry.person_id.clone(),
                        display_name: entry.display_name.clone(),
                        catalog_revision: caches.autocomplete.catalog_revision,
                    });
                }
            }
        }
        let rows = rows
            .into_iter()
            .filter(|row| !likely.iter().any(|hit| hit.person_id == row.person_id))
            .collect();
        Ok(GroupNamingAutocomplete { likely, rows })
    }

    /// One read of the dry run inside a bounded background database unit,
    /// so a long dry run yields to foreground work instead of starving the
    /// index and grouping workers, and never carries one read past the unit
    /// deadline. A read that never got the database lane, or that needs
    /// another unit to read further video tracks, is repeated.
    fn dry_run_unit<T>(
        &self,
        mut read: impl FnMut(&Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut yields = 0_u32;
        loop {
            let attempt = {
                let _unit = self.begin_database_unit()?;
                read(self)
            };
            match attempt {
                Err(error) if error == TRACK_WARMUP => {}
                Err(error)
                    if error.contains("safe_unit_timeout")
                        && !error.contains("commit_outcome_unknown")
                        && yields < DRY_RUN_YIELD_LIMIT =>
                {
                    yields += 1;
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                other => return other,
            }
        }
    }

    /// Redacted grouping state for `match_status`: counts, progress, policy
    /// and the index check. No name, media key, crop, vector or similarity.
    pub(in crate::match_store) fn grouping_status(&self) -> Result<Value, String> {
        let _guard = self.database_read_guard("Match grouping status lock is poisoned")?;
        let state = self.grouping_state_unlocked()?;
        let active = self.active_model_generation_unlocked()?;
        let bound = active.as_deref() == Some(state.model_generation.as_str());
        Ok(json!({
            "policy_version": state.policy_version,
            "preset": state.preset,
            "model_ready": active.is_some(),
            "bound_to_active_model_generation": bound,
            "phase": state.phase,
            "pending": state.pending(),
            "requested_epoch": state.requested_epoch,
            "pass_epoch": state.pass_epoch,
            "passes_completed": state.passes_completed,
            "counts": state.counts_json(),
            "progress": {
                "scanned_rows": state.pass_scanned,
                "rows_scanned_by_previous_pass": state.pass_total,
            },
            "current_pass": {
                "seeds": state.pass_seeds,
                "joined": state.pass_joined,
                "created_groups": state.pass_created,
                "deferred": state.pass_deferred,
                "ambiguous": state.pass_ambiguous,
                "ineligible": state.pass_ineligible,
                "pruned": state.pass_pruned,
            },
            "index_probe": {
                "state": state.probe_state,
                "queries": state.probe_queries,
                "expected_neighbours": state.probe_expected,
                "omitted_neighbours": state.probe_omitted,
                "omitted_by_filtered_query": state.probe_filtered_omitted,
                "plan_uses_hnsw": state.probe_plan_uses_hnsw,
                "checked_at": state.probe_checked_at,
            },
        }))
    }

    /// The redacted grouping block of `match_status`, on its own. A live
    /// GUI serves it in the `open_groups` receipt, because `match_status`
    /// cannot open a store the GUI owns.
    pub fn unnamed_grouping_status(&self) -> Result<Value, String> {
        self.grouping_status()
    }

    /// Read-only calibration dry run. Groups the indexed library in memory
    /// at each link similarity and reports counts only. Nothing is written.
    ///
    /// It can take minutes on a large library, so it can be stopped: it ends
    /// with `grouping_dry_run_stopped` when `cancelled` is set, which a
    /// shutdown or a workspace switch does, and when the operator pauses
    /// Match while it runs. A dry run started while Match is already paused
    /// runs to its end.
    pub fn grouping_dry_run(
        &self,
        link_similarities: &[f32],
        max_seeds: usize,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> Result<Value, String> {
        if link_similarities.is_empty()
            || link_similarities.len() > DRY_RUN_MAX_LANES
            || link_similarities
                .iter()
                .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
            || !(1..=DRY_RUN_MAX_SEEDS).contains(&max_seeds)
        {
            return Err(format!(
                "grouping dry run requires 1..{DRY_RUN_MAX_LANES} link similarities in 0..1 and a seed limit of 1..{DRY_RUN_MAX_SEEDS}"
            ));
        }
        let (generation, preset) = {
            let _guard = self.database_read_guard("Match grouping dry run lock is poisoned")?;
            (
                self.active_model_generation_unlocked()?
                    .ok_or("grouping dry run requires an active validated model generation")?,
                GroupingPreset::parse(&self.grouping_state_unlocked()?.preset)?,
            )
        };
        let base = GroupingPolicy::for_preset(preset);
        let mut lanes = link_similarities
            .iter()
            .map(|similarity| DryLane {
                policy: GroupingPolicy {
                    link_similarity: *similarity,
                    ..base.clone()
                },
                groups: BTreeMap::new(),
                membership: HashMap::new(),
                content: HashMap::new(),
                deferred: 0,
                ambiguous: 0,
            })
            .collect::<Vec<_>>();
        let floor = link_similarities
            .iter()
            .copied()
            .fold(f32::INFINITY, f32::min);
        let mut ineligible: BTreeMap<&'static str, u64> = BTreeMap::new();
        let mut scanned = 0_u64;
        let mut seeds = 0_usize;
        let mut eligible = 0_u64;
        let mut cursor = String::new();
        let mut truncated = false;
        let mut tracks = TrackSceneCache::default();
        let started_paused = self.desired_mode()? == DesiredMode::OperatorPaused;
        let stopped = |store: &Self| -> Result<bool, String> {
            Ok(cancelled.load(std::sync::atomic::Ordering::Acquire)
                || (!started_paused && store.desired_mode()? == DesiredMode::OperatorPaused))
        };
        'scan: loop {
            // Once per scan page: at most 128 seeds between two checks.
            if stopped(self)? {
                return Err("grouping_dry_run_stopped".to_string());
            }
            let (page, _, last) = self.dry_run_unit(|store| {
                let _guard =
                    store.database_read_guard("Match grouping dry run lock is poisoned")?;
                store.grouping_scan_page_unlocked(&cursor, &generation)
            })?;
            let Some(last) = last else {
                break;
            };
            for (face_id, _) in page {
                if seeds == max_seeds {
                    truncated = true;
                    break 'scan;
                }
                scanned += 1;
                // One seed may need more video tracks than one unit may read;
                // the cache keeps what was read, so each repeat gets further.
                let material = self.dry_run_unit(|store| {
                    let _guard =
                        store.database_read_guard("Match grouping dry run lock is poisoned")?;
                    tracks.budget = TRACK_LOADS_PER_UNIT;
                    store.grouping_seed_material_unlocked(
                        &face_id,
                        &generation,
                        &base,
                        floor,
                        &mut tracks,
                    )
                })?;
                tracks.seed_finished();
                let (seed, neighbours) = match material {
                    Ok(material) => material,
                    Err(reason) => {
                        *ineligible.entry(reason).or_default() += 1;
                        continue;
                    }
                };
                seeds += 1;
                eligible += 1;
                for lane in &mut lanes {
                    lane.observe(&seed, &neighbours, &generation)?;
                }
            }
            cursor = last;
        }
        let probe = self.dry_run_unit(|store| {
            let _guard = store.database_read_guard("Match grouping dry run lock is poisoned")?;
            store.grouping_probe_unlocked(&generation, &base)
        })?;
        Ok(json!({
            "scope": "read_only_calibration_dry_run",
            "writes": 0,
            "policy_version": base.version,
            "preset": base.preset.as_str(),
            "fixed_policy": {
                "minimum_quality": base.minimum_quality,
                "minimum_independent_families": base.minimum_independent_families,
                "minimum_face_side_px": base.minimum_face_side_px,
                "neighbours_per_seed": base.neighbours_per_seed,
                "exemplars_per_group": base.exemplars_per_group,
            },
            "seed_limit": max_seeds,
            "truncated_at_seed_limit": truncated,
            "scanned_faces": scanned,
            "eligible_seeds": eligible,
            "ineligible_faces": ineligible,
            "lanes": lanes.iter().map(DryLane::report).collect::<Vec<_>>(),
            "index_probe": {
                "state": probe.state,
                "queries": probe.queries,
                "expected_neighbours": probe.expected,
                "omitted_neighbours": probe.omitted,
                "omitted_by_filtered_query": probe.filtered_omitted,
                "plan_uses_hnsw": probe.plan_uses_hnsw,
            },
            "privacy": {
                "names": false,
                "media_keys": false,
                "face_ids": false,
                "vectors": false,
            },
        }))
    }
}

struct DryGroup {
    exemplars: Vec<GroupingFace>,
    faces: u64,
    families: BTreeSet<String>,
    scenes: Vec<GroupingScene>,
    lowest: f32,
}

/// One link similarity of the dry run, held entirely in memory.
struct DryLane {
    policy: GroupingPolicy,
    groups: BTreeMap<String, DryGroup>,
    membership: HashMap<String, String>,
    content: HashMap<(String, String), String>,
    deferred: u64,
    ambiguous: u64,
}

impl DryLane {
    fn observe(
        &mut self,
        seed: &GroupingFace,
        neighbours: &[(GroupingFace, f32)],
        generation: &str,
    ) -> Result<(), String> {
        if self.membership.contains_key(&seed.face_id) {
            return Ok(());
        }
        let mut reached: Vec<String> = Vec::new();
        let mut ungrouped = Vec::new();
        for (face, score) in neighbours {
            if *score < self.policy.link_similarity {
                continue;
            }
            match self.membership.get(&face.face_id) {
                Some(group) => {
                    if !reached.contains(group) {
                        reached.push(group.clone());
                    }
                }
                None => ungrouped.push(face.clone()),
            }
        }
        if let Some(group) = self
            .content
            .get(&(seed.scene.content.clone(), seed.scene.slot.clone()))
        {
            if !reached.contains(group) {
                reached.push(group.clone());
            }
        }
        reached.truncate(CANDIDATE_GROUP_LIMIT);
        let candidates = reached
            .iter()
            .filter_map(|id| self.groups.get(id).map(|group| (id, group)))
            .map(|(id, group)| GroupCandidate {
                cluster_id: id.clone(),
                exemplars: group.exemplars.clone(),
                conflicts: group
                    .scenes
                    .iter()
                    .any(|scene| scene.conflicts(&seed.scene)),
            })
            .collect::<Vec<_>>();
        match decide_seed(&self.policy, seed, &ungrouped, &candidates)? {
            SeedDecision::Defer => self.deferred += 1,
            SeedDecision::Ambiguous { .. } => self.ambiguous += 1,
            SeedDecision::Join {
                cluster_id,
                similarity,
                exemplar,
            } => {
                let group = self
                    .groups
                    .get_mut(&cluster_id)
                    .ok_or("dry run group vanished")?;
                group.faces += 1;
                group.families.insert(seed.family_id.clone());
                group.scenes.push(seed.scene.clone());
                group.lowest = group.lowest.min(similarity);
                if exemplar {
                    group.exemplars.push(seed.clone());
                }
                self.content.insert(
                    (seed.scene.content.clone(), seed.scene.slot.clone()),
                    cluster_id.clone(),
                );
                self.membership.insert(seed.face_id.clone(), cluster_id);
            }
            SeedDecision::Create { members } => {
                let cluster_id = machine_cluster_id(&self.policy, generation, &seed.face_id);
                let mut group = DryGroup {
                    exemplars: Vec::new(),
                    faces: 0,
                    families: BTreeSet::new(),
                    scenes: Vec::new(),
                    lowest: f32::INFINITY,
                };
                for member in members {
                    group.faces += 1;
                    group.families.insert(member.face.family_id.clone());
                    group.scenes.push(member.face.scene.clone());
                    group.lowest = group.lowest.min(member.similarity);
                    self.content.insert(
                        (
                            member.face.scene.content.clone(),
                            member.face.scene.slot.clone(),
                        ),
                        cluster_id.clone(),
                    );
                    self.membership
                        .insert(member.face.face_id.clone(), cluster_id.clone());
                    if member.exemplar {
                        group.exemplars.push(member.face);
                    }
                }
                self.groups.insert(cluster_id, group);
            }
        }
        Ok(())
    }

    fn report(&self) -> Value {
        let mut sizes: BTreeMap<&'static str, u64> = BTreeMap::new();
        let mut families: BTreeMap<&'static str, u64> = BTreeMap::new();
        let mut lowest = f32::INFINITY;
        let mut largest = 0_u64;
        for group in self.groups.values() {
            *sizes.entry(histogram_bucket(group.faces)).or_default() += 1;
            *families
                .entry(histogram_bucket(group.families.len() as u64))
                .or_default() += 1;
            lowest = lowest.min(group.lowest);
            largest = largest.max(group.faces);
        }
        json!({
            "link_similarity": self.policy.link_similarity,
            "groups": self.groups.len(),
            "grouped_faces": self.membership.len(),
            "largest_group_faces": largest,
            "deferred_seeds": self.deferred,
            "ambiguous_seeds": self.ambiguous,
            "group_size_histogram": sizes,
            "group_family_histogram": families,
            "lowest_in_group_similarity": if lowest.is_finite() { Some(lowest) } else { None },
        })
    }
}
