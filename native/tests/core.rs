use serde_json::{Value, json};
use std::fs;
use tempfile::TempDir;
use yoke::Engine;

fn fixture() -> (TempDir, Engine) {
    let dir = TempDir::new().unwrap();
    fs::write(
        dir.path().join("main.rs"),
        "// WHY: preserve UTF-8 🌍\nfn helper() -> u32 { 7 }\nfn main() { helper(); helper(); }\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("README.md"),
        "# Architecture\nSee [helper](main.rs).\n",
    )
    .unwrap();
    fs::write(dir.path().join(".env"), "SECRET_TOKEN=never-index-this").unwrap();
    let engine = Engine::open(dir.path()).unwrap();
    (dir, engine)
}
fn invoke(engine: &mut Engine, name: &str, args: Value) -> Value {
    let value = engine.invoke(name, args).unwrap();
    assert_ne!(value["status"], "error", "{value}");
    value
}

#[test]
fn saved_symbol_search_reads_a_fresh_valid_pair_without_recapturing() {
    let (dir, mut engine) = fixture();
    let deadline = yoke::capture::Deadline::new(30_000);
    let (snapshot, mut graph, _, _) = engine.index(&deadline).unwrap();
    let args = json!({"snapshotId":snapshot.id,"query":"helper","limit":5});
    let expected = yoke::query::find(&engine.store, &snapshot, &graph, &args, &deadline).unwrap();
    assert!(!expected["items"].as_array().unwrap().is_empty());
    fs::write(dir.path().join("main.rs"), "fn changed() {}").unwrap();
    let search = |engine: &mut Engine| engine.invoke("ci_find", args.clone()).unwrap();
    let replace = |engine: &Engine, sql: &str, raw: String| {
        assert_eq!(
            engine.store.db.execute(sql, [&raw, &snapshot.id]).unwrap(),
            1
        );
    };
    let update_graph = "UPDATE graphs SET value=?1 WHERE id=?2";
    let update_snapshot = "UPDATE snapshots SET value=?1 WHERE id=?2";
    let original = search(&mut engine);
    assert_eq!(original["snapshotId"], snapshot.id);
    assert_eq!(original["data"], expected);
    replace(
        &engine,
        update_graph,
        serde_json::to_string_pretty(&graph).unwrap(),
    );
    assert_eq!(search(&mut engine)["data"], expected);

    let mut altered = snapshot.clone();
    altered.workspace_id = "0".repeat(64);
    replace(
        &engine,
        update_snapshot,
        serde_json::to_string(&altered).unwrap(),
    );
    assert_eq!(search(&mut engine)["status"], "error");
    altered = snapshot.clone();
    altered.id = "0".repeat(64);
    replace(
        &engine,
        update_snapshot,
        serde_json::to_string(&altered).unwrap(),
    );
    assert_eq!(search(&mut engine)["status"], "error");
    replace(
        &engine,
        update_snapshot,
        serde_json::to_string(&snapshot).unwrap(),
    );
    assert_eq!(search(&mut engine)["data"], expected);

    graph.entities[0].snapshot_id = "0".repeat(64);
    replace(
        &engine,
        update_graph,
        serde_json::to_string(&graph).unwrap(),
    );
    assert_eq!(search(&mut engine)["status"], "error");
    replace(&engine, update_graph, "{".into());
    assert_eq!(search(&mut engine)["status"], "error");
    engine
        .store
        .db
        .execute("DELETE FROM graphs WHERE id=?1", [&snapshot.id])
        .unwrap();
    assert_eq!(search(&mut engine)["status"], "error");
}

#[test]
fn search_rechecks_snapshot_content_and_workspace_after_loading() {
    let (_dir, mut engine) = fixture();
    let deadline = yoke::capture::Deadline::new(30_000);
    let (snapshot, graph, _, _) = engine.index(&deadline).unwrap();
    let store = &engine.store;
    let search = |source: &yoke::model::Snapshot| {
        yoke::query_features::source_scope(store, source, &graph, &deadline)
    };
    let replace = |raw: String| {
        assert_eq!(
            store
                .db
                .execute(
                    "UPDATE snapshots SET value=?1 WHERE id=?2",
                    [&raw, &snapshot.id]
                )
                .unwrap(),
            1
        );
    };
    search(&snapshot).unwrap();
    replace(serde_json::to_string_pretty(&snapshot).unwrap());
    search(&snapshot).unwrap();

    let mut altered = snapshot.clone();
    altered.files[0].path.push('π');
    assert!(search(&altered).is_err());
    replace(serde_json::to_string(&altered).unwrap());
    assert!(search(&snapshot).is_err());

    altered.workspace_id = "0".repeat(64);
    replace(serde_json::to_string(&altered).unwrap());
    assert!(search(&altered).is_err());
    assert!(search(&snapshot).is_err());

    let raw = serde_json::to_string(&snapshot).unwrap();
    replace(format!("{raw}x"));
    assert!(search(&snapshot).is_err());
    replace(raw[..raw.len() - 1].to_owned());
    assert!(search(&snapshot).is_err());
}

#[test]
fn search_rechecks_graph_bytes_and_snapshot_members_on_every_call() {
    let (_dir, mut engine) = fixture();
    let deadline = yoke::capture::Deadline::new(30_000);
    let (snapshot, mut graph, _, _) = engine.index(&deadline).unwrap();
    let store = &engine.store;
    let search = |graph: &yoke::model::Graph| {
        yoke::query::find(
            store,
            &snapshot,
            graph,
            &json!({"query":"helper"}),
            &deadline,
        )
    };
    let replace = |raw: String| {
        assert_eq!(
            store
                .db
                .execute(
                    "UPDATE graphs SET value=?1 WHERE id=?2",
                    [&raw, &snapshot.id]
                )
                .unwrap(),
            1
        );
    };
    let original = search(&graph).unwrap();
    assert!(!original["items"].as_array().unwrap().is_empty());
    replace(serde_json::to_string_pretty(&graph).unwrap());
    assert_eq!(search(&graph).unwrap(), original);

    // A long shared Unicode prefix must not hide a change at the end.
    let mut large = graph.clone();
    large.coverage.limitations.push("π".repeat(20_000));
    large.coverage.limitations.push("tail".into());
    replace(serde_json::to_string(&large).unwrap());
    search(&large).unwrap();
    large.coverage.limitations.last_mut().unwrap().push('!');
    assert!(search(&large).is_err());
    replace(serde_json::to_string(&graph).unwrap());

    let mut changed = graph.clone();
    changed.entities[0].name.push('π');
    assert!(search(&changed).is_err());
    replace(serde_json::to_string(&changed).unwrap());
    assert!(search(&graph).is_err());

    graph.entities[0].snapshot_id = "0".repeat(64);
    replace(serde_json::to_string(&graph).unwrap());
    assert!(
        search(&graph)
            .unwrap_err()
            .to_string()
            .contains("member snapshot")
    );
}

#[test]
fn immutable_capture_excludes_secrets_and_reuses_content_cache() {
    let (dir, mut engine) = fixture();
    let first = invoke(&mut engine, "ci_status", json!({"mode":"index"}));
    let sid = first["snapshotId"].as_str().unwrap();
    assert_eq!(
        first["data"]["snapshot"]["files"].as_array().unwrap().len(),
        2
    );
    assert_eq!(first["data"]["parsedFiles"], 2);
    let second = invoke(&mut engine, "ci_status", json!({"mode":"index"}));
    assert_eq!(second["snapshotId"], sid);
    assert_eq!(second["data"]["parsedFiles"], 0);
    fs::write(dir.path().join("main.rs"), "fn changed() {}\n").unwrap();
    let old = invoke(
        &mut engine,
        "ci_read",
        json!({"snapshotId":sid,"path":"main.rs"}),
    );
    assert!(old["data"]["text"].as_str().unwrap().contains("helper"));
    let fresh = invoke(&mut engine, "ci_find", json!({"query":"changed"}));
    assert_ne!(fresh["snapshotId"], sid);
    assert!(
        fresh["data"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["name"] == "changed")
    );
}

#[test]
fn directed_graph_preserves_parallel_calls_and_exact_unicode_anchors() {
    let (_dir, mut engine) = fixture();
    let found = invoke(
        &mut engine,
        "ci_find",
        json!({"query":"main","kind":"symbol"}),
    );
    let entity = found["data"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "main")
        .unwrap();
    let traced = invoke(
        &mut engine,
        "ci_trace",
        json!({"snapshotId":found["snapshotId"],"entityIds":[entity["id"]],"direction":"out","relations":["calls"],"depth":1}),
    );
    let edges = traced["data"]["observations"].as_array().unwrap();
    assert_eq!(edges.len(), 2);
    assert_ne!(edges[0]["evidenceIds"], edges[1]["evidenceIds"]);
    assert!(edges.iter().all(|e| e["resolution"] != "exact_binding"));
    for evidence in traced["data"]["evidence"].as_array().unwrap() {
        let read = invoke(
            &mut engine,
            "ci_read",
            json!({"snapshotId":found["snapshotId"],"path":evidence["path"],"startByte":evidence["startByte"],"endByte":evidence["endByte"]}),
        );
        assert_eq!(read["data"]["text"], "helper()");
    }
}

#[test]
fn source_paths_and_utf8_boundaries_fail_closed() {
    let (_dir, mut engine) = fixture();
    invoke(&mut engine, "ci_status", json!({"mode":"index"}));
    for path in [
        "../outside",
        "C:/Windows/win.ini",
        "main.rs:stream",
        ".env",
        ".yoke/index.sqlite",
    ] {
        let result = engine.invoke("ci_read", json!({"path":path})).unwrap();
        assert_eq!(result["status"], "error", "{path}: {result}");
    }
    let result = engine
        .invoke(
            "ci_read",
            json!({"path":"main.rs","startByte":25,"endByte":26}),
        )
        .unwrap();
    assert_eq!(result["status"], "error");
}

#[test]
fn prepared_edits_are_isolated_and_reject_stale_hashes() {
    let (dir, mut engine) = fixture();
    let read = invoke(&mut engine, "ci_read", json!({"path":"main.rs"}));
    let plan = invoke(
        &mut engine,
        "ci_change_prepare",
        json!({"snapshotId":read["snapshotId"],"edits":[{"kind":"replace","path":"main.rs","expectedHash":read["data"]["contentHash"],"startByte":0,"endByte":0,"text":"// added\n"}]}),
    );
    let plan_id = &plan["data"]["plan"]["id"];
    assert!(
        !fs::read_to_string(dir.path().join("main.rs"))
            .unwrap()
            .starts_with("// added")
    );
    let applied = invoke(
        &mut engine,
        "ci_change_apply",
        json!({"planId":plan_id,"idempotencyKey":"test"}),
    );
    let isolated = applied["data"]["receipt"]["sandboxPath"].as_str().unwrap();
    assert!(
        fs::read_to_string(Path::new(isolated).join("main.rs"))
            .unwrap()
            .starts_with("// added")
    );
    let denied = engine
        .invoke(
            "ci_change_apply",
            json!({"planId":plan_id,"idempotencyKey":"workspace","mode":"workspace"}),
        )
        .unwrap();
    assert_eq!(denied["status"], "error");
    let stale = engine
        .invoke(
            "ci_change_prepare",
            json!({"edits":[{"kind":"delete","path":"main.rs","expectedHash":"0".repeat(64)}]}),
        )
        .unwrap();
    assert_eq!(stale["status"], "error");
}
use std::path::Path;

#[test]
fn bounded_results_keep_artifacts_and_reject_authority_fields() {
    let (dir, mut engine) = fixture();
    fs::write(dir.path().join("large.md"), "context ".repeat(4000)).unwrap();
    let result = invoke(
        &mut engine,
        "ci_read",
        json!({"path":"large.md","maxBytes":2048}),
    );
    assert_eq!(result["status"], "partial");
    assert!(serde_json::to_vec(&result).unwrap().len() <= 2048);
    assert!(result["artifactId"].as_str().unwrap().len() == 64);
    let artifact = invoke(
        &mut engine,
        "ci_read",
        json!({"artifactId":result["artifactId"],"maxBytes":2048}),
    );
    assert!(!artifact["data"]["chunk"].as_str().unwrap().is_empty());
    let denied = engine
        .invoke("ci_status", json!({"trustProviders":true}))
        .unwrap();
    assert_eq!(denied["status"], "error");
}

#[test]
fn context_and_graph_analytics_are_source_bound() {
    let (_dir, mut engine) = fixture();
    let context = invoke(&mut engine, "ci_context", json!({"query":"helper"}));
    assert!(
        context["data"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["text"].as_str().is_some_and(|t| t.contains("fn helper")))
    );
    let analytics = invoke(&mut engine, "ci_status", json!({"mode":"analyze"}));
    assert!(
        !analytics["data"]["analytics"]["communities"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        analytics["data"]["analytics"]["pageRank"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["score"].as_f64().unwrap().is_finite())
    );
}

#[test]
fn warm_trace_rechecks_rows_replaced_by_a_different_connection() {
    let (_dir, mut engine) = fixture();
    let (snapshot, mut graph, _, _) = engine.index(&yoke::capture::Deadline::new(30000)).unwrap();
    let helper = graph.entities.iter().find(|e| e.name == "helper").unwrap();
    let args = json!({"snapshotId":snapshot.id, "entityIds":[helper.id], "depth":1,
                      "direction":"in", "relations":["calls"]});
    let trace = |engine: &mut Engine| engine.invoke("ci_trace", args.clone()).unwrap();
    let first = trace(&mut engine);
    assert_eq!(first["data"]["observations"].as_array().unwrap().len(), 2);
    assert_eq!(trace(&mut engine)["data"], first["data"]);
    let writer = rusqlite::Connection::open(engine.store.db.path().unwrap()).unwrap();
    let replace = |raw: &str| {
        assert_eq!(
            writer
                .execute(
                    "UPDATE graphs SET value=?1 WHERE id=?2",
                    [raw, snapshot.id.as_str()]
                )
                .unwrap(),
            1
        );
    };
    graph.observations.clear();
    replace(&serde_json::to_string(&graph).unwrap());
    assert_eq!(trace(&mut engine)["data"]["observations"], json!([]));
    replace("{}");
    assert_eq!(trace(&mut engine)["status"], "error");
}
