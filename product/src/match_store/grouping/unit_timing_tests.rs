//! WP-089 diagnostic: time grouping units on a copy of a real store.
//!
//! Copies `<FACIAL_WP089_GROUPING_WORKSPACE>/.facial/media/surrealdb` and
//! `engine.json` into a temporary workspace, opens the copy, and runs the
//! pending grouping pass one unit at a time without a deadline. Each unit's
//! elapsed time and label is written to a CSV; for every seed unit the read
//! phases of that seed are timed again afterwards (warm), so a unit that
//! would exceed 2,000 ms can be traced to the query that dominates it. The
//! original store is only read by the copy.

use super::*;
use std::path::PathBuf;
use std::time::Instant;

fn millis(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Copy the store of `FACIAL_WP089_GROUPING_WORKSPACE` into a fresh
/// temporary workspace and return that workspace root.
fn copied_workspace(label: &str) -> PathBuf {
    let source = PathBuf::from(
        std::env::var_os("FACIAL_WP089_GROUPING_WORKSPACE")
            .expect("FACIAL_WP089_GROUPING_WORKSPACE required"),
    );
    let root = std::env::temp_dir().join(format!(
        "facial-wp089-{label}-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let media = root.join(".facial/media");
    copy_dir(
        &source.join(".facial/media/surrealdb"),
        &media.join("surrealdb"),
    );
    std::fs::copy(
        source.join(".facial/media/engine.json"),
        media.join("engine.json"),
    )
    .unwrap();
    root
}

/// Time one statement kind of the eligibility lookup on its own, in chunks
/// of at most `LOOKUP_CHUNK_STATEMENTS`, the way the lookup sends it.
fn time_statements(
    store: &MatchStore,
    ids: &[String],
    add: impl Fn(&mut LookupBatch, &str),
) -> f64 {
    let start = Instant::now();
    for chunk in ids.chunks(LOOKUP_CHUNK_STATEMENTS) {
        let mut batch = LookupBatch::default();
        for id in chunk {
            add(&mut batch, id);
        }
        store.run_lookup_batch_unlocked(batch).unwrap();
    }
    millis(start)
}

/// Time a whole-table read of every Match table of a copy of a real store on
/// the foreground lane (no 2,000 ms unit), as `MatchStore::open` reads several
/// of them in single units. Prints rows and milliseconds per table, slowest
/// first; nothing is written to the copy beyond the engine's own open.
#[test]
#[ignore = "explicit FACIAL_WP089_GROUPING_WORKSPACE; copies the store; local diagnostic only"]
fn wp089_real_store_open_table_read_timing() {
    let root = copied_workspace("open-table-reads");
    let open_start = Instant::now();
    let raw = crate::surreal_store::open(&crate::media_db::MediaDb::db_path(&root)).unwrap();
    println!(
        "wp089 open tables: engine_open_ms={:.0}",
        millis(open_start)
    );
    let info: Option<serde_json::Value> = crate::surreal_store::run({
        let db = raw.db();
        async move {
            let mut response = db
                .query("INFO FOR DB;")
                .await
                .map_err(|error| error.to_string())?;
            response.take(0).map_err(|error| error.to_string())
        }
    })
    .unwrap();
    let mut tables: Vec<String> = info
        .as_ref()
        .and_then(|info| info.get("tables"))
        .and_then(serde_json::Value::as_object)
        .map(|tables| {
            tables
                .keys()
                .filter(|name| name.starts_with("match_"))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    tables.sort();
    for table in tables {
        let start = Instant::now();
        let counted: Result<Vec<serde_json::Value>, String> = crate::surreal_store::run({
            let db = raw.db();
            let sql = format!("SELECT count() AS count FROM {table} GROUP ALL;");
            async move {
                let mut response = db.query(sql).await.map_err(|error| error.to_string())?;
                response.take(0).map_err(|error| error.to_string())
            }
        });
        let count_ms = millis(start);
        let count = counted
            .as_ref()
            .ok()
            .and_then(|rows| rows.first())
            .and_then(|row| row.get("count"))
            .and_then(serde_json::Value::as_u64);
        let start = Instant::now();
        let read: Result<Vec<serde_json::Value>, String> = crate::surreal_store::run({
            let db = raw.db();
            let sql = format!("SELECT * OMIT id FROM {table};");
            async move {
                let mut response = db.query(sql).await.map_err(|error| error.to_string())?;
                response.take(0).map_err(|error| error.to_string())
            }
        });
        let read_ms = millis(start);
        match read {
            Ok(read) => {
                let bytes = serde_json::to_vec(&read).map_or(0, |bytes| bytes.len());
                println!(
                    "wp089 open tables: {table} rows={count:?} count_ms={count_ms:.0} read_ms={read_ms:.0} json_bytes={bytes}"
                );
            }
            Err(error) => println!(
                "wp089 open tables: {table} rows={count:?} count_ms={count_ms:.0} read_failed_ms={read_ms:.0} error={error}"
            ),
        }
    }
    drop(raw);
}

/// Time `job_assets` for every index job of a copy of a real store, alone
/// and while grouping units run on another thread, as after a job retry.
#[test]
#[ignore = "explicit FACIAL_WP089_GROUPING_WORKSPACE; copies the store; local diagnostic only"]
fn wp089_real_store_job_assets_timing() {
    let root = copied_workspace("job-assets");
    let store = MatchStore::open(&root).unwrap();
    let jobs: Vec<String> = surreal_store::run({
        let db = store.database();
        async move {
            let mut response = db
                .query(format!("SELECT VALUE job_id FROM {JOB_TABLE};"))
                .await
                .map_err(|error| error.to_string())?;
            response.take(0).map_err(|error| error.to_string())
        }
    })
    .unwrap();
    println!(
        "job_asset rows={} jobs={}",
        store.count(JOB_ASSET_TABLE).unwrap(),
        jobs.len()
    );
    let time = |label: &str| {
        for job_id in &jobs {
            let start = Instant::now();
            let result = store.job_assets(job_id);
            println!(
                "{label}: rows={:?} ms={:.1} error={:?}",
                result.as_ref().map(Vec::len).ok(),
                millis(start),
                result.err()
            );
        }
    };
    for _ in 0..3 {
        time("alone");
    }
    let busy = store.clone();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_worker = stop.clone();
    let grouping = std::thread::spawn(move || {
        let mut cache = GroupingRunCache::default();
        let mut units = 0;
        while !stop_worker.load(std::sync::atomic::Ordering::Acquire) && units < 2000 {
            let _ = busy.grouping_step(&mut cache);
            units += 1;
        }
        units
    });
    for _ in 0..3 {
        time("with_grouping");
    }
    stop.store(true, std::sync::atomic::Ordering::Release);
    println!("grouping units meanwhile={}", grouping.join().unwrap());
    drop(store);
    let _ = surreal_store::wait_until_closed(&MediaDb::db_path(&root));
    let _ = std::fs::remove_dir_all(&root);
}

/// Explain and time forms of the current-source job-asset lookup on a copy
/// of a real store, for 128 real media keys.
#[test]
#[ignore = "explicit FACIAL_WP089_GROUPING_WORKSPACE; copies the store; local diagnostic only"]
fn wp089_real_store_job_asset_lookup_forms() {
    let root = copied_workspace("job-asset-forms");
    let store = MatchStore::open(&root).unwrap();
    let _guard = store.database_read_guard("timing").unwrap();
    let keys: Vec<String> = surreal_store::run({
        let db = store.database();
        async move {
            let mut response = db
                .query(format!(
                    "SELECT VALUE media_key FROM {JOB_ASSET_TABLE} LIMIT 128;"
                ))
                .await
                .map_err(|error| error.to_string())?;
            response.take(0).map_err(|error| error.to_string())
        }
    })
    .unwrap();
    println!(
        "assets={} keys={}",
        store.count(JOB_ASSET_TABLE).unwrap(),
        keys.len()
    );
    let forms = [
        ("current", "SELECT * OMIT id FROM match_job_asset WITH INDEX match_job_asset_media WHERE media_key = $key ORDER BY updated_at DESC, asset_id ASC LIMIT 1"),
        ("no_hint", "SELECT * OMIT id FROM match_job_asset WHERE media_key = $key ORDER BY updated_at DESC, asset_id ASC LIMIT 1"),
        ("no_order", "SELECT * OMIT id FROM match_job_asset WITH INDEX match_job_asset_media WHERE media_key = $key LIMIT 2"),
        ("no_order_no_limit", "SELECT * OMIT id FROM match_job_asset WITH INDEX match_job_asset_media WHERE media_key = $key"),
    ];
    for (label, sql) in forms {
        let plan: Value = surreal_store::run({
            let db = store.database();
            let key = keys[0].clone();
            let sql = format!("{sql} EXPLAIN FULL;");
            async move {
                let mut response = db
                    .query(sql)
                    .bind(("key", key))
                    .await
                    .map_err(|error| error.to_string())?;
                response.take::<Value>(0).map_err(|error| error.to_string())
            }
        })
        .unwrap();
        let plan_text = serde_json::to_string(&plan).unwrap();
        println!("plan {label}: {}", &plan_text[..plan_text.len().min(900)]);
        let start = Instant::now();
        for chunk in keys.chunks(LOOKUP_CHUNK_STATEMENTS) {
            let mut batch = LookupBatch::default();
            for key in chunk {
                let name = batch.bind(key.as_str());
                batch.rows(format!("{};", sql.replace("$key", &format!("${name}"))));
            }
            store.run_lookup_batch_unlocked(batch).unwrap();
        }
        println!(
            "time {label}: {:.1} ms for {} keys",
            millis(start),
            keys.len()
        );
    }
    drop(_guard);
    drop(store);
    let _ = surreal_store::wait_until_closed(&MediaDb::db_path(&root));
    let _ = std::fs::remove_dir_all(&root);
}

/// For the densest seeds of a real store, split the neighbour eligibility
/// lookup into its statement kinds and time each kind separately.
#[test]
#[ignore = "explicit FACIAL_WP089_GROUPING_WORKSPACE; copies the store; local diagnostic only"]
fn wp089_real_store_grouping_eligibility_breakdown() {
    let root = copied_workspace("eligibility-breakdown");
    let store = MatchStore::open(&root).unwrap();
    let state = store.grouping_state().unwrap();
    let policy = state.policy().unwrap();
    let _guard = store.database_read_guard("timing").unwrap();
    let generation = store.active_model_generation_unlocked().unwrap().unwrap();
    let wanted: usize = std::env::var("FACIAL_WP089_BREAKDOWN_SEEDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(12);
    let mut cursor = String::new();
    let mut measured = 0usize;
    let mut scanned = 0usize;
    println!("seed_neighbours,face_ms,assignment_ms,constraint_ms,trusted_ms,disposition_ms,embedding_ms,asset_ms,full_ms,full_known_ms");
    'pages: loop {
        let (page, _, last) = store
            .grouping_scan_page_unlocked(&cursor, &generation)
            .unwrap();
        let Some(last) = last else { break };
        cursor = last;
        for (seed_id, _) in page {
            scanned += 1;
            let mut tracks = TrackSceneCache {
                budget: usize::MAX,
                ..TrackSceneCache::default()
            };
            let mut known = HashMap::new();
            let verdicts = store
                .grouping_faces_unlocked(
                    std::slice::from_ref(&seed_id),
                    &generation,
                    &policy,
                    &mut known,
                    &mut tracks,
                )
                .unwrap();
            let Some(FaceVerdict::Eligible(seed)) = verdicts.get(&seed_id) else {
                continue;
            };
            let neighbours = store
                .grouping_neighbours_unlocked(
                    seed.vector.values(),
                    &generation,
                    policy.candidate_k(),
                )
                .unwrap();
            let mut ids = Vec::new();
            let mut known_embeddings = HashMap::new();
            for (embedding, score) in neighbours {
                if embedding.face_id != seed_id && score >= policy.link_similarity {
                    ids.push(embedding.face_id.clone());
                    known_embeddings.insert(embedding.face_id.clone(), embedding);
                }
            }
            if ids.len() < 100 {
                continue;
            }
            let face_ms = time_statements(&store, &ids, |batch, id| {
                batch.record(FACE_TABLE, id);
            });
            let assignment_ms = time_statements(&store, &ids, |batch, id| {
                batch.record(ASSIGNMENT_TABLE, id);
            });
            let constraint_ms = time_statements(&store, &ids, |batch, id| {
                let name = batch.bind(id);
                batch.rows(format!("SELECT VALUE face_id FROM {CONSTRAINT_TABLE} WITH INDEX match_constraint_face_person WHERE face_id = ${name} LIMIT 1;"));
            });
            let trusted_ms = time_statements(&store, &ids, |batch, id| {
                let name = batch.bind(id);
                batch.rows(format!("SELECT VALUE face_id FROM {TRUSTED_MEMBER_TABLE} WITH INDEX match_trusted_member_face WHERE face_id = ${name} LIMIT 1;"));
            });
            let disposition_ms = time_statements(&store, &ids, |batch, id| {
                batch.record(FACE_DISPOSITION_TABLE, id);
            });
            let embedding_ms = time_statements(&store, &ids, |batch, id| {
                batch.record(EMBEDDING_TABLE, &embedding_id(id, &generation));
            });
            let media_keys = {
                let mut keys = BTreeSet::new();
                for chunk in ids.chunks(LOOKUP_CHUNK_STATEMENTS) {
                    let mut batch = LookupBatch::default();
                    for id in chunk {
                        batch.record(FACE_TABLE, id);
                    }
                    for row in store.run_lookup_batch_unlocked(batch).unwrap() {
                        if let Some(face) = decode::<FaceObservation>(&row).unwrap() {
                            keys.insert(face.media_key);
                        }
                    }
                }
                keys.into_iter().collect::<Vec<_>>()
            };
            let asset_ms = time_statements(&store, &media_keys, |batch, key| {
                let name = batch.bind(key);
                batch.rows(format!("SELECT * OMIT id FROM {JOB_ASSET_TABLE} WITH INDEX match_job_asset_media WHERE media_key = ${name} ORDER BY updated_at DESC, asset_id ASC LIMIT 1;"));
            });
            let start = Instant::now();
            let mut empty = HashMap::new();
            store
                .grouping_faces_unlocked(&ids, &generation, &policy, &mut empty, &mut tracks)
                .unwrap();
            let full_ms = millis(start);
            let start = Instant::now();
            store
                .grouping_faces_unlocked(
                    &ids,
                    &generation,
                    &policy,
                    &mut known_embeddings,
                    &mut tracks,
                )
                .unwrap();
            let full_known_ms = millis(start);
            println!(
                "{},{face_ms:.1},{assignment_ms:.1},{constraint_ms:.1},{trusted_ms:.1},{disposition_ms:.1},{embedding_ms:.1},{asset_ms:.1},{full_ms:.1},{full_known_ms:.1}",
                ids.len()
            );
            measured += 1;
            if measured >= wanted {
                break 'pages;
            }
        }
    }
    println!("wp089 eligibility breakdown: scanned={scanned} measured={measured}");
    drop(_guard);
    drop(store);
    let _ = surreal_store::wait_until_closed(&MediaDb::db_path(&root));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
#[ignore = "explicit FACIAL_WP089_GROUPING_WORKSPACE; copies the store; local diagnostic only"]
fn wp089_real_store_grouping_unit_timing() {
    let source = PathBuf::from(
        std::env::var_os("FACIAL_WP089_GROUPING_WORKSPACE")
            .expect("FACIAL_WP089_GROUPING_WORKSPACE required"),
    );
    let max_units: usize = std::env::var("FACIAL_WP089_GROUPING_UNITS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3000);
    let out = std::env::var_os("FACIAL_WP089_GROUPING_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap()
                .join("build-artifacts/wp089-grouping-timing.csv")
        });
    let root = std::env::temp_dir().join(format!(
        "facial-wp089-grouping-timing-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let media = root.join(".facial/media");
    copy_dir(
        &source.join(".facial/media/surrealdb"),
        &media.join("surrealdb"),
    );
    std::fs::copy(
        source.join(".facial/media/engine.json"),
        media.join("engine.json"),
    )
    .unwrap();
    let open_start = Instant::now();
    let store = MatchStore::open(&root).unwrap();
    let state = store.grouping_state().unwrap();
    println!(
        "wp089 grouping timing: open_ms={:.1} phase={} pass_seeds={} groups={}",
        millis(open_start),
        state.phase,
        state.pass_seeds,
        store.count(MACHINE_CLUSTER_TABLE).unwrap()
    );
    let generation = {
        let _guard = store.database_read_guard("timing").unwrap();
        store.active_model_generation_unlocked().unwrap().unwrap()
    };
    let mut rows = vec![
        "unit,phase,label,unit_ms,seed_faces_ms,neighbours_ms,neighbour_rows,neighbour_faces_ms,eligible,candidates_ms,candidate_groups,exemplars,decide_ms".to_string(),
    ];
    let mut cache = GroupingRunCache::default();
    let mut over = 0usize;
    let mut worst = 0f64;
    for unit in 0..max_units {
        let before = store.grouping_state().unwrap();
        let seed = if before.phase == "seed" {
            cache.pending.front().cloned()
        } else {
            None
        };
        let start = Instant::now();
        let step = store.grouping_step(&mut cache);
        let unit_ms = millis(start);
        let label = match &step {
            Ok(GroupingStep::Idle) => "idle".to_string(),
            Ok(GroupingStep::Advanced(label)) => label.to_string(),
            Err(error) => format!("error:{}", error.replace(',', ";")),
        };
        if unit_ms >= 2000.0 {
            over += 1;
        }
        worst = worst.max(unit_ms);
        let mut detail = ",,,,,,,,".to_string();
        if let (Some(seed_id), true) = (seed, label != "scan") {
            let policy = before.policy().unwrap();
            let _guard = store.database_read_guard("timing").unwrap();
            let mut tracks = TrackSceneCache {
                budget: usize::MAX,
                ..TrackSceneCache::default()
            };
            let mut known = HashMap::new();
            let t = Instant::now();
            let verdicts = store
                .grouping_faces_unlocked(
                    std::slice::from_ref(&seed_id),
                    &generation,
                    &policy,
                    &mut known,
                    &mut tracks,
                )
                .unwrap();
            let seed_faces_ms = millis(t);
            if let Some(FaceVerdict::Eligible(face)) = verdicts.get(&seed_id) {
                let t = Instant::now();
                let neighbours = store
                    .grouping_neighbours_unlocked(
                        face.vector.values(),
                        &generation,
                        policy.candidate_k(),
                    )
                    .unwrap();
                let neighbours_ms = millis(t);
                let rows_found = neighbours.len();
                let t = Instant::now();
                let material = store
                    .grouping_seed_material_unlocked(
                        &seed_id,
                        &generation,
                        &policy,
                        policy.link_similarity,
                        &mut tracks,
                    )
                    .unwrap();
                let material_ms = millis(t);
                if let Ok((seed_face, eligible)) = material {
                    let t = Instant::now();
                    let (groups, _, grouped) = store
                        .grouping_candidates_unlocked(&seed_face, &eligible, &generation)
                        .unwrap();
                    let candidates_ms = millis(t);
                    let exemplars: usize = groups.iter().map(|group| group.exemplars.len()).sum();
                    let ungrouped = eligible
                        .iter()
                        .filter(|(face, _)| !grouped.contains(&face.face_id))
                        .map(|(face, _)| face.clone())
                        .collect::<Vec<_>>();
                    let t = Instant::now();
                    let _ = decide_seed(&policy, &seed_face, &ungrouped, &groups);
                    let decide_ms = millis(t);
                    detail = format!(
                        "{seed_faces_ms:.1},{neighbours_ms:.1},{rows_found},{:.1},{},{candidates_ms:.1},{},{exemplars},{decide_ms:.2}",
                        (material_ms - neighbours_ms).max(0.0),
                        eligible.len(),
                        groups.len()
                    );
                } else {
                    detail = format!(
                        "{seed_faces_ms:.1},{neighbours_ms:.1},{rows_found},{material_ms:.1},,,,,"
                    );
                }
            } else {
                detail = format!("{seed_faces_ms:.1},,,,,,,,");
            }
        }
        rows.push(format!(
            "{unit},{},{label},{unit_ms:.1},{detail}",
            before.phase
        ));
        if matches!(step, Ok(GroupingStep::Idle)) {
            break;
        }
    }
    let state = store.grouping_state().unwrap();
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&out, rows.join("\n") + "\n").unwrap();
    println!(
        "wp089 grouping timing: units={} over_2000ms={over} worst_ms={worst:.1} final_phase={} groups={} csv={}",
        rows.len() - 1,
        state.phase,
        store.count(MACHINE_CLUSTER_TABLE).unwrap(),
        out.display()
    );
    drop(store);
    let _ = surreal_store::wait_until_closed(&MediaDb::db_path(&root));
    let _ = std::fs::remove_dir_all(&root);
}
