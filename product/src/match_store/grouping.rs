//! Regenerable unnamed face groups (WP-089).
//!
//! Grouping proposes machine clusters only. It never reads or writes an
//! assignment, constraint, Look, trusted member, or Person as a decision
//! input or output; eligibility lookups only test for their existence.
use super::*;
use crate::identity::{
    cluster_unnamed_conservative, cosine_checked, ClusterCandidate, IdentityVector,
};
use std::collections::{HashMap, HashSet, VecDeque};

mod pages;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod unit_timing_tests;
pub use pages::*;

pub(super) const MACHINE_CLUSTER_TABLE: &str = "match_machine_cluster";
pub(super) const MACHINE_CLUSTER_MEMBER_TABLE: &str = "match_machine_cluster_member";
pub(super) const MACHINE_CLUSTER_LINK_TABLE: &str = "match_machine_cluster_link";
pub(super) const GROUPING_DEFERRED_TABLE: &str = "match_grouping_deferred";
pub(super) const GROUPING_STATE_TABLE: &str = "match_grouping_state";
/// Every regenerable grouping table with its stable id field.
pub(super) const GROUPING_TABLES: [(&str, &str); 5] = [
    (MACHINE_CLUSTER_TABLE, "cluster_id"),
    (MACHINE_CLUSTER_MEMBER_TABLE, "face_id"),
    (MACHINE_CLUSTER_LINK_TABLE, "link_id"),
    (GROUPING_DEFERRED_TABLE, "face_id"),
    (GROUPING_STATE_TABLE, "state_id"),
];

pub const UNNAMED_GROUPING_POLICY_VERSION: &str = "unnamed-grouping-policy-v1";
/// Closed provenance written by the `batch_assign_person` correction.
pub const GROUP_ASSIGNMENT_PROVENANCE: &str = "operator_group_assignment_v1";

pub(super) const STATE_ID: &str = "global";
const SCAN_PAGE: usize = 128;
const PRUNE_PAGE: usize = 64;
/// Groups whose members one prune unit may remove and recount.
const PRUNE_GROUPS_PER_UNIT: usize = 8;
/// Rows of another model generation or policy one reset unit removes.
const RESET_PAGE: usize = 512;
/// Video tracks one seed unit may read. Further tracks are read by the next
/// unit of the same seed; what was read stays cached meanwhile.
const TRACK_LOADS_PER_UNIT: usize = 12;
const TRACK_CACHE_LIMIT: usize = 8192;
/// Not a failure: the seed needs more video tracks than one unit may read.
const TRACK_WARMUP: &str = "grouping_track_warmup";
const CANDIDATE_GROUP_LIMIT: usize = 8;
const SCENE_ROW_LIMIT: usize = 256;
/// Job-asset rows of one media key that the forward current-source read
/// takes. A media key gets one row per index job that saw it; a key with at
/// least this many rows is read with the ordered query instead.
const SOURCE_ROW_LIMIT: usize = 32;
const LOOKUP_CHUNK_STATEMENTS: usize = 240;
const PROBE_SUBSET: usize = 256;
const PROBE_QUERIES: usize = 4;
const PROBE_MINIMUM_SUBSET: usize = 8;

const REASON_DENSITY: &str = "insufficient_density";
const REASON_AMBIGUOUS: &str = "ambiguous";
const REASON_INELIGIBLE: &str = "ineligible";
const REASON_BELOW_FLOOR: &str = "below_floor";
/// Eligibility verdict of a face whose video track is still being followed.
/// It is not recorded: the face is evaluated again by every pass until its
/// track has closed, without using up its retries.
const REASON_TRACK_OPEN: &str = "video_track_open";

/// Bounds, in hundredths, of the link similarity the operator may set in
/// Match settings (WP-089). The calibration dry run measured 0.50 to 0.65.
pub const LINK_SIMILARITY_MIN_HUNDREDTHS: u32 = 50;
pub const LINK_SIMILARITY_MAX_HUNDREDTHS: u32 = 70;

/// Schema 23 -> 24 (WP-089): the optional custom link similarity on the
/// grouping state and on every group row; absent means the preset's value.
pub(super) const WP089_GROUPING_POLICY_SCHEMA_SQL: &str = r#"
DEFINE FIELD OVERWRITE link_similarity_hundredths ON TABLE match_grouping_state TYPE option<int>;
DEFINE FIELD OVERWRITE link_similarity_hundredths ON TABLE match_machine_cluster TYPE option<int>;
"#;

/// A link similarity the operator may set, as hundredths: finite, on a
/// 0.01 step, and within the slider bounds.
pub fn link_similarity_hundredths(value: f32) -> Option<u32> {
    if !value.is_finite() {
        return None;
    }
    let scaled = f64::from(value) * 100.0;
    let rounded = scaled.round();
    ((scaled - rounded).abs() <= 1e-3
        && (f64::from(LINK_SIMILARITY_MIN_HUNDREDTHS)..=f64::from(LINK_SIMILARITY_MAX_HUNDREDTHS))
            .contains(&rounded))
    .then_some(rounded as u32)
}

fn validate_link_similarity_hundredths(value: u32) -> Result<(), String> {
    if (LINK_SIMILARITY_MIN_HUNDREDTHS..=LINK_SIMILARITY_MAX_HUNDREDTHS).contains(&value) {
        Ok(())
    } else {
        Err(format!(
            "link similarity must be between {LINK_SIMILARITY_MIN_HUNDREDTHS} and {LINK_SIMILARITY_MAX_HUNDREDTHS} hundredths"
        ))
    }
}

/// Parent integration: appended to the fresh schema and executed by the
/// schema v22 to v23 migration.
pub(super) const WP089_GROUPING_SCHEMA_SQL: &str = r#"
DEFINE TABLE OVERWRITE match_machine_cluster SCHEMAFULL;
DEFINE FIELD OVERWRITE cluster_id ON TABLE match_machine_cluster TYPE string;
DEFINE FIELD OVERWRITE policy_version ON TABLE match_machine_cluster TYPE string;
DEFINE FIELD OVERWRITE preset ON TABLE match_machine_cluster TYPE string ASSERT $value IN ['strict', 'balanced'];
DEFINE FIELD OVERWRITE policy_digest ON TABLE match_machine_cluster TYPE string;
DEFINE FIELD OVERWRITE model_generation ON TABLE match_machine_cluster TYPE string;
DEFINE FIELD OVERWRITE founding_face_id ON TABLE match_machine_cluster TYPE string;
DEFINE FIELD OVERWRITE cover_face_id ON TABLE match_machine_cluster TYPE string;
DEFINE FIELD OVERWRITE exemplar_face_ids ON TABLE match_machine_cluster TYPE array<string>;
DEFINE FIELD OVERWRITE exemplar_family_ids ON TABLE match_machine_cluster TYPE array<string>;
DEFINE FIELD OVERWRITE face_count ON TABLE match_machine_cluster TYPE int;
DEFINE FIELD OVERWRITE family_count ON TABLE match_machine_cluster TYPE int;
DEFINE FIELD OVERWRITE media_count ON TABLE match_machine_cluster TYPE int;
DEFINE FIELD OVERWRITE created_at ON TABLE match_machine_cluster TYPE string;
DEFINE FIELD OVERWRITE updated_at ON TABLE match_machine_cluster TYPE string;
DEFINE INDEX OVERWRITE match_machine_cluster_id ON TABLE match_machine_cluster FIELDS cluster_id UNIQUE;
DEFINE INDEX OVERWRITE match_machine_cluster_size ON TABLE match_machine_cluster FIELDS face_count, cluster_id;
DEFINE TABLE OVERWRITE match_machine_cluster_member SCHEMAFULL;
DEFINE FIELD OVERWRITE face_id ON TABLE match_machine_cluster_member TYPE string;
DEFINE FIELD OVERWRITE cluster_id ON TABLE match_machine_cluster_member TYPE string;
DEFINE FIELD OVERWRITE media_key ON TABLE match_machine_cluster_member TYPE string;
DEFINE FIELD OVERWRITE family_id ON TABLE match_machine_cluster_member TYPE string;
DEFINE FIELD OVERWRITE scene_kind ON TABLE match_machine_cluster_member TYPE string ASSERT $value IN ['still', 'video'];
DEFINE FIELD OVERWRITE scene_content ON TABLE match_machine_cluster_member TYPE string;
DEFINE FIELD OVERWRITE scene_slot ON TABLE match_machine_cluster_member TYPE string;
DEFINE FIELD OVERWRITE scene_stream ON TABLE match_machine_cluster_member TYPE int;
DEFINE FIELD OVERWRITE scene_start_ms ON TABLE match_machine_cluster_member TYPE int;
DEFINE FIELD OVERWRITE scene_end_ms ON TABLE match_machine_cluster_member TYPE int;
DEFINE FIELD OVERWRITE similarity ON TABLE match_machine_cluster_member TYPE float;
DEFINE FIELD OVERWRITE face_revision ON TABLE match_machine_cluster_member TYPE int;
DEFINE FIELD OVERWRITE joined_at ON TABLE match_machine_cluster_member TYPE string;
DEFINE INDEX OVERWRITE match_machine_cluster_member_face ON TABLE match_machine_cluster_member FIELDS face_id UNIQUE;
DEFINE INDEX OVERWRITE match_machine_cluster_member_weakest ON TABLE match_machine_cluster_member FIELDS cluster_id, similarity, face_id;
DEFINE INDEX OVERWRITE match_machine_cluster_member_scene ON TABLE match_machine_cluster_member FIELDS cluster_id, scene_content;
DEFINE INDEX OVERWRITE match_machine_cluster_member_content ON TABLE match_machine_cluster_member FIELDS scene_content, scene_slot;
DEFINE TABLE OVERWRITE match_machine_cluster_link SCHEMAFULL;
DEFINE FIELD OVERWRITE link_id ON TABLE match_machine_cluster_link TYPE string;
DEFINE FIELD OVERWRITE cluster_low ON TABLE match_machine_cluster_link TYPE string;
DEFINE FIELD OVERWRITE cluster_high ON TABLE match_machine_cluster_link TYPE string;
DEFINE FIELD OVERWRITE evidence_count ON TABLE match_machine_cluster_link TYPE int;
DEFINE FIELD OVERWRITE updated_at ON TABLE match_machine_cluster_link TYPE string;
DEFINE INDEX OVERWRITE match_machine_cluster_link_id ON TABLE match_machine_cluster_link FIELDS link_id UNIQUE;
DEFINE INDEX OVERWRITE match_machine_cluster_link_low ON TABLE match_machine_cluster_link FIELDS cluster_low, cluster_high;
DEFINE INDEX OVERWRITE match_machine_cluster_link_high ON TABLE match_machine_cluster_link FIELDS cluster_high, cluster_low;
DEFINE TABLE OVERWRITE match_grouping_deferred SCHEMAFULL;
DEFINE FIELD OVERWRITE face_id ON TABLE match_grouping_deferred TYPE string;
DEFINE FIELD OVERWRITE reason ON TABLE match_grouping_deferred TYPE string ASSERT $value IN ['insufficient_density', 'ambiguous', 'ineligible', 'below_floor'];
DEFINE FIELD OVERWRITE attempts ON TABLE match_grouping_deferred TYPE int;
DEFINE FIELD OVERWRITE epoch ON TABLE match_grouping_deferred TYPE int;
DEFINE FIELD OVERWRITE face_revision ON TABLE match_grouping_deferred TYPE int;
DEFINE FIELD OVERWRITE listed_media_key ON TABLE match_grouping_deferred TYPE string;
DEFINE FIELD OVERWRITE updated_at ON TABLE match_grouping_deferred TYPE string;
DEFINE INDEX OVERWRITE match_grouping_deferred_face ON TABLE match_grouping_deferred FIELDS face_id UNIQUE;
DEFINE INDEX OVERWRITE match_grouping_deferred_listed ON TABLE match_grouping_deferred FIELDS listed_media_key, face_id;
DEFINE TABLE OVERWRITE match_grouping_state SCHEMAFULL;
DEFINE FIELD OVERWRITE state_id ON TABLE match_grouping_state TYPE string;
DEFINE FIELD OVERWRITE policy_version ON TABLE match_grouping_state TYPE string;
DEFINE FIELD OVERWRITE preset ON TABLE match_grouping_state TYPE string ASSERT $value IN ['strict', 'balanced'];
DEFINE FIELD OVERWRITE policy_digest ON TABLE match_grouping_state TYPE string;
DEFINE FIELD OVERWRITE model_generation ON TABLE match_grouping_state TYPE string;
DEFINE FIELD OVERWRITE reset_generation ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE requested_epoch ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE pass_epoch ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE phase ON TABLE match_grouping_state TYPE string ASSERT $value IN ['idle', 'reset', 'prune', 'probe', 'seed'];
DEFINE FIELD OVERWRITE cursor ON TABLE match_grouping_state TYPE string;
DEFINE FIELD OVERWRITE passes_completed ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE pass_total ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE pass_scanned ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE pass_seeds ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE pass_joined ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE pass_created ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE pass_deferred ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE pass_ambiguous ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE pass_ineligible ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE pass_pruned ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE probe_state ON TABLE match_grouping_state TYPE string ASSERT $value IN ['not_run', 'passed', 'index_omission_suspected', 'insufficient_sample', 'index_plan_unverified', 'probe_unavailable'];
DEFINE FIELD OVERWRITE probe_queries ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE probe_expected ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE probe_omitted ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE probe_filtered_omitted ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE probe_plan_uses_hnsw ON TABLE match_grouping_state TYPE bool;
DEFINE FIELD OVERWRITE probe_checked_at ON TABLE match_grouping_state TYPE string;
DEFINE FIELD OVERWRITE groups ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE grouped_faces ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE similar_group_links ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE deferred_faces ON TABLE match_grouping_state TYPE int;
DEFINE FIELD OVERWRITE updated_at ON TABLE match_grouping_state TYPE string;
"#;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GroupingPreset {
    Strict,
    Balanced,
}

impl GroupingPreset {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Strict => "strict",
            Self::Balanced => "balanced",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "strict" => Ok(Self::Strict),
            "balanced" => Ok(Self::Balanced),
            other => Err(format!("unknown unnamed grouping preset {other}")),
        }
    }

    /// The preset's own link similarity, in hundredths.
    pub fn link_similarity_hundredths(self) -> u32 {
        match self {
            Self::Strict => 60,
            Self::Balanced => 50,
        }
    }
}

/// Versioned grouping policy. The operator selects a preset by name. These
/// are the values of the WP-089 calibration dry run on the operator library
/// (governance/validation/wp-089-grouping-calibration-v1.yaml), from which
/// the operator confirmed Strict at 0.60.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct GroupingPolicy {
    pub version: &'static str,
    pub preset: GroupingPreset,
    pub link_similarity: f32,
    pub minimum_quality: f32,
    pub minimum_independent_families: usize,
    pub minimum_face_side_px: u32,
    pub neighbours_per_seed: usize,
    pub exemplars_per_group: usize,
    pub deferred_retry_limit: u32,
}

impl GroupingPolicy {
    pub fn for_preset(preset: GroupingPreset) -> Self {
        Self {
            version: UNNAMED_GROUPING_POLICY_VERSION,
            preset,
            link_similarity: match preset {
                GroupingPreset::Strict => 0.60,
                GroupingPreset::Balanced => 0.50,
            },
            minimum_quality: 0.70,
            minimum_independent_families: 3,
            minimum_face_side_px: 112,
            neighbours_per_seed: 64,
            exemplars_per_group: 16,
            deferred_retry_limit: 3,
        }
    }

    /// The preset's policy, with the operator's custom link similarity from
    /// Match settings when one is set (WP-089).
    pub fn with_link_similarity(
        preset: GroupingPreset,
        custom_hundredths: Option<u32>,
    ) -> Result<Self, String> {
        let mut policy = Self::for_preset(preset);
        if let Some(value) = custom_hundredths {
            validate_link_similarity_hundredths(value)?;
            policy.link_similarity = value as f32 / 100.0;
        }
        Ok(policy)
    }

    pub fn digest(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(
                format!(
                    "{}\0{}\0{}\0{}\0{}\0{}\0{}\0{}\0{}",
                    self.version,
                    self.preset.as_str(),
                    self.link_similarity.to_bits(),
                    self.minimum_quality.to_bits(),
                    self.minimum_independent_families,
                    self.minimum_face_side_px,
                    self.neighbours_per_seed,
                    self.exemplars_per_group,
                    self.deferred_retry_limit,
                )
                .as_bytes()
            )
        )
    }

    /// Candidate K for the bare neighbour query. Rows of another generation
    /// or inactive rows are filtered after the query, so K leaves headroom.
    fn candidate_k(&self) -> usize {
        (self.neighbours_per_seed * 2 + 2).clamp(1, 1000)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SceneKind {
    Still,
    Video,
}

impl SceneKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Still => "still",
            Self::Video => "video",
        }
    }

    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "still" => Ok(Self::Still),
            "video" => Ok(Self::Video),
            other => Err(format!("unknown grouping scene kind {other}")),
        }
    }
}

/// Where a face was seen. Two different faces of one still image, or two
/// video tracks of one stream that overlap in time, are different people.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GroupingScene {
    pub kind: SceneKind,
    pub content: String,
    pub slot: String,
    pub stream: u32,
    pub start_ms: u64,
    pub end_ms: u64,
}

impl GroupingScene {
    pub(crate) fn conflicts(&self, other: &Self) -> bool {
        if self.kind != other.kind || self.content != other.content || self.slot == other.slot {
            return false;
        }
        match self.kind {
            SceneKind::Still => true,
            SceneKind::Video => {
                self.stream == other.stream
                    && self.start_ms <= other.end_ms
                    && other.start_ms <= self.end_ms
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct GroupingFace {
    pub face_id: String,
    pub media_key: String,
    pub family_id: String,
    pub scene: GroupingScene,
    pub quality: f32,
    pub face_revision: u64,
    pub vector: IdentityVector,
}

pub(crate) enum FaceVerdict {
    Eligible(Box<GroupingFace>),
    Ineligible(&'static str),
}

/// One existing group as seen by one seed.
#[derive(Clone, Debug)]
pub(crate) struct GroupCandidate {
    pub cluster_id: String,
    /// Empty when the exemplars could not be validated in this unit.
    pub exemplars: Vec<GroupingFace>,
    /// True when a member shares the seed's image as a different face.
    pub conflicts: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct NewGroupMember {
    pub face: GroupingFace,
    pub similarity: f32,
    pub exemplar: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum SeedDecision {
    Join {
        cluster_id: String,
        similarity: f32,
        exemplar: bool,
    },
    Ambiguous {
        cluster_ids: Vec<String>,
    },
    Create {
        members: Vec<NewGroupMember>,
    },
    Defer,
}

/// Pure grouping decision for one eligible seed. `ungrouped` holds eligible
/// faces at or above the link similarity that belong to no group; `groups`
/// holds every existing group reached through a neighbour or a duplicate
/// counterpart. Joining requires complete agreement with every exemplar of
/// exactly one group; a new group requires the conservative kernel.
pub(crate) fn decide_seed(
    policy: &GroupingPolicy,
    seed: &GroupingFace,
    ungrouped: &[GroupingFace],
    groups: &[GroupCandidate],
) -> Result<SeedDecision, String> {
    let mut qualifying: Vec<(&GroupCandidate, f32)> = Vec::new();
    for group in groups {
        // A group whose exemplars span fewer independent families than the
        // density floor has shrunk below the evidence a group needs: a face
        // would join it on one or two agreements. It takes no new faces.
        // Exemplars that could not be validated arrive as an empty list.
        let exemplar_families = group
            .exemplars
            .iter()
            .map(|exemplar| exemplar.family_id.as_str())
            .collect::<HashSet<_>>()
            .len();
        if group.conflicts || exemplar_families < policy.minimum_independent_families {
            continue;
        }
        let mut weakest = f32::INFINITY;
        let mut agrees = true;
        for exemplar in &group.exemplars {
            let score =
                cosine_checked(&seed.vector, &exemplar.vector).map_err(|e| e.to_string())?;
            if score < policy.link_similarity {
                agrees = false;
                break;
            }
            weakest = weakest.min(score);
        }
        if agrees {
            qualifying.push((group, weakest));
        }
    }
    if qualifying.len() == 1 {
        let (group, weakest) = qualifying[0];
        let exemplar = group.exemplars.len() < policy.exemplars_per_group
            && !group
                .exemplars
                .iter()
                .any(|existing| existing.family_id == seed.family_id);
        return Ok(SeedDecision::Join {
            cluster_id: group.cluster_id.clone(),
            similarity: weakest,
            exemplar,
        });
    }
    if qualifying.len() > 1 {
        let mut cluster_ids = qualifying
            .iter()
            .map(|(group, _)| group.cluster_id.clone())
            .collect::<Vec<_>>();
        cluster_ids.sort();
        cluster_ids.dedup();
        return Ok(SeedDecision::Ambiguous { cluster_ids });
    }
    let mut seen = HashSet::new();
    let mut faces: Vec<&GroupingFace> = Vec::with_capacity(ungrouped.len() + 1);
    for face in std::iter::once(seed).chain(ungrouped.iter()) {
        if seen.insert(face.face_id.as_str()) {
            faces.push(face);
        }
    }
    let candidates = faces
        .iter()
        .map(|face| ClusterCandidate {
            observation_id: face.face_id.clone(),
            duplicate_family_id: face.family_id.clone(),
            quality: face.quality,
            operator_confirmed: false,
            vector: face.vector.clone(),
        })
        .collect::<Vec<_>>();
    let mut cannot_links = HashSet::new();
    for (index, left) in faces.iter().enumerate() {
        for right in &faces[index + 1..] {
            if left.scene.conflicts(&right.scene) {
                cannot_links.insert((left.face_id.clone(), right.face_id.clone()));
            }
        }
    }
    let membership = cluster_unnamed_conservative(
        &candidates,
        policy.link_similarity,
        policy.minimum_quality,
        policy.minimum_independent_families,
        &cannot_links,
    )
    .map_err(|e| e.to_string())?;
    let Some(cluster) = membership[0] else {
        return Ok(SeedDecision::Defer);
    };
    let mut cluster_faces = faces
        .iter()
        .zip(&membership)
        .filter(|(_, member)| **member == Some(cluster))
        .map(|(face, _)| *face)
        .collect::<Vec<_>>();
    cluster_faces.sort_by(|left, right| left.face_id.cmp(&right.face_id));
    let mut exemplar_families = HashSet::new();
    let mut exemplars: Vec<&GroupingFace> = Vec::new();
    for face in &cluster_faces {
        if exemplars.len() < policy.exemplars_per_group
            && exemplar_families.insert(face.family_id.as_str())
        {
            exemplars.push(face);
        }
    }
    let mut members = Vec::with_capacity(cluster_faces.len());
    for face in &cluster_faces {
        let is_exemplar = exemplars
            .iter()
            .any(|exemplar| exemplar.face_id == face.face_id);
        let mut weakest = f32::INFINITY;
        for exemplar in &exemplars {
            if exemplar.face_id == face.face_id {
                continue;
            }
            weakest = weakest
                .min(cosine_checked(&face.vector, &exemplar.vector).map_err(|e| e.to_string())?);
        }
        members.push(NewGroupMember {
            face: (*face).clone(),
            similarity: if weakest.is_finite() { weakest } else { 1.0 },
            exemplar: is_exemplar,
        });
    }
    Ok(SeedDecision::Create { members })
}

pub(crate) fn machine_cluster_id(
    policy: &GroupingPolicy,
    model_generation: &str,
    founding_face_id: &str,
) -> String {
    format!(
        "ugroup-{:x}",
        Sha256::digest(
            format!("{}\0{model_generation}\0{founding_face_id}", policy.version).as_bytes()
        )
    )
}

fn machine_cluster_link_id(left: &str, right: &str) -> (String, String, String) {
    let (low, high) = if left <= right {
        (left, right)
    } else {
        (right, left)
    };
    (
        format!(
            "ulink-{:x}",
            Sha256::digest(format!("{low}\0{high}").as_bytes())
        ),
        low.to_string(),
        high.to_string(),
    )
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct MachineCluster {
    pub cluster_id: String,
    pub policy_version: String,
    pub preset: String,
    pub policy_digest: String,
    /// The custom link similarity the group was formed with, in hundredths;
    /// absent for the preset's own value (WP-089).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_similarity_hundredths: Option<u32>,
    pub model_generation: String,
    pub founding_face_id: String,
    pub cover_face_id: String,
    pub exemplar_face_ids: Vec<String>,
    pub exemplar_family_ids: Vec<String>,
    pub face_count: u64,
    pub family_count: u64,
    pub media_count: u64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct MachineClusterMember {
    pub face_id: String,
    pub cluster_id: String,
    pub media_key: String,
    pub family_id: String,
    pub scene_kind: String,
    pub scene_content: String,
    pub scene_slot: String,
    pub scene_stream: u32,
    pub scene_start_ms: u64,
    pub scene_end_ms: u64,
    pub similarity: f32,
    pub face_revision: u64,
    pub joined_at: String,
}

impl MachineClusterMember {
    fn new(cluster_id: &str, face: &GroupingFace, similarity: f32, joined_at: &str) -> Self {
        Self {
            face_id: face.face_id.clone(),
            cluster_id: cluster_id.to_string(),
            media_key: face.media_key.clone(),
            family_id: face.family_id.clone(),
            scene_kind: face.scene.kind.as_str().to_string(),
            scene_content: face.scene.content.clone(),
            scene_slot: face.scene.slot.clone(),
            scene_stream: face.scene.stream,
            scene_start_ms: face.scene.start_ms,
            scene_end_ms: face.scene.end_ms,
            similarity,
            face_revision: face.face_revision,
            joined_at: joined_at.to_string(),
        }
    }

    fn scene(&self) -> Result<GroupingScene, String> {
        Ok(GroupingScene {
            kind: SceneKind::parse(&self.scene_kind)?,
            content: self.scene_content.clone(),
            slot: self.scene_slot.clone(),
            stream: self.scene_stream,
            start_ms: self.scene_start_ms,
            end_ms: self.scene_end_ms,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct MachineClusterLink {
    pub link_id: String,
    pub cluster_low: String,
    pub cluster_high: String,
    pub evidence_count: u64,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct GroupingDeferred {
    pub face_id: String,
    pub reason: String,
    pub attempts: u32,
    pub epoch: u64,
    pub face_revision: u64,
    /// The face's media, set only while the face is eligible but ungrouped
    /// (too sparse or ambiguous). The ungrouped-media page reads this field
    /// through its index and so never scans the face table; every other
    /// record keeps it empty and stays out of that page.
    #[serde(default)]
    pub listed_media_key: String,
    pub updated_at: String,
}

/// Changes one transaction makes to the row counts kept in the grouping
/// state. Every writer of a group row applies its delta to the state row it
/// reads under the mutation guard, in the same transaction, so status and
/// the group list never count a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct GroupingCountDelta {
    /// The reset phase removed the last old row: start again from zero.
    pub clear: bool,
    pub groups: i64,
    pub grouped_faces: i64,
    pub similar_group_links: i64,
    pub deferred_faces: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct GroupingState {
    pub state_id: String,
    pub policy_version: String,
    pub preset: String,
    pub policy_digest: String,
    /// Custom link similarity in hundredths, set with the Match settings
    /// slider; absent means the preset's own value (WP-089).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_similarity_hundredths: Option<u32>,
    pub model_generation: String,
    pub reset_generation: u64,
    pub requested_epoch: u64,
    pub pass_epoch: u64,
    pub phase: String,
    pub cursor: String,
    pub passes_completed: u64,
    pub pass_total: u64,
    pub pass_scanned: u64,
    pub pass_seeds: u64,
    pub pass_joined: u64,
    pub pass_created: u64,
    pub pass_deferred: u64,
    pub pass_ambiguous: u64,
    pub pass_ineligible: u64,
    pub pass_pruned: u64,
    pub probe_state: String,
    pub probe_queries: u64,
    pub probe_expected: u64,
    pub probe_omitted: u64,
    pub probe_filtered_omitted: u64,
    pub probe_plan_uses_hnsw: bool,
    pub probe_checked_at: String,
    /// Row counts of the four group tables, kept by every writer.
    #[serde(default)]
    pub groups: u64,
    #[serde(default)]
    pub grouped_faces: u64,
    #[serde(default)]
    pub similar_group_links: u64,
    #[serde(default)]
    pub deferred_faces: u64,
    pub updated_at: String,
}

impl GroupingState {
    /// Take the counts of the row that is current under the mutation guard
    /// and apply what this transaction changes.
    pub(super) fn carry_counts(&mut self, current: &Self, delta: GroupingCountDelta) {
        let base = |value: u64| if delta.clear { 0 } else { value };
        self.groups = base(current.groups).saturating_add_signed(delta.groups);
        self.grouped_faces = base(current.grouped_faces).saturating_add_signed(delta.grouped_faces);
        self.similar_group_links =
            base(current.similar_group_links).saturating_add_signed(delta.similar_group_links);
        self.deferred_faces =
            base(current.deferred_faces).saturating_add_signed(delta.deferred_faces);
    }

    pub(super) fn counts_json(&self) -> Value {
        json!({
            "groups": self.groups,
            "grouped_faces": self.grouped_faces,
            "similar_group_links": self.similar_group_links,
            "deferred_faces": self.deferred_faces,
        })
    }

    fn initial(preset: GroupingPreset) -> Self {
        let policy = GroupingPolicy::for_preset(preset);
        Self {
            state_id: STATE_ID.to_string(),
            policy_version: policy.version.to_string(),
            preset: preset.as_str().to_string(),
            policy_digest: policy.digest(),
            link_similarity_hundredths: None,
            model_generation: String::new(),
            reset_generation: 0,
            requested_epoch: 0,
            pass_epoch: 0,
            phase: "idle".to_string(),
            cursor: String::new(),
            passes_completed: 0,
            pass_total: 0,
            pass_scanned: 0,
            pass_seeds: 0,
            pass_joined: 0,
            pass_created: 0,
            pass_deferred: 0,
            pass_ambiguous: 0,
            pass_ineligible: 0,
            pass_pruned: 0,
            probe_state: "not_run".to_string(),
            probe_queries: 0,
            probe_expected: 0,
            probe_omitted: 0,
            probe_filtered_omitted: 0,
            probe_plan_uses_hnsw: false,
            probe_checked_at: String::new(),
            groups: 0,
            grouped_faces: 0,
            similar_group_links: 0,
            deferred_faces: 0,
            updated_at: now(),
        }
    }

    pub(crate) fn policy(&self) -> Result<GroupingPolicy, String> {
        GroupingPolicy::with_link_similarity(
            GroupingPreset::parse(&self.preset)?,
            self.link_similarity_hundredths,
        )
    }

    /// The link similarity in force, in hundredths.
    pub(crate) fn effective_link_similarity_hundredths(&self) -> Result<u32, String> {
        Ok(self
            .link_similarity_hundredths
            .unwrap_or(GroupingPreset::parse(&self.preset)?.link_similarity_hundredths()))
    }

    pub(crate) fn pending(&self) -> bool {
        self.phase != "idle" || self.requested_epoch > self.pass_epoch
    }

    fn same_position(&self, other: &Self) -> bool {
        self.reset_generation == other.reset_generation
            && self.pass_epoch == other.pass_epoch
            && self.phase == other.phase
            && self.cursor == other.cursor
    }

    fn reset_pass_counters(&mut self) {
        self.pass_total = 0;
        self.pass_scanned = 0;
        self.pass_seeds = 0;
        self.pass_joined = 0;
        self.pass_created = 0;
        self.pass_deferred = 0;
        self.pass_ambiguous = 0;
        self.pass_ineligible = 0;
        self.pass_pruned = 0;
    }
}

/// What `grouping_departure_rows_unlocked` hands to the caller's transaction.
#[derive(Default)]
pub(super) struct GroupDepartures {
    pub upserts: Vec<(&'static str, String, Value)>,
    pub deletes: Vec<(&'static str, String)>,
    pub counts: GroupingCountDelta,
    /// Faces that held a member or a deferral row.
    pub departed: BTreeSet<String>,
}

/// Links read per side when an emptied group is removed. A link that stays
/// behind points at a group that no longer exists and is skipped by readers.
const GROUP_LINK_REMOVAL_LIMIT: usize = 512;
/// Members read to replace exemplars that left a group.
const EXEMPLAR_SAMPLE: usize = 64;

/// Outcome of one bounded grouping unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupingStep {
    /// Nothing is requested; the runner may stop.
    Idle,
    /// One unit ran; the label names what it did.
    Advanced(&'static str),
}

/// Volatile per-run worklist. Losing it only repeats a bounded scan.
#[derive(Default)]
pub struct GroupingRunCache {
    reset_generation: u64,
    pass_epoch: u64,
    pending: VecDeque<String>,
    page_last: Option<String>,
    page_len: u64,
    tracks: TrackSceneCache,
}

/// Video track scenes read so far, and how many more this unit may read.
#[derive(Default)]
pub(crate) struct TrackSceneCache {
    scenes: HashMap<String, TrackScene>,
    /// Tracks that could not be read for the current seed. Without this a
    /// seed surrounded by such tracks would spend every unit's budget on
    /// the same failing reads and never finish.
    invalid: HashSet<String>,
    budget: usize,
}

impl TrackSceneCache {
    /// For a test that reads outside a database unit.
    #[cfg(test)]
    pub(crate) fn unbounded() -> Self {
        Self {
            scenes: HashMap::new(),
            invalid: HashSet::new(),
            budget: usize::MAX,
        }
    }

    /// A closed track never changes; an open one, and one that could not be
    /// read, is read again for the next seed.
    fn seed_finished(&mut self) {
        self.scenes.retain(|_, scene| scene.closed);
        self.invalid.clear();
        if self.scenes.len() > TRACK_CACHE_LIMIT {
            self.scenes.clear();
        }
    }
}

/// Failures that must outlive one worker run. `seed` counts consecutive
/// failures of the seed at the queue front; `probe` counts failed index
/// probes of one pass.
#[derive(Default)]
pub(crate) struct GroupingStrikes {
    seed: Option<(String, u32)>,
    probe: (u64, u32),
}

/// A seed that fails this many times, for a reason other than the database
/// being busy or unavailable, is recorded as ineligible so one bad face
/// cannot stall a pass.
const SEED_FAILURE_LIMIT: u32 = 3;

/// The unit ran out of its own time: the seed needs more work than one unit
/// may do, or its query outlived the deadline. Waiting for the database
/// lane behind foreground work is not that.
fn seed_unit_overran(error: &str) -> bool {
    error.contains("safe_unit_timeout") && !error.contains("database owner queue deadline")
}

/// Rows of one ascending scan page to consume. One face holds one embedding
/// row per model generation, and a full page can end between two rows of its
/// last face. That face is then left whole to the next page; otherwise its
/// current-generation row would be skipped by every pass. A page made of one
/// face only is consumed, so the cursor always advances.
fn scan_page_keep(face_ids: &[String], page: usize) -> usize {
    if face_ids.len() < page {
        return face_ids.len();
    }
    match face_ids
        .iter()
        .position(|face_id| Some(face_id) == face_ids.last())
    {
        Some(first_of_last) if first_of_last > 0 => first_of_last,
        _ => face_ids.len(),
    }
}

/// Database availability, deadline and pressure errors are retried as-is;
/// they say nothing about the face being processed.
fn transient_database_error(error: &str) -> bool {
    [
        "safe_unit_timeout",
        "commit_outcome_unknown",
        "database_owner",
        "database owner",
        "database_recovery_pending",
        "resource_pressure",
        "lock is poisoned",
    ]
    .iter()
    .any(|marker| error.contains(marker))
}

impl GroupingRunCache {
    fn clear(&mut self) {
        self.pending.clear();
        self.page_last = None;
        self.page_len = 0;
    }

    fn sync(&mut self, state: &GroupingState) {
        if self.reset_generation != state.reset_generation || self.pass_epoch != state.pass_epoch {
            self.clear();
            if self.reset_generation != state.reset_generation {
                self.tracks.scenes.clear();
                self.tracks.invalid.clear();
            }
            self.reset_generation = state.reset_generation;
            self.pass_epoch = state.pass_epoch;
        }
    }
}

#[derive(Clone, Debug)]
struct TrackScene {
    family_id: String,
    stream: u32,
    start_ms: u64,
    end_ms: u64,
    closed: bool,
}

/// One round trip of point lookups. Every statement is either a direct
/// record read or an indexed equality read, so the plan never scans.
#[derive(Default)]
struct LookupBatch {
    sql: String,
    binds: Vec<(String, Value)>,
    single: Vec<bool>,
}

impl LookupBatch {
    fn bind(&mut self, value: impl Into<Value>) -> String {
        let name = format!("b{}", self.binds.len());
        self.binds.push((name.clone(), value.into()));
        name
    }

    fn record(&mut self, table: &str, id: &str) -> usize {
        let name = self.bind(id);
        self.sql.push_str(&format!(
            "SELECT * OMIT id FROM ONLY type::record('{table}', ${name});\n"
        ));
        self.single.push(true);
        self.single.len() - 1
    }

    fn rows(&mut self, sql: String) -> usize {
        self.sql.push_str(&sql);
        self.sql.push('\n');
        self.single.push(false);
        self.single.len() - 1
    }

    fn len(&self) -> usize {
        self.single.len()
    }
}

/// `left` comes before `right` in `CANONICAL_JOB_ASSET_TIE_BREAK` order:
/// the newer `updated_at` first, then the smaller `asset_id`, both text
/// compared by bytes as the database orders them.
fn canonical_job_asset_first(left: &JobAsset, right: &JobAsset) -> bool {
    match left.updated_at.cmp(&right.updated_at) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => left.asset_id < right.asset_id,
    }
}

fn decode<T: DeserializeOwned>(value: &Value) -> Result<Option<T>, String> {
    if value.is_null() {
        return Ok(None);
    }
    serde_json::from_value(value.clone())
        .map(Some)
        .map_err(|error| format!("decode Match grouping row: {error}"))
}

fn decode_rows<T: DeserializeOwned>(value: &Value) -> Result<Vec<T>, String> {
    value
        .as_array()
        .ok_or("Match grouping lookup did not return rows")?
        .iter()
        .map(|row| {
            serde_json::from_value(row.clone())
                .map_err(|error| format!("decode Match grouping row: {error}"))
        })
        .collect()
}

fn has_rows(value: &Value) -> bool {
    value.as_array().is_some_and(|rows| !rows.is_empty())
}

fn to_row<T: Serialize>(value: &T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

/// Static reasons depend only on the face revision and need no retry until
/// the face is analysed again.
fn static_reason(reason: &str) -> bool {
    matches!(
        reason,
        "quality_or_alignment"
            | "face_size_unknown"
            | "face_below_size_floor"
            | "invalid_embedding_vector"
    )
}

impl MatchStore {
    fn run_lookup_batch_unlocked(&self, batch: LookupBatch) -> Result<Vec<Value>, String> {
        if batch.single.is_empty() {
            return Ok(Vec::new());
        }
        let db = self.database();
        let LookupBatch { sql, binds, single } = batch;
        surreal_store::run(async move {
            let mut query = db.query(sql);
            for (name, value) in binds {
                query = query.bind((name, value));
            }
            let mut response = query
                .await
                .map_err(|error| format!("query Match grouping lookups: {error}"))?;
            let mut out = Vec::with_capacity(single.len());
            for (index, single) in single.into_iter().enumerate() {
                if single {
                    let row: Option<Value> = response
                        .take(index)
                        .map_err(|error| format!("decode Match grouping lookup: {error}"))?;
                    out.push(row.unwrap_or(Value::Null));
                } else {
                    let rows: Vec<Value> = response
                        .take(index)
                        .map_err(|error| format!("decode Match grouping lookup: {error}"))?;
                    out.push(Value::Array(rows));
                }
            }
            Ok(out)
        })
    }

    pub(crate) fn grouping_state_unlocked(&self) -> Result<GroupingState, String> {
        Ok(self
            .get_one_unlocked::<GroupingState>(GROUPING_STATE_TABLE, STATE_ID)?
            .unwrap_or_else(|| GroupingState::initial(GroupingPreset::Strict)))
    }

    pub fn grouping_state(&self) -> Result<GroupingState, String> {
        let _guard = self.database_read_guard("Match grouping state lock is poisoned")?;
        self.grouping_state_unlocked()
    }

    /// True while a pass is running or one has been requested.
    pub fn grouping_pending(&self) -> Result<bool, String> {
        Ok(self.grouping_state()?.pending())
    }

    /// Queue one pass. Callers: index job settlement, a correction that
    /// frees faces, an explicit regroup, and first use on an existing store.
    pub fn request_grouping_pass(&self) -> Result<u64, String> {
        let _guard = self.mutation_write_guard("Match grouping request")?;
        let mut state = self.grouping_state_unlocked()?;
        state.requested_epoch += 1;
        state.updated_at = now();
        self.transactional_upserts_deletes_unlocked(
            &[(GROUPING_STATE_TABLE, STATE_ID, to_row(&state)?)],
            &[],
        )?;
        Ok(state.requested_epoch)
    }

    /// Queue the first pass on a store that already holds analysed faces but
    /// has never grouped, for example right after the schema 23 upgrade. An
    /// empty store stays untouched until its first index job settles.
    pub fn bootstrap_grouping_request(&self) -> Result<bool, String> {
        let needed = {
            let _guard = self.database_read_guard("Match grouping state lock is poisoned")?;
            if self
                .get_one_unlocked::<GroupingState>(GROUPING_STATE_TABLE, STATE_ID)?
                .is_some()
            {
                false
            } else {
                let db = self.database();
                let rows: Vec<Value> = surreal_store::run(async move {
                    let mut response = db
                        .query(format!(
                            "SELECT VALUE embedding_id FROM {EMBEDDING_TABLE} LIMIT 1;"
                        ))
                        .await
                        .map_err(|error| format!("query Match grouping bootstrap: {error}"))?;
                    response
                        .take(0)
                        .map_err(|error| format!("decode Match grouping bootstrap: {error}"))
                })?;
                !rows.is_empty()
            }
        };
        if needed {
            self.request_grouping_pass()?;
        }
        Ok(needed)
    }

    /// Admission predicate shared with automatic index stages: operator
    /// pause and every transient hold stop new grouping units. Without an
    /// active recognition model there is nothing a unit could do, so no
    /// worker is started for a pass that can only wait.
    pub fn grouping_admission_open(&self) -> Result<bool, String> {
        if !self.can_attempt_automatic(JobLifecycle::Running)? {
            return Ok(false);
        }
        let _guard = self.database_read_guard("Match grouping admission lock is poisoned")?;
        Ok(self.active_model_generation_unlocked()?.is_some())
    }

    /// Explicit maintenance: start over. This writes one state row. Unbinding
    /// the state from its model generation makes the next pass begin with the
    /// reset phase, which removes every old group row in bounded pages; a
    /// whole-table delete here could outlast the database deadline on a
    /// large library. Operator truth is untouched because no group table
    /// holds any.
    /// A chosen preset alone clears a custom link similarity; a custom value
    /// equal to the preset's own is stored as no custom value (WP-089).
    pub fn regroup_unnamed(
        &self,
        preset: Option<GroupingPreset>,
        link_similarity_hundredths: Option<u32>,
    ) -> Result<Value, String> {
        if let Some(value) = link_similarity_hundredths {
            validate_link_similarity_hundredths(value)?;
        }
        let _guard = self.mutation_write_guard("Match regroup")?;
        let mut state = self.grouping_state_unlocked()?;
        let chosen = preset.unwrap_or(GroupingPreset::parse(&state.preset)?);
        let custom = match (preset, link_similarity_hundredths) {
            (_, Some(value)) => (value != chosen.link_similarity_hundredths()).then_some(value),
            (Some(_), None) => None,
            (None, None) => state.link_similarity_hundredths,
        };
        state.preset = chosen.as_str().to_string();
        state.link_similarity_hundredths = custom;
        let policy = state.policy()?;
        state.policy_version = policy.version.to_string();
        state.policy_digest = policy.digest();
        state.model_generation = String::new();
        state.reset_generation += 1;
        state.requested_epoch += 1;
        state.phase = "idle".to_string();
        state.cursor.clear();
        state.reset_pass_counters();
        state.updated_at = now();
        self.transactional_upserts_deletes_unlocked(
            &[(GROUPING_STATE_TABLE, STATE_ID, to_row(&state)?)],
            &[],
        )?;
        Ok(json!({
            "action": "regroup_unnamed",
            "preset": state.preset,
            "link_similarity_hundredths": state.effective_link_similarity_hundredths()?,
            "custom_link_similarity": state.link_similarity_hundredths.is_some(),
            "policy_version": state.policy_version,
            "removal": "in_bounded_pages_at_the_start_of_the_next_pass",
            "rows_to_remove": state.counts_json(),
            "requested_epoch": state.requested_epoch,
        }))
    }

    /// The link similarity setting of Match settings (WP-089): the value in
    /// force, whether it is custom, the default, and the slider bounds, all
    /// in hundredths. A setting, not a face similarity.
    pub fn grouping_link_similarity_setting(&self) -> Result<Value, String> {
        let _guard = self.database_read_guard("Match grouping setting lock is poisoned")?;
        let state = self.grouping_state_unlocked()?;
        Ok(json!({
            "preset": state.preset,
            "link_similarity_hundredths": state.effective_link_similarity_hundredths()?,
            "custom": state.link_similarity_hundredths.is_some(),
            "default_hundredths": GroupingPreset::Strict.link_similarity_hundredths(),
            "minimum_hundredths": LINK_SIMILARITY_MIN_HUNDREDTHS,
            "maximum_hundredths": LINK_SIMILARITY_MAX_HUNDREDTHS,
            "pending": state.pending(),
        }))
    }

    /// The four group tables counted row by row. Product code reads the
    /// counts kept in the state row; tests compare the two.
    #[cfg(test)]
    pub(crate) fn grouping_row_counts_unlocked(&self) -> Result<Value, String> {
        let db = self.database();
        let rows: Vec<Vec<Value>> = surreal_store::run(async move {
            let mut response = db
                .query(format!(
                    "SELECT count() AS count FROM {MACHINE_CLUSTER_TABLE} GROUP ALL; SELECT count() AS count FROM {MACHINE_CLUSTER_MEMBER_TABLE} GROUP ALL; SELECT count() AS count FROM {MACHINE_CLUSTER_LINK_TABLE} GROUP ALL; SELECT count() AS count FROM {GROUPING_DEFERRED_TABLE} GROUP ALL;"
                ))
                .await
                .map_err(|error| format!("count Match grouping rows: {error}"))?;
            let mut out = Vec::new();
            for index in 0..4 {
                out.push(
                    response
                        .take::<Vec<Value>>(index)
                        .map_err(|error| format!("decode Match grouping counts: {error}"))?,
                );
            }
            Ok(out)
        })?;
        let count = |index: usize| {
            rows[index]
                .first()
                .and_then(|row| row.get("count"))
                .and_then(Value::as_u64)
                .unwrap_or(0)
        };
        Ok(json!({
            "groups": count(0),
            "grouped_faces": count(1),
            "similar_group_links": count(2),
            "deferred_faces": count(3),
        }))
    }

    /// Commit one unit if the durable position is still the one the unit
    /// read. `counts` is what the unit's rows change in the kept row counts.
    fn commit_grouping_unit_unlocked(
        &self,
        read: &GroupingState,
        next: &GroupingState,
        mut upserts: Vec<(&str, String, Value)>,
        deletes: Vec<(&str, String)>,
        counts: GroupingCountDelta,
    ) -> Result<bool, String> {
        let current = self.grouping_state_unlocked()?;
        if !current.same_position(read) {
            return Ok(false);
        }
        let mut next = next.clone();
        // A request that arrived while the unit ran must not be lost, and
        // neither must a count that a correction changed meanwhile.
        next.requested_epoch = next.requested_epoch.max(current.requested_epoch);
        next.carry_counts(&current, counts);
        next.updated_at = now();
        upserts.push((GROUPING_STATE_TABLE, STATE_ID.to_string(), to_row(&next)?));
        let upserts = upserts
            .iter()
            .map(|(table, id, value)| (*table, id.as_str(), value.clone()))
            .collect::<Vec<_>>();
        let deletes = deletes
            .iter()
            .map(|(table, id)| (*table, id.as_str()))
            .collect::<Vec<_>>();
        self.transactional_upserts_deletes_unlocked(&upserts, &deletes)?;
        Ok(true)
    }

    /// Run one bounded unit. The caller owns admission, the database unit
    /// scope with its deadline, and the resource lease.
    pub fn grouping_step(&self, cache: &mut GroupingRunCache) -> Result<GroupingStep, String> {
        let (state, generation) = {
            let _guard = self.database_read_guard("Match grouping lock is poisoned")?;
            (
                self.grouping_state_unlocked()?,
                self.active_model_generation_unlocked()?,
            )
        };
        let Some(generation) = generation else {
            return Ok(GroupingStep::Idle);
        };
        let policy = state.policy()?;
        let bound = state.model_generation == generation
            && state.policy_digest == policy.digest()
            && state.policy_version == policy.version;
        if state.phase == "idle" {
            if state.requested_epoch <= state.pass_epoch {
                return Ok(GroupingStep::Idle);
            }
            return self.grouping_begin_pass(&state, &generation, &policy, bound, cache);
        }
        if !bound {
            return self.grouping_begin_pass(&state, &generation, &policy, false, cache);
        }
        cache.sync(&state);
        match state.phase.as_str() {
            "reset" => self.grouping_reset_unit(&state),
            "prune" => self.grouping_prune_unit(&state, &generation),
            "probe" => self.grouping_probe_unit(&state, &generation, &policy),
            "seed" => self.grouping_seed_unit(&state, &generation, &policy, cache),
            other => Err(format!("unknown Match grouping phase {other}")),
        }
    }

    fn grouping_begin_pass(
        &self,
        read: &GroupingState,
        generation: &str,
        policy: &GroupingPolicy,
        bound: bool,
        cache: &mut GroupingRunCache,
    ) -> Result<GroupingStep, String> {
        let _guard = self.mutation_write_guard("Match grouping pass start")?;
        let current = self.grouping_state_unlocked()?;
        if !current.same_position(read) {
            return Ok(GroupingStep::Advanced("stale"));
        }
        let mut next = current.clone();
        next.model_generation = generation.to_string();
        next.policy_version = policy.version.to_string();
        next.policy_digest = policy.digest();
        next.pass_epoch = next.requested_epoch.max(next.pass_epoch + 1);
        next.requested_epoch = next.pass_epoch;
        next.phase = "prune".to_string();
        next.cursor.clear();
        // Progress is shown against the rows the previous pass scanned;
        // counting the whole embedding table here could outlast the unit.
        let previous_rows = current.pass_scanned.max(current.pass_total);
        next.reset_pass_counters();
        next.pass_total = previous_rows;
        next.updated_at = now();
        if !bound {
            // Groups are bound to one model generation and one policy. The
            // old rows are removed in bounded pages by the reset phase, so
            // no unit carries a whole-table delete past its deadline.
            next.reset_generation += 1;
            next.phase = "reset".to_string();
        }
        self.transactional_upserts_deletes_unlocked(
            &[(GROUPING_STATE_TABLE, STATE_ID, to_row(&next)?)],
            &[],
        )?;
        cache.clear();
        Ok(GroupingStep::Advanced("pass_start"))
    }

    /// Remove the rows of another model generation or policy, one bounded
    /// page per unit. Members go first, so a half-removed group never shows
    /// a count without faces for long; cluster rows go last.
    fn grouping_reset_unit(&self, state: &GroupingState) -> Result<GroupingStep, String> {
        let tables = [
            (MACHINE_CLUSTER_MEMBER_TABLE, "face_id"),
            (GROUPING_DEFERRED_TABLE, "face_id"),
            (MACHINE_CLUSTER_LINK_TABLE, "link_id"),
            (MACHINE_CLUSTER_TABLE, "cluster_id"),
        ];
        let pages: Vec<Vec<Value>> = {
            let _guard = self.database_read_guard("Match grouping reset lock is poisoned")?;
            let db = self.database();
            let sql = tables
                .iter()
                .map(|(table, key)| format!("SELECT VALUE {key} FROM {table} LIMIT {RESET_PAGE};"))
                .collect::<Vec<_>>()
                .join(" ");
            surreal_store::run(async move {
                let mut response = db
                    .query(sql)
                    .await
                    .map_err(|error| format!("query Match grouping reset: {error}"))?;
                let mut out = Vec::new();
                for index in 0..4 {
                    out.push(
                        response
                            .take::<Vec<Value>>(index)
                            .map_err(|error| format!("decode Match grouping reset: {error}"))?,
                    );
                }
                Ok::<_, String>(out)
            })?
        };
        let mut deletes = Vec::new();
        let mut counts = GroupingCountDelta::default();
        for ((table, _), ids) in tables.iter().zip(&pages) {
            for id in ids.iter().filter_map(Value::as_str) {
                if deletes.len() < RESET_PAGE {
                    deletes.push((*table, id.to_string()));
                    match *table {
                        MACHINE_CLUSTER_MEMBER_TABLE => counts.grouped_faces -= 1,
                        GROUPING_DEFERRED_TABLE => counts.deferred_faces -= 1,
                        MACHINE_CLUSTER_LINK_TABLE => counts.similar_group_links -= 1,
                        _ => counts.groups -= 1,
                    }
                }
            }
        }
        let mut next = state.clone();
        if deletes.is_empty() {
            next.phase = "prune".to_string();
            next.cursor.clear();
            // Every table is empty: the kept counts start again from zero,
            // whatever a row removed elsewhere during the reset did to them.
            counts.clear = true;
        } else {
            // The cursor counts pages, so every commit changes the position.
            next.cursor = (state.cursor.parse::<u64>().unwrap_or(0) + 1).to_string();
        }
        let _guard = self.mutation_write_guard("Match grouping reset")?;
        if !self.commit_grouping_unit_unlocked(state, &next, Vec::new(), deletes, counts)? {
            return Ok(GroupingStep::Advanced("stale"));
        }
        Ok(GroupingStep::Advanced("reset"))
    }

    fn grouping_seed_strikes(&self, seed_id: &str) -> u32 {
        self.grouping_strikes
            .lock()
            .ok()
            .and_then(|strikes| {
                strikes
                    .seed
                    .as_ref()
                    .filter(|(id, _)| id == seed_id)
                    .map(|(_, count)| *count)
            })
            .unwrap_or(0)
    }

    fn grouping_seed_strike(&self, seed_id: &str) {
        if let Ok(mut strikes) = self.grouping_strikes.lock() {
            let count = match &strikes.seed {
                Some((id, count)) if id == seed_id => count + 1,
                _ => 1,
            };
            strikes.seed = Some((seed_id.to_string(), count));
        }
    }

    fn grouping_seed_cleared(&self) {
        if let Ok(mut strikes) = self.grouping_strikes.lock() {
            strikes.seed = None;
        }
    }

    fn grouping_probe_strikes(&self, pass_epoch: u64) -> u32 {
        self.grouping_strikes
            .lock()
            .ok()
            .filter(|strikes| strikes.probe.0 == pass_epoch)
            .map_or(0, |strikes| strikes.probe.1)
    }

    fn grouping_probe_strike(&self, pass_epoch: u64) {
        if let Ok(mut strikes) = self.grouping_strikes.lock() {
            let count = if strikes.probe.0 == pass_epoch {
                strikes.probe.1 + 1
            } else {
                1
            };
            strikes.probe = (pass_epoch, count);
        }
    }

    fn grouping_prune_unit(
        &self,
        state: &GroupingState,
        generation: &str,
    ) -> Result<GroupingStep, String> {
        let (members, stale) = {
            let _guard = self.database_read_guard("Match grouping prune lock is poisoned")?;
            let db = self.database();
            let after = state.cursor.clone();
            let rows: Vec<Value> = surreal_store::run(async move {
                let mut response = db
                    .query(format!(
                        "SELECT * OMIT id FROM {MACHINE_CLUSTER_MEMBER_TABLE} WITH INDEX match_machine_cluster_member_face WHERE face_id > $after ORDER BY face_id ASC LIMIT {PRUNE_PAGE};"
                    ))
                    .bind(("after", after))
                    .await
                    .map_err(|error| format!("query Match grouping members: {error}"))?;
                response
                    .take(0)
                    .map_err(|error| format!("decode Match grouping members: {error}"))
            })?;
            let members = rows
                .iter()
                .map(|row| {
                    decode::<MachineClusterMember>(row)?.ok_or("empty grouping member".to_string())
                })
                .collect::<Result<Vec<_>, String>>()?;
            let minimum_families = state.policy()?.minimum_independent_families as u64;
            let mut stale = self.stale_members_unlocked(&members, generation, minimum_families)?;
            let mut members = members;
            // Each affected group is recounted from all of its members, so one
            // unit handles the stale members of a bounded number of groups and
            // leaves the rest of the page to the next unit.
            let cut = {
                let mut groups = BTreeSet::new();
                stale.iter().position(|member| {
                    groups.insert(member.cluster_id.as_str());
                    groups.len() > PRUNE_GROUPS_PER_UNIT
                })
            };
            if let Some(cut) = cut {
                let first_left = stale[cut].face_id.clone();
                stale.truncate(cut);
                members.retain(|member| member.face_id < first_left);
            }
            (members, stale)
        };
        let mut next = state.clone();
        if members.is_empty() {
            next.phase = "probe".to_string();
            next.cursor.clear();
        } else {
            next.cursor = members[members.len() - 1].face_id.clone();
            next.pass_pruned += stale.len() as u64;
        }
        let _guard = self.mutation_write_guard("Match grouping prune")?;
        // Members and their groups' counts change in one transaction. The
        // rows are read again here, under the guard, so a member that a
        // correction removed meanwhile is not counted out twice.
        let stale_ids = stale
            .iter()
            .map(|member| member.face_id.clone())
            .collect::<Vec<_>>();
        let departures = self.grouping_departure_rows_unlocked(&stale_ids)?;
        if !self.commit_grouping_unit_unlocked(
            state,
            &next,
            departures.upserts,
            departures.deletes,
            departures.counts,
        )? {
            return Ok(GroupingStep::Advanced("stale"));
        }
        Ok(GroupingStep::Advanced("prune"))
    }

    /// A member stays only while it is still an eligible unnamed face.
    /// Members that must leave their group: the face is no longer eligible,
    /// or the group has fallen below the density floor (for example after
    /// most of it was named) and is dissolved, so its remaining faces are
    /// evaluated again like any ungrouped face. A group whose exemplars span
    /// fewer independent families than the floor takes no new face (see
    /// `decide_seed`), so it is dissolved as well instead of staying inert.
    fn stale_members_unlocked(
        &self,
        members: &[MachineClusterMember],
        generation: &str,
        minimum_families: u64,
    ) -> Result<Vec<MachineClusterMember>, String> {
        let cluster_ids = members
            .iter()
            .map(|member| member.cluster_id.as_str())
            .collect::<BTreeSet<_>>();
        let mut batch = LookupBatch::default();
        for cluster_id in &cluster_ids {
            batch.record(MACHINE_CLUSTER_TABLE, cluster_id);
        }
        let mut dissolved = BTreeSet::new();
        for (cluster_id, row) in cluster_ids
            .iter()
            .zip(&self.run_lookup_batch_unlocked(batch)?)
        {
            // A member without its group row is an orphan and leaves as well.
            if decode::<MachineCluster>(row)?.map_or(true, |cluster| {
                let exemplar_families = cluster
                    .exemplar_family_ids
                    .iter()
                    .collect::<BTreeSet<_>>()
                    .len() as u64;
                cluster.family_count < minimum_families || exemplar_families < minimum_families
            }) {
                dissolved.insert(*cluster_id);
            }
        }
        let mut stale = Vec::new();
        for chunk in members.chunks(LOOKUP_CHUNK_STATEMENTS / 6) {
            let mut batch = LookupBatch::default();
            for member in chunk {
                batch.record(FACE_TABLE, &member.face_id);
                batch.record(ASSIGNMENT_TABLE, &member.face_id);
                batch.record(FACE_DISPOSITION_TABLE, &member.face_id);
                let name = batch.bind(member.face_id.as_str());
                batch.rows(format!("SELECT VALUE face_id FROM {CONSTRAINT_TABLE} WITH INDEX match_constraint_face_person WHERE face_id = ${name} LIMIT 1;"));
                let name = batch.bind(member.face_id.as_str());
                batch.rows(format!("SELECT VALUE face_id FROM {TRUSTED_MEMBER_TABLE} WITH INDEX match_trusted_member_face WHERE face_id = ${name} LIMIT 1;"));
                batch.record(EMBEDDING_TABLE, &embedding_id(&member.face_id, generation));
            }
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (index, member) in chunk.iter().enumerate() {
                let base = index * 6;
                let face = decode::<FaceObservation>(&results[base])?;
                let embedding = decode::<FaceEmbedding>(&results[base + 5])?;
                let valid = face.as_ref().is_some_and(|face| {
                    face.face_revision == member.face_revision && face.media_key == member.media_key
                }) && results[base + 1].is_null()
                    && results[base + 2].is_null()
                    && !has_rows(&results[base + 3])
                    && !has_rows(&results[base + 4])
                    && embedding.as_ref().is_some_and(|embedding| {
                        embedding.active && embedding.face_revision == member.face_revision
                    })
                    && !dissolved.contains(member.cluster_id.as_str());
                if !valid {
                    stale.push(member.clone());
                }
            }
        }
        Ok(stale)
    }

    /// Rows that take `face_ids` out of the regenerable grouping tables: the
    /// member and deferral rows that exist now, and for every group a face
    /// leaves, its recomputed row or, when no member remains, the removal of
    /// the group and its similar-group links. Nothing is written here; the
    /// caller puts the rows into its own transaction, with the kept counts,
    /// so a group never keeps a count or an exemplar of a face that left it.
    /// The caller holds the mutation guard.
    ///
    /// Every read is bounded by the number of leaving faces: a group is not
    /// read whole, however large it is.
    pub(super) fn grouping_departure_rows_unlocked(
        &self,
        face_ids: &[String],
    ) -> Result<GroupDepartures, String> {
        let mut out = GroupDepartures::default();
        let unique = face_ids
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let mut leaving: BTreeMap<String, Vec<MachineClusterMember>> = BTreeMap::new();
        for chunk in unique.chunks(LOOKUP_CHUNK_STATEMENTS / 2) {
            let mut batch = LookupBatch::default();
            for face_id in chunk {
                batch.record(MACHINE_CLUSTER_MEMBER_TABLE, face_id);
                batch.record(GROUPING_DEFERRED_TABLE, face_id);
            }
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (index, face_id) in chunk.iter().enumerate() {
                if let Some(member) = decode::<MachineClusterMember>(&results[index * 2])? {
                    out.deletes
                        .push((MACHINE_CLUSTER_MEMBER_TABLE, face_id.clone()));
                    out.counts.grouped_faces -= 1;
                    out.departed.insert(face_id.clone());
                    leaving
                        .entry(member.cluster_id.clone())
                        .or_default()
                        .push(member);
                }
                if !results[index * 2 + 1].is_null() {
                    out.deletes.push((GROUPING_DEFERRED_TABLE, face_id.clone()));
                    out.counts.deferred_faces -= 1;
                    out.departed.insert(face_id.clone());
                }
            }
        }
        let mut removed_links = BTreeSet::new();
        for (cluster_id, gone) in &leaving {
            self.push_group_after_departure_unlocked(
                cluster_id,
                gone,
                &mut removed_links,
                &mut out,
            )?;
        }
        Ok(out)
    }

    fn push_group_after_departure_unlocked(
        &self,
        cluster_id: &str,
        gone: &[MachineClusterMember],
        removed_links: &mut BTreeSet<String>,
        out: &mut GroupDepartures,
    ) -> Result<(), String> {
        let Some(mut cluster) =
            self.get_one_unlocked::<MachineCluster>(MACHINE_CLUSTER_TABLE, cluster_id)?
        else {
            return Ok(());
        };
        let gone_ids = gone
            .iter()
            .map(|member| member.face_id.as_str())
            .collect::<BTreeSet<_>>();
        let contents = gone
            .iter()
            .map(|member| member.scene_content.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        // Is any other member left: one row more than the leaving faces
        // answers that without reading the group.
        let mut batch = LookupBatch::default();
        let key = batch.bind(cluster_id);
        batch.rows(format!(
            "SELECT VALUE face_id FROM {MACHINE_CLUSTER_MEMBER_TABLE} WITH INDEX match_machine_cluster_member_weakest WHERE cluster_id = ${key} LIMIT {};",
            gone.len() + 1
        ));
        let survivor = self.run_lookup_batch_unlocked(batch)?[0]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .find(|face_id| !gone_ids.contains(face_id))
            .map(str::to_string);
        let Some(survivor) = survivor else {
            out.deletes
                .push((MACHINE_CLUSTER_TABLE, cluster_id.to_string()));
            out.counts.groups -= 1;
            let mut batch = LookupBatch::default();
            let low = batch.bind(cluster_id);
            batch.rows(format!("SELECT VALUE link_id FROM {MACHINE_CLUSTER_LINK_TABLE} WITH INDEX match_machine_cluster_link_low WHERE cluster_low = ${low} LIMIT {GROUP_LINK_REMOVAL_LIMIT};"));
            let high = batch.bind(cluster_id);
            batch.rows(format!("SELECT VALUE link_id FROM {MACHINE_CLUSTER_LINK_TABLE} WITH INDEX match_machine_cluster_link_high WHERE cluster_high = ${high} LIMIT {GROUP_LINK_REMOVAL_LIMIT};"));
            for rows in self.run_lookup_batch_unlocked(batch)? {
                for link_id in rows
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    // Two groups emptied together share their link once.
                    if removed_links.insert(link_id.to_string()) {
                        out.deletes
                            .push((MACHINE_CLUSTER_LINK_TABLE, link_id.to_string()));
                        out.counts.similar_group_links -= 1;
                    }
                }
            }
            return Ok(());
        };
        // A media file and a density family are shared only by members of
        // the same content, so the same-content rows of each leaving face
        // decide whether its media and its family are still represented.
        // Above the row limit nothing can be proven and nothing is deducted.
        #[derive(Deserialize)]
        struct SameContent {
            face_id: String,
            media_key: String,
            family_id: String,
        }
        let mut lost_media = 0_u64;
        let mut lost_families = 0_u64;
        for part in contents.chunks(LOOKUP_CHUNK_STATEMENTS) {
            let mut batch = LookupBatch::default();
            for content in part {
                let key = batch.bind(cluster_id);
                let content = batch.bind(*content);
                batch.rows(format!("SELECT face_id, media_key, family_id FROM {MACHINE_CLUSTER_MEMBER_TABLE} WITH INDEX match_machine_cluster_member_scene WHERE cluster_id = ${key} AND scene_content = ${content} LIMIT {};", SCENE_ROW_LIMIT + 1));
            }
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (content, rows) in part.iter().zip(&results) {
                let rows = decode_rows::<SameContent>(rows)?;
                if rows.len() > SCENE_ROW_LIMIT {
                    continue;
                }
                let staying = rows
                    .iter()
                    .filter(|row| !gone_ids.contains(row.face_id.as_str()))
                    .collect::<Vec<_>>();
                let of_content = gone
                    .iter()
                    .filter(|member| member.scene_content == *content)
                    .collect::<Vec<_>>();
                lost_media += of_content
                    .iter()
                    .map(|member| member.media_key.as_str())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .filter(|media| !staying.iter().any(|row| row.media_key == *media))
                    .count() as u64;
                lost_families += of_content
                    .iter()
                    .map(|member| member.family_id.as_str())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .filter(|family| !staying.iter().any(|row| row.family_id == *family))
                    .count() as u64;
            }
        }
        cluster.face_count = cluster.face_count.saturating_sub(gone.len() as u64).max(1);
        cluster.media_count = cluster.media_count.saturating_sub(lost_media).max(1);
        cluster.family_count = cluster.family_count.saturating_sub(lost_families).max(1);
        let mut exemplars = cluster
            .exemplar_face_ids
            .iter()
            .zip(&cluster.exemplar_family_ids)
            .filter(|(face_id, _)| !gone_ids.contains(face_id.as_str()))
            .map(|(face_id, family_id)| (face_id.clone(), family_id.clone()))
            .collect::<Vec<_>>();
        let policy = GroupingPolicy::with_link_similarity(
            GroupingPreset::parse(&cluster.preset)?,
            cluster.link_similarity_hundredths,
        )?;
        let exemplar_families = |exemplars: &[(String, String)]| {
            exemplars
                .iter()
                .map(|(_, family)| family.as_str())
                .collect::<BTreeSet<_>>()
                .len()
        };
        if exemplar_families(&exemplars) < policy.minimum_independent_families {
            // The group lost exemplars. Without enough of them it would take
            // no new face, so members of other families take their place:
            // a bounded sample in content order, strongest agreement first.
            #[derive(Deserialize)]
            struct Sample {
                face_id: String,
                family_id: String,
                similarity: f32,
            }
            let mut batch = LookupBatch::default();
            let key = batch.bind(cluster_id);
            batch.rows(format!("SELECT face_id, family_id, similarity FROM {MACHINE_CLUSTER_MEMBER_TABLE} WITH INDEX match_machine_cluster_member_scene WHERE cluster_id = ${key} LIMIT {EXEMPLAR_SAMPLE};"));
            let mut sample = decode_rows::<Sample>(&self.run_lookup_batch_unlocked(batch)?[0])?;
            sample.retain(|row| !gone_ids.contains(row.face_id.as_str()));
            sample.sort_by(|left, right| {
                right
                    .similarity
                    .total_cmp(&left.similarity)
                    .then_with(|| left.face_id.cmp(&right.face_id))
            });
            for row in sample {
                if exemplars.len() >= policy.exemplars_per_group {
                    break;
                }
                if !exemplars.iter().any(|(_, family)| *family == row.family_id) {
                    exemplars.push((row.face_id, row.family_id));
                }
            }
        }
        if gone_ids.contains(cluster.cover_face_id.as_str()) {
            cluster.cover_face_id = exemplars
                .first()
                .map_or(survivor, |(face_id, _)| face_id.clone());
        }
        cluster.exemplar_face_ids = exemplars
            .iter()
            .map(|(face_id, _)| face_id.clone())
            .collect();
        cluster.exemplar_family_ids = exemplars.into_iter().map(|(_, family)| family).collect();
        cluster.updated_at = now();
        out.upserts.push((
            MACHINE_CLUSTER_TABLE,
            cluster_id.to_string(),
            to_row(&cluster)?,
        ));
        Ok(())
    }

    /// Bare vector-index neighbours with exact cosine. The generation and
    /// active filters run after the index query because a filtered kNN can
    /// drop qualifying neighbours on the pinned engine.
    fn grouping_neighbours_unlocked(
        &self,
        query: &[f32],
        generation: &str,
        candidate_k: usize,
    ) -> Result<Vec<(FaceEmbedding, f32)>, String> {
        self.grouping_neighbours_raw_unlocked(query, generation, candidate_k)
            .map(|(neighbours, _)| neighbours)
    }

    /// Current-generation neighbours, exact-scored, plus the number of rows
    /// the index returned before any row was filtered out here.
    fn grouping_neighbours_raw_unlocked(
        &self,
        query: &[f32],
        generation: &str,
        candidate_k: usize,
    ) -> Result<(Vec<(FaceEmbedding, f32)>, usize), String> {
        crate::match_benchmark::note_index_query();
        validate_vector(query)?;
        let candidate_k = candidate_k.clamp(1, 1000);
        let ef = strict_hnsw_ef_search(candidate_k);
        let sql = format!(
            "SELECT * OMIT id FROM {EMBEDDING_TABLE} WITH INDEX {EMBEDDING_INDEX} WHERE vector <|{candidate_k},{ef}|> $query;"
        );
        let db = self.database();
        let owned = query.to_vec();
        let rows: Vec<Value> = surreal_store::run(async move {
            let mut response = db
                .query(sql)
                .bind(("query", owned))
                .await
                .map_err(|error| format!("query Match grouping neighbours: {error}"))?;
            response
                .take(0)
                .map_err(|error| format!("decode Match grouping neighbours: {error}"))
        })?;
        #[cfg(test)]
        let omitted = self.grouping_neighbour_omissions.lock().unwrap().clone();
        let returned_rows = rows.len();
        let mut neighbours = Vec::with_capacity(rows.len());
        for row in rows {
            let embedding: FaceEmbedding = serde_json::from_value(row)
                .map_err(|error| format!("decode Match grouping neighbour: {error}"))?;
            if !embedding.active
                || embedding.model_generation != generation
                || embedding.schema_generation != MATCH_SCHEMA_GENERATION
            {
                continue;
            }
            #[cfg(test)]
            if omitted.contains(&embedding.face_id) {
                continue;
            }
            let score = exact_cosine(query, &embedding.vector)?;
            neighbours.push((embedding, score));
        }
        neighbours.sort_by(|left, right| {
            right
                .1
                .total_cmp(&left.1)
                .then_with(|| left.0.face_id.cmp(&right.0.face_id))
        });
        Ok((neighbours, returned_rows))
    }

    /// Batched equivalent of the explicit unnamed-review eligibility adapter
    /// plus the face-size floor and the scene identity used for exclusion.
    /// The canonical current job asset of each media key: newest
    /// `updated_at`, then smallest `asset_id` (`CANONICAL_JOB_ASSET_TIE_BREAK`).
    /// The ordered form of this lookup makes SurrealDB 3.2.4 read the
    /// composite `match_job_asset_media` index backwards, about 6 ms per key
    /// even for a single row; on a real library that held one seed unit near
    /// 1.3 s (WP-089). A forward read of the key's few rows, with the same
    /// choice made here, costs about 0.2 ms per key. A key that fills the
    /// bound is read again with the ordered query, so the answer never
    /// depends on the bound.
    fn current_job_assets_unlocked(
        &self,
        media_keys: &[String],
    ) -> Result<HashMap<String, JobAsset>, String> {
        let mut current = HashMap::new();
        let mut crowded = Vec::new();
        for chunk in media_keys.chunks(LOOKUP_CHUNK_STATEMENTS) {
            let mut batch = LookupBatch::default();
            for media_key in chunk {
                let name = batch.bind(media_key.as_str());
                batch.rows(format!("SELECT * OMIT id FROM {JOB_ASSET_TABLE} WITH INDEX match_job_asset_media WHERE media_key = ${name} LIMIT {SOURCE_ROW_LIMIT};"));
            }
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (media_key, rows) in chunk.iter().zip(&results) {
                let rows = decode_rows::<JobAsset>(rows)?;
                if rows.len() >= SOURCE_ROW_LIMIT {
                    crowded.push(media_key.clone());
                    continue;
                }
                let newest = rows
                    .into_iter()
                    .filter(|asset| asset.media_key == *media_key)
                    .reduce(|best, asset| {
                        if canonical_job_asset_first(&asset, &best) {
                            asset
                        } else {
                            best
                        }
                    });
                if let Some(asset) = newest {
                    current.insert(media_key.clone(), asset);
                }
            }
        }
        for chunk in crowded.chunks(LOOKUP_CHUNK_STATEMENTS) {
            let mut batch = LookupBatch::default();
            for media_key in chunk {
                let name = batch.bind(media_key.as_str());
                batch.rows(format!("SELECT * OMIT id FROM {JOB_ASSET_TABLE} WITH INDEX match_job_asset_media WHERE media_key = ${name} ORDER BY {CANONICAL_JOB_ASSET_TIE_BREAK} LIMIT 1;"));
            }
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (media_key, rows) in chunk.iter().zip(&results) {
                if let Some(asset) = decode_rows::<JobAsset>(rows)?.into_iter().next() {
                    current.insert(media_key.clone(), asset);
                }
            }
        }
        Ok(current)
    }

    pub(crate) fn grouping_faces_unlocked(
        &self,
        face_ids: &[String],
        generation: &str,
        policy: &GroupingPolicy,
        known_embeddings: &mut HashMap<String, FaceEmbedding>,
        tracks: &mut TrackSceneCache,
    ) -> Result<HashMap<String, FaceVerdict>, String> {
        let mut verdicts = HashMap::new();
        let mut survivors: Vec<(FaceObservation, FaceEmbedding)> = Vec::new();
        for chunk in face_ids.chunks(LOOKUP_CHUNK_STATEMENTS / 6) {
            let mut batch = LookupBatch::default();
            for face_id in chunk {
                batch.record(FACE_TABLE, face_id);
                batch.record(ASSIGNMENT_TABLE, face_id);
                let name = batch.bind(face_id.as_str());
                batch.rows(format!("SELECT VALUE face_id FROM {CONSTRAINT_TABLE} WITH INDEX match_constraint_face_person WHERE face_id = ${name} LIMIT 1;"));
                let name = batch.bind(face_id.as_str());
                batch.rows(format!("SELECT VALUE face_id FROM {TRUSTED_MEMBER_TABLE} WITH INDEX match_trusted_member_face WHERE face_id = ${name} LIMIT 1;"));
                batch.record(FACE_DISPOSITION_TABLE, face_id);
                batch.record(EMBEDDING_TABLE, &embedding_id(face_id, generation));
            }
            debug_assert!(batch.len() <= LOOKUP_CHUNK_STATEMENTS);
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (index, face_id) in chunk.iter().enumerate() {
                let base = index * 6;
                let reject = |verdicts: &mut HashMap<String, FaceVerdict>, reason| {
                    verdicts.insert(face_id.clone(), FaceVerdict::Ineligible(reason));
                };
                let Some(face) = decode::<FaceObservation>(&results[base])? else {
                    reject(&mut verdicts, "face_missing");
                    continue;
                };
                if !results[base + 1].is_null() {
                    reject(&mut verdicts, "already_assigned");
                    continue;
                }
                if has_rows(&results[base + 2]) {
                    reject(&mut verdicts, "person_cannot_link");
                    continue;
                }
                if has_rows(&results[base + 3]) {
                    reject(&mut verdicts, "trusted_identity_evidence");
                    continue;
                }
                if !results[base + 4].is_null() {
                    reject(&mut verdicts, "face_disposition");
                    continue;
                }
                if !face.alignment_valid
                    || !face.quality.is_finite()
                    || face.quality < policy.minimum_quality
                {
                    reject(&mut verdicts, "quality_or_alignment");
                    continue;
                }
                let side = match (
                    face.source_width,
                    face.source_height,
                    face.bounds_normalized.as_slice(),
                ) {
                    (Some(width), Some(height), [_, _, w, h]) => {
                        Some((w * width as f32).min(h * height as f32))
                    }
                    _ => None,
                };
                let Some(side) = side.filter(|side| side.is_finite()) else {
                    reject(&mut verdicts, "face_size_unknown");
                    continue;
                };
                if side < policy.minimum_face_side_px as f32 {
                    reject(&mut verdicts, "face_below_size_floor");
                    continue;
                }
                let embedding = match known_embeddings.remove(face_id) {
                    Some(embedding) => Some(embedding),
                    None => decode::<FaceEmbedding>(&results[base + 5])?,
                };
                let Some(embedding) = embedding else {
                    reject(&mut verdicts, "embedding_missing");
                    continue;
                };
                survivors.push((face, embedding));
            }
        }
        // Current-source and video evidence in one more round trip.
        let media_keys = survivors
            .iter()
            .map(|(face, _)| face.media_key.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let assets = self.current_job_assets_unlocked(&media_keys)?;
        let video_ids = survivors
            .iter()
            .filter_map(|(face, _)| face.face_id.strip_prefix("video-face-"))
            .map(str::to_string)
            .collect::<Vec<_>>();
        let mut observations: HashMap<String, StoredVideoObservation> = HashMap::new();
        for chunk in video_ids.chunks(LOOKUP_CHUNK_STATEMENTS) {
            let mut batch = LookupBatch::default();
            for observation_id in chunk {
                batch.record(video::VIDEO_OBSERVATION_TABLE, observation_id);
            }
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (observation_id, row) in chunk.iter().zip(&results) {
                if let Some(observation) = decode::<StoredVideoObservation>(row)? {
                    observations.insert(observation_id.clone(), observation);
                }
            }
        }
        for (face, embedding) in survivors {
            let face_id = face.face_id.clone();
            let mut reject = |reason| {
                verdicts.insert(face_id.clone(), FaceVerdict::Ineligible(reason));
            };
            let Some(asset) = assets.get(&face.media_key) else {
                reject("current_source_missing");
                continue;
            };
            if !embedding.active
                || embedding.face_id != face.face_id
                || embedding.media_fingerprint != face.media_fingerprint
                || embedding.face_revision != face.face_revision
                || embedding.schema_generation != face.schema_generation
                || embedding.schema_generation != MATCH_SCHEMA_GENERATION
                || embedding.model_generation != generation
                || asset.job_id != embedding.job_id
                || asset.media_fingerprint != face.media_fingerprint
                || asset.model_generation != generation
                || asset.schema_generation != face.schema_generation
            {
                reject("stale_embedding_or_source");
                continue;
            }
            let Some(content) = canonical_media_sha256(&face.media_fingerprint) else {
                reject("stale_embedding_or_source");
                continue;
            };
            let (family_id, scene) = if let Some(observation_id) =
                face.face_id.strip_prefix("video-face-")
            {
                let Some(observation) = observations.get(observation_id) else {
                    reject("video_observation_missing");
                    continue;
                };
                if observation.observation().is_err()
                    || !observation.exemplar
                    || observation.face_id != face.face_id
                    || observation.media_key != face.media_key
                    || observation.media_fingerprint != face.media_fingerprint
                {
                    reject("not_current_video_exemplar");
                    continue;
                }
                let track = match tracks.scenes.get(&observation.track_id) {
                    Some(track) => track.clone(),
                    None if tracks.invalid.contains(&observation.track_id) => {
                        reject("video_track_invalid");
                        continue;
                    }
                    None => {
                        if tracks.budget == 0 {
                            return Err(TRACK_WARMUP.to_string());
                        }
                        tracks.budget -= 1;
                        let loaded = self
                            .video_track_scene_unlocked(&observation.track_id)
                            .and_then(|(family_id, snapshot)| {
                                Ok(TrackScene {
                                    family_id,
                                    stream: snapshot.stream_index,
                                    start_ms: snapshot
                                        .start
                                        .playback_milliseconds(snapshot.playback_origin)?,
                                    end_ms: snapshot
                                        .end
                                        .playback_milliseconds(snapshot.playback_origin)?,
                                    closed: snapshot.closed,
                                })
                            });
                        let track = match loaded {
                            Ok(track) => track,
                            Err(error) if transient_database_error(&error) => return Err(error),
                            // An inconsistent track is that face's problem only.
                            Err(_) => {
                                tracks.invalid.insert(observation.track_id.clone());
                                reject("video_track_invalid");
                                continue;
                            }
                        };
                        tracks
                            .scenes
                            .insert(observation.track_id.clone(), track.clone());
                        track
                    }
                };
                // A track that is still being followed has no final time
                // range yet: it could later overlap a face it was grouped
                // with. Its faces wait until tracking has finished.
                if !track.closed {
                    reject(REASON_TRACK_OPEN);
                    continue;
                }
                (
                    track.family_id.clone(),
                    GroupingScene {
                        kind: SceneKind::Video,
                        content: content.to_string(),
                        slot: track.family_id,
                        stream: track.stream,
                        start_ms: track.start_ms,
                        end_ms: track.end_ms,
                    },
                )
            } else {
                (
                    format!("image-content:{content}"),
                    GroupingScene {
                        kind: SceneKind::Still,
                        content: content.to_string(),
                        slot: face.source_index.to_string(),
                        stream: 0,
                        start_ms: 0,
                        end_ms: 0,
                    },
                )
            };
            let Ok(vector) = IdentityVector::from_persisted(embedding.vector, generation) else {
                reject("invalid_embedding_vector");
                continue;
            };
            verdicts.insert(
                face.face_id.clone(),
                FaceVerdict::Eligible(Box::new(GroupingFace {
                    face_id: face.face_id,
                    media_key: face.media_key,
                    family_id,
                    scene,
                    quality: face.quality,
                    face_revision: face.face_revision,
                    vector,
                })),
            );
        }
        Ok(verdicts)
    }

    /// Seed plus its eligible neighbours at or above `floor`, independent of
    /// any group table. Shared by the durable pass and the dry run.
    pub(crate) fn grouping_seed_material_unlocked(
        &self,
        seed_id: &str,
        generation: &str,
        policy: &GroupingPolicy,
        floor: f32,
        tracks: &mut TrackSceneCache,
    ) -> Result<Result<(GroupingFace, Vec<(GroupingFace, f32)>), &'static str>, String> {
        let mut known = HashMap::new();
        let mut verdicts = self.grouping_faces_unlocked(
            &[seed_id.to_string()],
            generation,
            policy,
            &mut known,
            tracks,
        )?;
        let seed = match verdicts.remove(seed_id) {
            Some(FaceVerdict::Eligible(seed)) => *seed,
            Some(FaceVerdict::Ineligible(reason)) => return Ok(Err(reason)),
            None => return Ok(Err("face_missing")),
        };
        let neighbours = self.grouping_neighbours_unlocked(
            seed.vector.values(),
            generation,
            policy.candidate_k(),
        )?;
        // Every returned row at or above the floor is checked for eligibility
        // and the per-seed limit is applied afterwards. Cutting first would
        // let named, ignored or low-quality neighbours crowd out the faces
        // and groups the seed can actually reach.
        let mut scores = HashMap::new();
        let mut ids = Vec::new();
        for (embedding, score) in neighbours {
            if embedding.face_id == seed.face_id || score < floor {
                continue;
            }
            scores.insert(embedding.face_id.clone(), score);
            ids.push(embedding.face_id.clone());
            known.insert(embedding.face_id.clone(), embedding);
        }
        let mut verdicts =
            self.grouping_faces_unlocked(&ids, generation, policy, &mut known, tracks)?;
        let mut eligible = Vec::new();
        for id in ids {
            if eligible.len() == policy.neighbours_per_seed {
                break;
            }
            if let Some(FaceVerdict::Eligible(face)) = verdicts.remove(&id) {
                let score = scores[&id];
                eligible.push((*face, score));
            }
        }
        Ok(Ok((seed, eligible)))
    }

    /// Existing groups reached by the seed through neighbours or through a
    /// byte-identical duplicate counterpart, with validated exemplars.
    fn grouping_candidates_unlocked(
        &self,
        seed: &GroupingFace,
        neighbours: &[(GroupingFace, f32)],
        generation: &str,
    ) -> Result<
        (
            Vec<GroupCandidate>,
            HashMap<String, MachineCluster>,
            HashSet<String>,
        ),
        String,
    > {
        let mut batch = LookupBatch::default();
        for (face, _) in neighbours {
            batch.record(MACHINE_CLUSTER_MEMBER_TABLE, &face.face_id);
        }
        let content = batch.bind(seed.scene.content.as_str());
        let slot = batch.bind(seed.scene.slot.as_str());
        batch.rows(format!("SELECT VALUE cluster_id FROM {MACHINE_CLUSTER_MEMBER_TABLE} WITH INDEX match_machine_cluster_member_content WHERE scene_content = ${content} AND scene_slot = ${slot} LIMIT {CANDIDATE_GROUP_LIMIT};"));
        let results = self.run_lookup_batch_unlocked(batch)?;
        let mut grouped_faces = HashSet::new();
        let mut order: Vec<(String, f32)> = Vec::new();
        for ((face, score), row) in neighbours.iter().zip(&results) {
            if let Some(member) = decode::<MachineClusterMember>(row)? {
                grouped_faces.insert(face.face_id.clone());
                match order.iter_mut().find(|(id, _)| *id == member.cluster_id) {
                    Some(entry) => entry.1 = entry.1.max(*score),
                    None => order.push((member.cluster_id, *score)),
                }
            }
        }
        for cluster in results[neighbours.len()]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !order.iter().any(|(id, _)| id == cluster) {
                order.push((cluster.to_string(), 1.0));
            }
        }
        order.sort_by(|left, right| {
            right
                .1
                .total_cmp(&left.1)
                .then_with(|| left.0.cmp(&right.0))
        });
        order.truncate(CANDIDATE_GROUP_LIMIT);
        if order.is_empty() {
            return Ok((Vec::new(), HashMap::new(), grouped_faces));
        }
        let mut batch = LookupBatch::default();
        for (cluster_id, _) in &order {
            batch.record(MACHINE_CLUSTER_TABLE, cluster_id);
            let cluster = batch.bind(cluster_id.as_str());
            let content = batch.bind(seed.scene.content.as_str());
            batch.rows(format!("SELECT * OMIT id FROM {MACHINE_CLUSTER_MEMBER_TABLE} WITH INDEX match_machine_cluster_member_scene WHERE cluster_id = ${cluster} AND scene_content = ${content} LIMIT {};", SCENE_ROW_LIMIT + 1));
        }
        let results = self.run_lookup_batch_unlocked(batch)?;
        let mut clusters = HashMap::new();
        let mut conflicts = HashMap::new();
        for (index, (cluster_id, _)) in order.iter().enumerate() {
            let Some(cluster) = decode::<MachineCluster>(&results[index * 2])? else {
                continue;
            };
            let same_content = decode_rows::<MachineClusterMember>(&results[index * 2 + 1])?;
            let mut conflict = same_content.len() > SCENE_ROW_LIMIT;
            for member in &same_content {
                conflict |= member.scene()?.conflicts(&seed.scene);
            }
            conflicts.insert(cluster_id.clone(), (conflict, same_content));
            clusters.insert(cluster_id.clone(), cluster);
        }
        let mut batch = LookupBatch::default();
        let mut wanted = Vec::new();
        for (cluster_id, _) in &order {
            let Some(cluster) = clusters.get(cluster_id) else {
                continue;
            };
            for face_id in &cluster.exemplar_face_ids {
                batch.record(MACHINE_CLUSTER_MEMBER_TABLE, face_id);
                batch.record(EMBEDDING_TABLE, &embedding_id(face_id, generation));
                wanted.push((cluster_id.clone(), face_id.clone()));
            }
        }
        let results = self.run_lookup_batch_unlocked(batch)?;
        let mut exemplars: HashMap<String, Vec<GroupingFace>> = HashMap::new();
        let mut unusable = HashSet::new();
        for (index, (cluster_id, face_id)) in wanted.iter().enumerate() {
            let member = decode::<MachineClusterMember>(&results[index * 2])?;
            let embedding = decode::<FaceEmbedding>(&results[index * 2 + 1])?;
            let face = match (member, embedding) {
                (Some(member), Some(embedding))
                    if member.cluster_id == *cluster_id
                        && embedding.active
                        && embedding.model_generation == generation
                        && embedding.face_revision == member.face_revision =>
                {
                    IdentityVector::from_persisted(embedding.vector, generation)
                        .ok()
                        .map(|vector| {
                            Ok::<_, String>(GroupingFace {
                                face_id: face_id.clone(),
                                media_key: member.media_key.clone(),
                                family_id: member.family_id.clone(),
                                scene: member.scene()?,
                                quality: 1.0,
                                face_revision: member.face_revision,
                                vector,
                            })
                        })
                        .transpose()?
                }
                _ => None,
            };
            match face {
                Some(face) => exemplars.entry(cluster_id.clone()).or_default().push(face),
                None => {
                    unusable.insert(cluster_id.clone());
                }
            }
        }
        let mut candidates = Vec::new();
        for (cluster_id, _) in &order {
            if !clusters.contains_key(cluster_id) {
                continue;
            }
            let conflict = conflicts
                .get(cluster_id)
                .is_some_and(|(conflict, _)| *conflict);
            candidates.push(GroupCandidate {
                cluster_id: cluster_id.clone(),
                exemplars: if unusable.contains(cluster_id) {
                    Vec::new()
                } else {
                    exemplars.remove(cluster_id).unwrap_or_default()
                },
                conflicts: conflict,
            });
        }
        Ok((candidates, clusters, grouped_faces))
    }

    fn grouping_scan_page_unlocked(
        &self,
        after: &str,
        generation: &str,
    ) -> Result<(Vec<(String, u64)>, usize, Option<String>), String> {
        let db = self.database();
        let after = after.to_string();
        let rows: Vec<Value> = surreal_store::run(async move {
            let mut response = db
                .query(format!(
                    "SELECT face_id, face_revision, model_generation, schema_generation, active FROM {EMBEDDING_TABLE} WITH INDEX match_embedding_face_generation WHERE face_id > $after ORDER BY face_id ASC LIMIT {SCAN_PAGE};"
                ))
                .bind(("after", after))
                .await
                .map_err(|error| format!("query Match grouping scan: {error}"))?;
            response
                .take(0)
                .map_err(|error| format!("decode Match grouping scan: {error}"))
        })?;
        let ids = rows
            .iter()
            .map(|row| required_string(row, "face_id"))
            .collect::<Result<Vec<_>, _>>()?;
        let keep = scan_page_keep(&ids, SCAN_PAGE);
        let last = keep.checked_sub(1).map(|index| ids[index].clone());
        let mut current = Vec::new();
        for row in &rows[..keep] {
            if row.get("active").and_then(Value::as_bool) == Some(true)
                && row.get("model_generation").and_then(Value::as_str) == Some(generation)
                && row.get("schema_generation").and_then(Value::as_str)
                    == Some(MATCH_SCHEMA_GENERATION)
            {
                current.push((
                    required_string(row, "face_id")?,
                    row.get("face_revision")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                ));
            }
        }
        // Rows consumed, for scan progress: the deferred last face is not counted.
        Ok((current, keep, last))
    }

    /// Faces of one scan page that still need a grouping decision.
    fn grouping_pending_seeds_unlocked(
        &self,
        page: &[(String, u64)],
        state: &GroupingState,
        policy: &GroupingPolicy,
    ) -> Result<Vec<String>, String> {
        let mut pending = Vec::new();
        for chunk in page.chunks(LOOKUP_CHUNK_STATEMENTS / 4) {
            let mut batch = LookupBatch::default();
            for (face_id, _) in chunk {
                batch.record(MACHINE_CLUSTER_MEMBER_TABLE, face_id);
                batch.record(GROUPING_DEFERRED_TABLE, face_id);
                batch.record(ASSIGNMENT_TABLE, face_id);
                batch.record(FACE_DISPOSITION_TABLE, face_id);
            }
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (index, (face_id, face_revision)) in chunk.iter().enumerate() {
                let base = index * 4;
                if !results[base].is_null()
                    || !results[base + 2].is_null()
                    || !results[base + 3].is_null()
                {
                    continue;
                }
                let retry = match decode::<GroupingDeferred>(&results[base + 1])? {
                    None => true,
                    Some(deferred) => match deferred.reason.as_str() {
                        // Sparse and ambiguous faces are tried again by later
                        // passes, a bounded number of times: a group may have
                        // formed, been named, or been dissolved since.
                        REASON_DENSITY | REASON_AMBIGUOUS => {
                            deferred.epoch < state.pass_epoch
                                && deferred.attempts < policy.deferred_retry_limit
                        }
                        REASON_BELOW_FLOOR => deferred.face_revision != *face_revision,
                        // A correction removes this record, and re-analysis
                        // changes the revision; otherwise the same bound holds.
                        REASON_INELIGIBLE => {
                            deferred.face_revision != *face_revision
                                || (deferred.epoch < state.pass_epoch
                                    && deferred.attempts < policy.deferred_retry_limit)
                        }
                        _ => false,
                    },
                };
                if retry {
                    pending.push(face_id.clone());
                }
            }
        }
        Ok(pending)
    }

    fn grouping_seed_unit(
        &self,
        state: &GroupingState,
        generation: &str,
        policy: &GroupingPolicy,
        cache: &mut GroupingRunCache,
    ) -> Result<GroupingStep, String> {
        if cache.pending.is_empty() {
            let (pending, raw, last) = {
                let _guard = self.database_read_guard("Match grouping scan lock is poisoned")?;
                let (page, raw, last) =
                    self.grouping_scan_page_unlocked(&state.cursor, generation)?;
                (
                    self.grouping_pending_seeds_unlocked(&page, state, policy)?,
                    raw,
                    last,
                )
            };
            let Some(last) = last else {
                let mut next = state.clone();
                next.phase = "idle".to_string();
                next.cursor.clear();
                next.passes_completed += 1;
                let _guard = self.mutation_write_guard("Match grouping pass end")?;
                self.commit_grouping_unit_unlocked(
                    state,
                    &next,
                    Vec::new(),
                    Vec::new(),
                    GroupingCountDelta::default(),
                )?;
                cache.clear();
                return Ok(GroupingStep::Advanced("pass_complete"));
            };
            if pending.is_empty() {
                let mut next = state.clone();
                next.cursor = last;
                next.pass_scanned += raw as u64;
                let _guard = self.mutation_write_guard("Match grouping scan")?;
                self.commit_grouping_unit_unlocked(
                    state,
                    &next,
                    Vec::new(),
                    Vec::new(),
                    GroupingCountDelta::default(),
                )?;
                return Ok(GroupingStep::Advanced("scan"));
            }
            cache.pending = pending.into();
            cache.page_last = Some(last);
            cache.page_len = raw as u64;
            return Ok(GroupingStep::Advanced("scan"));
        }
        let seed_id = cache.pending.pop_front().expect("pending seed");
        let quarantine = self.grouping_seed_strikes(&seed_id) >= SEED_FAILURE_LIMIT;
        cache.tracks.budget = TRACK_LOADS_PER_UNIT;
        let outcome =
            self.grouping_process_seed(state, generation, policy, &seed_id, quarantine, cache);
        match outcome {
            Ok(step) => {
                // A repeated write-time retry counts like a failure so a seed
                // can never spin without a durable outcome.
                if step == GroupingStep::Advanced("retry") {
                    self.grouping_seed_strike(&seed_id);
                } else {
                    self.grouping_seed_cleared();
                }
                cache.tracks.seed_finished();
                Ok(step)
            }
            // The seed needs more video tracks than one unit may read. What
            // was read is cached, so the next unit of this seed gets further.
            Err(error) if error == TRACK_WARMUP => {
                cache.pending.push_front(seed_id);
                Ok(GroupingStep::Advanced("warm"))
            }
            Err(error) => {
                // A busy or unavailable database says nothing about the
                // face. A unit that ran out of its own time does: after the
                // limit the seed is recorded as failed instead of stopping
                // every later pass at the same face.
                if !transient_database_error(&error) || seed_unit_overran(&error) {
                    self.grouping_seed_strike(&seed_id);
                }
                cache.pending.push_front(seed_id);
                Err(error)
            }
        }
    }

    fn grouping_process_seed(
        &self,
        state: &GroupingState,
        generation: &str,
        policy: &GroupingPolicy,
        seed_id: &str,
        quarantine: bool,
        cache: &mut GroupingRunCache,
    ) -> Result<GroupingStep, String> {
        let page_done = cache.pending.is_empty();
        let mut next = state.clone();
        next.cursor = if page_done {
            cache
                .page_last
                .clone()
                .unwrap_or_else(|| seed_id.to_string())
        } else {
            seed_id.to_string()
        };
        if page_done {
            next.pass_scanned += cache.page_len;
        }
        next.pass_seeds += 1;

        enum Plan {
            Skip,
            Record(&'static str),
            Decision(
                GroupingFace,
                SeedDecision,
                HashMap<String, MachineCluster>,
                Vec<MachineClusterMember>,
            ),
        }
        let (plan, prior) = {
            let _guard = self.database_read_guard("Match grouping seed lock is poisoned")?;
            let mut batch = LookupBatch::default();
            batch.record(MACHINE_CLUSTER_MEMBER_TABLE, seed_id);
            batch.record(GROUPING_DEFERRED_TABLE, seed_id);
            let results = self.run_lookup_batch_unlocked(batch)?;
            let prior = decode::<GroupingDeferred>(&results[1])?;
            if !results[0].is_null() {
                (Plan::Skip, prior)
            } else if quarantine {
                (Plan::Record("seed_failed"), prior)
            } else {
                match self.grouping_seed_material_unlocked(
                    seed_id,
                    generation,
                    policy,
                    policy.link_similarity,
                    &mut cache.tracks,
                )? {
                    Err(
                        "already_assigned" | "face_disposition" | "face_missing"
                        | REASON_TRACK_OPEN,
                    ) => (Plan::Skip, prior),
                    Err(reason) => (Plan::Record(reason), prior),
                    Ok((seed, neighbours)) => {
                        let (groups, clusters, grouped) =
                            self.grouping_candidates_unlocked(&seed, &neighbours, generation)?;
                        let ungrouped = neighbours
                            .iter()
                            .filter(|(face, _)| !grouped.contains(&face.face_id))
                            .map(|(face, _)| face.clone())
                            .collect::<Vec<_>>();
                        let decision = decide_seed(policy, &seed, &ungrouped, &groups)?;
                        // Same-content members of the joined group decide the
                        // media and family increments.
                        let same_content = match &decision {
                            SeedDecision::Join { cluster_id, .. } => {
                                self.same_content_members_unlocked(cluster_id, &seed.scene.content)?
                            }
                            _ => Vec::new(),
                        };
                        (
                            Plan::Decision(seed, decision, clusters, same_content),
                            prior,
                        )
                    }
                }
            }
        };

        let stamp = now();
        // `listed_media_key` puts an eligible but ungrouped face on the
        // ungrouped-media page; it stays empty for every other record.
        let deferred_row = |reason: &str,
                            attempts: u32,
                            face_revision: u64,
                            listed_media_key: &str|
         -> Result<Value, String> {
            to_row(&GroupingDeferred {
                face_id: seed_id.to_string(),
                reason: reason.to_string(),
                attempts,
                epoch: state.pass_epoch,
                face_revision,
                listed_media_key: listed_media_key.to_string(),
                updated_at: stamp.clone(),
            })
        };
        let _guard = self.mutation_write_guard("Match grouping seed")?;
        // The deferral record as it is now, under the guard: a correction
        // may have removed the one this unit read. It decides the attempt
        // count and whether writing or deleting it changes the kept count.
        let prior =
            match self.get_one_unlocked::<GroupingDeferred>(GROUPING_DEFERRED_TABLE, seed_id) {
                Ok(row) => row,
                // A quarantined seed is recorded even when its rows cannot be read.
                Err(_) if quarantine => prior,
                Err(error) => return Err(error),
            };
        let new_deferral = GroupingCountDelta {
            deferred_faces: i64::from(prior.is_none()),
            ..GroupingCountDelta::default()
        };
        let label = match plan {
            Plan::Skip => {
                if !self.commit_grouping_unit_unlocked(
                    state,
                    &next,
                    Vec::new(),
                    Vec::new(),
                    GroupingCountDelta::default(),
                )? {
                    cache.clear();
                    return Ok(GroupingStep::Advanced("stale"));
                }
                "skip"
            }
            Plan::Record(reason) => {
                next.pass_ineligible += 1;
                // A face row that cannot be read is exactly what quarantine is
                // for, so its failure must not stop the record being written.
                let revision = self
                    .get_one_unlocked::<FaceObservation>(FACE_TABLE, seed_id)
                    .ok()
                    .flatten()
                    .map_or(0, |face| face.face_revision);
                let kind = if static_reason(reason) {
                    REASON_BELOW_FLOOR
                } else {
                    REASON_INELIGIBLE
                };
                let attempts = prior
                    .as_ref()
                    .filter(|row| row.reason == kind && row.face_revision == revision)
                    .map_or(0, |row| row.attempts)
                    + 1;
                let row = deferred_row(kind, attempts, revision, "")?;
                if !self.commit_grouping_unit_unlocked(
                    state,
                    &next,
                    vec![(GROUPING_DEFERRED_TABLE, seed_id.to_string(), row)],
                    Vec::new(),
                    new_deferral,
                )? {
                    cache.clear();
                    return Ok(GroupingStep::Advanced("stale"));
                }
                "ineligible"
            }
            Plan::Decision(seed, decision, clusters, same_content) => {
                let written = match decision {
                    SeedDecision::Defer => {
                        next.pass_deferred += 1;
                        let attempts = prior
                            .as_ref()
                            .filter(|row| row.reason == REASON_DENSITY)
                            .map_or(0, |row| row.attempts)
                            + 1;
                        let row = deferred_row(
                            REASON_DENSITY,
                            attempts,
                            seed.face_revision,
                            &seed.media_key,
                        )?;
                        self.commit_grouping_unit_unlocked(
                            state,
                            &next,
                            vec![(GROUPING_DEFERRED_TABLE, seed_id.to_string(), row)],
                            Vec::new(),
                            new_deferral,
                        )?
                        .then_some("defer")
                    }
                    SeedDecision::Ambiguous { cluster_ids } => {
                        next.pass_ambiguous += 1;
                        let attempts = prior
                            .as_ref()
                            .filter(|row| row.reason == REASON_AMBIGUOUS)
                            .map_or(0, |row| row.attempts)
                            + 1;
                        let mut upserts = vec![(
                            GROUPING_DEFERRED_TABLE,
                            seed_id.to_string(),
                            deferred_row(
                                REASON_AMBIGUOUS,
                                attempts,
                                seed.face_revision,
                                &seed.media_key,
                            )?,
                        )];
                        let mut counts = new_deferral;
                        let mut links = Vec::new();
                        for (index, left) in cluster_ids.iter().enumerate() {
                            for right in &cluster_ids[index + 1..] {
                                links.push(machine_cluster_link_id(left, right));
                            }
                        }
                        let mut batch = LookupBatch::default();
                        for (link_id, _, _) in &links {
                            batch.record(MACHINE_CLUSTER_LINK_TABLE, link_id);
                        }
                        let existing = self.run_lookup_batch_unlocked(batch)?;
                        for ((link_id, low, high), row) in links.into_iter().zip(&existing) {
                            let existing = decode::<MachineClusterLink>(row)?;
                            if existing.is_none() {
                                counts.similar_group_links += 1;
                            }
                            let evidence = existing.map_or(0, |link| link.evidence_count);
                            upserts.push((
                                MACHINE_CLUSTER_LINK_TABLE,
                                link_id.clone(),
                                to_row(&MachineClusterLink {
                                    link_id,
                                    cluster_low: low,
                                    cluster_high: high,
                                    evidence_count: evidence + 1,
                                    updated_at: stamp.clone(),
                                })?,
                            ));
                        }
                        self.commit_grouping_unit_unlocked(
                            state,
                            &next,
                            upserts,
                            Vec::new(),
                            counts,
                        )?
                        .then_some("ambiguous")
                    }
                    SeedDecision::Join {
                        cluster_id,
                        similarity,
                        exemplar,
                    } => {
                        let read = clusters.get(&cluster_id).ok_or("joined group vanished")?;
                        let current = self.get_one_unlocked::<MachineCluster>(
                            MACHINE_CLUSTER_TABLE,
                            &cluster_id,
                        )?;
                        // The exemplar set the seed agreed with must be the
                        // set that is still current when the row is written.
                        if current.as_ref().map(|c| &c.exemplar_face_ids)
                            != Some(&read.exemplar_face_ids)
                            || self
                                .faces_still_groupable_unlocked(
                                    &[(seed_id.to_string(), seed.face_revision)],
                                    generation,
                                )?
                                .is_none()
                        {
                            None
                        } else {
                            let mut cluster = current.expect("checked above");
                            cluster.face_count += 1;
                            if !same_content
                                .iter()
                                .any(|member| member.media_key == seed.media_key)
                            {
                                cluster.media_count += 1;
                            }
                            if !same_content
                                .iter()
                                .any(|member| member.family_id == seed.family_id)
                            {
                                cluster.family_count += 1;
                            }
                            if exemplar {
                                cluster.exemplar_face_ids.push(seed.face_id.clone());
                                cluster.exemplar_family_ids.push(seed.family_id.clone());
                            }
                            cluster.updated_at = stamp.clone();
                            next.pass_joined += 1;
                            self.commit_grouping_unit_unlocked(
                                state,
                                &next,
                                vec![
                                    (
                                        MACHINE_CLUSTER_MEMBER_TABLE,
                                        seed_id.to_string(),
                                        to_row(&MachineClusterMember::new(
                                            &cluster_id,
                                            &seed,
                                            similarity,
                                            &stamp,
                                        ))?,
                                    ),
                                    (MACHINE_CLUSTER_TABLE, cluster_id.clone(), to_row(&cluster)?),
                                ],
                                vec![(GROUPING_DEFERRED_TABLE, seed_id.to_string())],
                                GroupingCountDelta {
                                    grouped_faces: 1,
                                    deferred_faces: -i64::from(prior.is_some()),
                                    ..GroupingCountDelta::default()
                                },
                            )?
                            .then_some("join")
                        }
                    }
                    SeedDecision::Create { members } => {
                        let ids = members
                            .iter()
                            .map(|member| (member.face.face_id.clone(), member.face.face_revision))
                            .collect::<Vec<_>>();
                        let mut cluster_id = machine_cluster_id(policy, generation, seed_id);
                        if self
                            .get_one_unlocked::<MachineCluster>(MACHINE_CLUSTER_TABLE, &cluster_id)?
                            .is_some()
                        {
                            // The founding face left its first group and now
                            // founds another; a full regroup never gets here.
                            cluster_id = machine_cluster_id(
                                policy,
                                generation,
                                &format!("{seed_id}\0{}", state.pass_epoch),
                            );
                        }
                        let deferrals = self.faces_still_groupable_unlocked(&ids, generation)?;
                        if deferrals.is_none()
                            || self
                                .get_one_unlocked::<MachineCluster>(
                                    MACHINE_CLUSTER_TABLE,
                                    &cluster_id,
                                )?
                                .is_some()
                        {
                            None
                        } else {
                            let exemplars = members
                                .iter()
                                .filter(|member| member.exemplar)
                                .collect::<Vec<_>>();
                            let cover = exemplars
                                .iter()
                                .max_by(|left, right| {
                                    left.face
                                        .quality
                                        .total_cmp(&right.face.quality)
                                        .then_with(|| right.face.face_id.cmp(&left.face.face_id))
                                })
                                .map(|member| member.face.face_id.clone())
                                .unwrap_or_else(|| seed_id.to_string());
                            let cluster = MachineCluster {
                                cluster_id: cluster_id.clone(),
                                policy_version: policy.version.to_string(),
                                preset: policy.preset.as_str().to_string(),
                                policy_digest: policy.digest(),
                                link_similarity_hundredths: state.link_similarity_hundredths,
                                model_generation: generation.to_string(),
                                founding_face_id: seed_id.to_string(),
                                cover_face_id: cover,
                                exemplar_face_ids: exemplars
                                    .iter()
                                    .map(|member| member.face.face_id.clone())
                                    .collect(),
                                exemplar_family_ids: exemplars
                                    .iter()
                                    .map(|member| member.face.family_id.clone())
                                    .collect(),
                                face_count: members.len() as u64,
                                family_count: members
                                    .iter()
                                    .map(|member| member.face.family_id.as_str())
                                    .collect::<BTreeSet<_>>()
                                    .len() as u64,
                                media_count: members
                                    .iter()
                                    .map(|member| member.face.media_key.as_str())
                                    .collect::<BTreeSet<_>>()
                                    .len() as u64,
                                created_at: stamp.clone(),
                                updated_at: stamp.clone(),
                            };
                            let mut upserts = vec![(
                                MACHINE_CLUSTER_TABLE,
                                cluster_id.clone(),
                                to_row(&cluster)?,
                            )];
                            let mut deletes = Vec::new();
                            for member in &members {
                                upserts.push((
                                    MACHINE_CLUSTER_MEMBER_TABLE,
                                    member.face.face_id.clone(),
                                    to_row(&MachineClusterMember::new(
                                        &cluster_id,
                                        &member.face,
                                        member.similarity,
                                        &stamp,
                                    ))?,
                                ));
                                deletes
                                    .push((GROUPING_DEFERRED_TABLE, member.face.face_id.clone()));
                            }
                            next.pass_created += 1;
                            self.commit_grouping_unit_unlocked(
                                state,
                                &next,
                                upserts,
                                deletes,
                                GroupingCountDelta {
                                    groups: 1,
                                    grouped_faces: members.len() as i64,
                                    deferred_faces: -(deferrals.unwrap_or(0) as i64),
                                    ..GroupingCountDelta::default()
                                },
                            )?
                            .then_some("create")
                        }
                    }
                };
                match written {
                    Some(label) => label,
                    None => {
                        // Nothing was written; the seed is evaluated again
                        // against the state that changed underneath it.
                        cache.pending.push_front(seed_id.to_string());
                        return Ok(GroupingStep::Advanced("retry"));
                    }
                }
            }
        };
        if page_done {
            cache.clear();
        }
        Ok(GroupingStep::Advanced(label))
    }

    fn same_content_members_unlocked(
        &self,
        cluster_id: &str,
        content: &str,
    ) -> Result<Vec<MachineClusterMember>, String> {
        let mut batch = LookupBatch::default();
        let cluster = batch.bind(cluster_id);
        let content = batch.bind(content);
        batch.rows(format!("SELECT * OMIT id FROM {MACHINE_CLUSTER_MEMBER_TABLE} WITH INDEX match_machine_cluster_member_scene WHERE cluster_id = ${cluster} AND scene_content = ${content} LIMIT {};", SCENE_ROW_LIMIT + 1));
        let results = self.run_lookup_batch_unlocked(batch)?;
        decode_rows(&results[0])
    }

    /// Write-time recheck, under the mutation guard, of the faces a unit is
    /// about to put into a group, each with the face revision the unit read.
    /// `None` when one of them gained an assignment, a disposition or a group
    /// since, was analysed again or deleted, or lost its active embedding of
    /// this model generation. Otherwise the number of these faces that hold
    /// a deferral record, which joining removes.
    fn faces_still_groupable_unlocked(
        &self,
        faces: &[(String, u64)],
        generation: &str,
    ) -> Result<Option<u64>, String> {
        let mut deferrals = 0_u64;
        for chunk in faces.chunks(LOOKUP_CHUNK_STATEMENTS / 6) {
            let mut batch = LookupBatch::default();
            for (face_id, _) in chunk {
                batch.record(ASSIGNMENT_TABLE, face_id);
                batch.record(FACE_DISPOSITION_TABLE, face_id);
                batch.record(MACHINE_CLUSTER_MEMBER_TABLE, face_id);
                batch.record(FACE_TABLE, face_id);
                batch.record(EMBEDDING_TABLE, &embedding_id(face_id, generation));
                batch.record(GROUPING_DEFERRED_TABLE, face_id);
            }
            let results = self.run_lookup_batch_unlocked(batch)?;
            for (index, (_, face_revision)) in chunk.iter().enumerate() {
                let base = index * 6;
                if results[base..base + 3].iter().any(|row| !row.is_null()) {
                    return Ok(None);
                }
                let current = decode::<FaceObservation>(&results[base + 3])?
                    .is_some_and(|face| face.face_revision == *face_revision)
                    && decode::<FaceEmbedding>(&results[base + 4])?.is_some_and(|embedding| {
                        embedding.active && embedding.face_revision == *face_revision
                    });
                if !current {
                    return Ok(None);
                }
                deferrals += u64::from(!results[base + 5].is_null());
            }
        }
        Ok(Some(deferrals))
    }

    /// Bounded deterministic index check. An exact scan over a subset must
    /// not find a qualifying neighbour that outranks what the index returned.
    fn grouping_probe_unit(
        &self,
        state: &GroupingState,
        generation: &str,
        policy: &GroupingPolicy,
    ) -> Result<GroupingStep, String> {
        let mut next = state.clone();
        next.phase = "seed".to_string();
        next.cursor.clear();
        next.probe_checked_at = now();
        if self.grouping_probe_strikes(state.pass_epoch) >= 2 {
            next.probe_state = "probe_unavailable".to_string();
        } else {
            let measured = {
                let _guard = self.database_read_guard("Match grouping probe lock is poisoned")?;
                self.grouping_probe_unlocked(generation, policy)
            };
            match measured {
                Ok(probe) => {
                    next.probe_queries = probe.queries;
                    next.probe_expected = probe.expected;
                    next.probe_omitted = probe.omitted;
                    next.probe_filtered_omitted = probe.filtered_omitted;
                    next.probe_plan_uses_hnsw = probe.plan_uses_hnsw;
                    next.probe_state = probe.state.to_string();
                }
                Err(error) => {
                    self.grouping_probe_strike(state.pass_epoch);
                    return Err(error);
                }
            }
        }
        let _guard = self.mutation_write_guard("Match grouping probe")?;
        self.commit_grouping_unit_unlocked(
            state,
            &next,
            Vec::new(),
            Vec::new(),
            GroupingCountDelta::default(),
        )?;
        Ok(GroupingStep::Advanced("probe"))
    }

    pub(crate) fn grouping_probe_unlocked(
        &self,
        generation: &str,
        policy: &GroupingPolicy,
    ) -> Result<GroupingProbe, String> {
        let db = self.database();
        let rows: Vec<Value> = surreal_store::run(async move {
            let mut response = db
                .query(format!(
                    "SELECT * OMIT id FROM {EMBEDDING_TABLE} WITH INDEX match_embedding_face_generation WHERE face_id > '' ORDER BY face_id ASC LIMIT {PROBE_SUBSET};"
                ))
                .await
                .map_err(|error| format!("query Match grouping probe subset: {error}"))?;
            response
                .take(0)
                .map_err(|error| format!("decode Match grouping probe subset: {error}"))
        })?;
        let mut subset = Vec::new();
        for row in rows {
            let embedding: FaceEmbedding = serde_json::from_value(row)
                .map_err(|error| format!("decode Match grouping probe row: {error}"))?;
            if embedding.active
                && embedding.model_generation == generation
                && embedding.schema_generation == MATCH_SCHEMA_GENERATION
                && validate_vector(&embedding.vector).is_ok()
            {
                subset.push(embedding);
            }
        }
        let candidate_k = policy.candidate_k();
        let ef = strict_hnsw_ef_search(candidate_k);
        let mut probe = GroupingProbe {
            state: "insufficient_sample",
            queries: 0,
            expected: 0,
            omitted: 0,
            filtered_omitted: 0,
            plan_uses_hnsw: false,
        };
        if subset.len() < PROBE_MINIMUM_SUBSET {
            return Ok(probe);
        }
        let db = self.database();
        let first = subset[0].vector.clone();
        let plan: Vec<Value> = surreal_store::run(async move {
            let mut response = db
                .query(format!(
                    "SELECT embedding_id FROM {EMBEDDING_TABLE} WITH INDEX {EMBEDDING_INDEX} WHERE vector <|{candidate_k},{ef}|> $query EXPLAIN FULL;"
                ))
                .bind(("query", first))
                .await
                .map_err(|error| format!("query Match grouping plan: {error}"))?;
            response
                .take(0)
                .map_err(|error| format!("decode Match grouping plan: {error}"))
        })?;
        let plan = Value::Array(plan);
        probe.plan_uses_hnsw = json_contains(&plan, EMBEDDING_INDEX)
            && (json_contains(&plan, "Iterate Index") || json_contains(&plan, "KnnScan"));
        let step = (subset.len() / PROBE_QUERIES).max(1);
        for query in subset.iter().step_by(step).take(PROBE_QUERIES) {
            probe.queries += 1;
            let (bare, bare_returned) =
                self.grouping_neighbours_raw_unlocked(&query.vector, generation, candidate_k)?;
            let filtered =
                self.nearest_unlocked_for_probe(&query.vector, generation, candidate_k)?;
            let returned = |rows: &[(String, f32)]| {
                (
                    rows.iter()
                        .map(|(id, _)| id.clone())
                        .collect::<HashSet<_>>(),
                    rows.iter()
                        .map(|(_, score)| *score)
                        .fold(f32::INFINITY, f32::min),
                    rows.len(),
                )
            };
            let bare_rows = bare
                .iter()
                .map(|(embedding, score)| (embedding.face_id.clone(), *score))
                .collect::<Vec<_>>();
            let (bare_ids, bare_floor, _) = returned(&bare_rows);
            let (filtered_ids, filtered_floor, _) = returned(&filtered);
            for other in &subset {
                if other.face_id == query.face_id {
                    continue;
                }
                let score = exact_cosine(&query.vector, &other.vector)?;
                if score < policy.link_similarity {
                    continue;
                }
                probe.expected += 1;
                // The bare form omitted a qualifying row when the index had
                // room for it (it returned fewer rows than asked) or returned
                // a weaker row instead. Rows of another generation that were
                // filtered out here do not count as room.
                if !bare_ids.contains(&other.face_id)
                    && (bare_returned < candidate_k || score > bare_floor)
                {
                    probe.omitted += 1;
                }
                // The filtered form omitted it when it returned a weaker row,
                // or when the bare form of the same query proves the row is
                // among the nearest and it still did not come back.
                if !filtered_ids.contains(&other.face_id)
                    && (score > filtered_floor || bare_ids.contains(&other.face_id))
                {
                    probe.filtered_omitted += 1;
                }
            }
        }
        probe.state = if !probe.plan_uses_hnsw {
            "index_plan_unverified"
        } else if probe.omitted > 0 || probe.filtered_omitted > 0 {
            "index_omission_suspected"
        } else if probe.expected == 0 {
            // No qualifying pair in the sample: nothing was actually checked.
            "insufficient_sample"
        } else {
            "passed"
        };
        Ok(probe)
    }

    /// The filtered query shape used by strict recognition, measured by the
    /// probe only so its omissions are visible beside the bare form.
    fn nearest_unlocked_for_probe(
        &self,
        query: &[f32],
        generation: &str,
        candidate_k: usize,
    ) -> Result<Vec<(String, f32)>, String> {
        let ef = strict_hnsw_ef_search(candidate_k);
        let sql = format!(
            "SELECT face_id, vector FROM {EMBEDDING_TABLE} WITH INDEX {EMBEDDING_INDEX} WHERE vector <|{candidate_k},{ef}|> $query AND active = true AND model_generation = $generation;"
        );
        let db = self.database();
        let owned = query.to_vec();
        let generation = generation.to_string();
        let rows: Vec<Value> = surreal_store::run(async move {
            let mut response = db
                .query(sql)
                .bind(("query", owned))
                .bind(("generation", generation))
                .await
                .map_err(|error| format!("query Match grouping filtered probe: {error}"))?;
            response
                .take(0)
                .map_err(|error| format!("decode Match grouping filtered probe: {error}"))
        })?;
        #[cfg(test)]
        let omitted = self.grouping_neighbour_omissions.lock().unwrap().clone();
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let face_id = required_string(&row, "face_id")?;
            #[cfg(test)]
            if omitted.contains(&face_id) {
                continue;
            }
            let vector: Vec<f32> = serde_json::from_value(
                row.get("vector")
                    .cloned()
                    .ok_or("grouping probe row omitted its vector")?,
            )
            .map_err(|error| format!("decode Match grouping probe vector: {error}"))?;
            out.push((face_id, exact_cosine(query, &vector)?));
        }
        Ok(out)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GroupingProbe {
    pub state: &'static str,
    pub queries: u64,
    pub expected: u64,
    pub omitted: u64,
    pub filtered_omitted: u64,
    pub plan_uses_hnsw: bool,
}
