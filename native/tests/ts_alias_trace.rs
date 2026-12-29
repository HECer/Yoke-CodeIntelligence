use serde_json::{Value, json};
use std::fs;
use yoke::{Engine, capture::Deadline};

fn incoming(engine: &mut Engine, snapshot: &str, id: &str) -> Value {
    let result = engine
        .invoke(
            "ci_trace",
            json!({
                "snapshotId": snapshot, "entityIds": [id], "relations": ["calls"],
                "depth": 1, "direction": "in"
            }),
        )
        .unwrap();
    assert_eq!(result["status"], "ok", "{result}");
    result["data"].clone()
}

#[test]
fn captured_paths_bind_renamed_calls_without_shadow_or_live_config_leakage() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("src/math.ts"),
        "export function calc(x = 1, y?: string, ...rest: number[]) { return x; }",
    )
    .unwrap();
    fs::write(
        root.join("src/other.ts"),
        "export function calc() { return 2; }",
    )
    .unwrap();
    let config = root.join("tsconfig.json");
    fs::write(
        &config,
        r#"{"compilerOptions":{"baseUrl":".","paths":{"@/*":["./missing/*","./src/*"]}}}"#,
    )
    .unwrap();
    let code = "// Grüße 🦀\nimport { calc as run } from '@/math';\nexport function render() { run(); run(1, undefined, 2, 3); }\nfunction shadow(run: () => void) { run(); }";
    fs::write(root.join("ui.tsx"), code).unwrap();
    let mut engine = Engine::open(root).unwrap();
    let (old, graph, _, _) = engine.index(&Deadline::new(30000)).unwrap();
    let target = graph
        .entities
        .iter()
        .find(|e| e.path == "src/math.ts" && e.name == "calc")
        .unwrap();
    let data = incoming(&mut engine, &old.id, &target.id);
    let edges = data["observations"].as_array().unwrap();
    assert_eq!(edges.len(), 2, "{data}");
    assert!(
        edges
            .iter()
            .all(|o| o["producer"] == "yoke-ts-paths-1" && o["resolution"] == "heuristic")
    );
    assert_eq!(data["pathResolution"]["status"], "heuristic");
    let caller = graph.entities.iter().find(|e| e.name == "render").unwrap();
    let mut args = json!({
        "entityIds":[caller.id], "snapshotId":old.id, "direction":"out",
        "depth":1, "relations":["calls"], "resolutions":["heuristic"]
    });
    let outgoing = engine.invoke("ci_trace", args.clone()).unwrap();
    assert_eq!(outgoing["data"]["observations"], data["observations"]);
    args["resolutions"] = json!(["syntactic"]);
    let filtered = engine.invoke("ci_trace", args).unwrap();
    assert_eq!(filtered["status"], "ok");
    assert!(filtered["data"].get("pathResolution").is_none());
    assert!(
        filtered["data"]["observations"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["producer"] != "yoke-ts-paths-1")
    );
    let evidence = data["evidence"].as_array().unwrap();
    assert_eq!(evidence.len(), 2);
    assert_ne!(evidence[0]["startByte"], evidence[1]["startByte"]);
    for site in evidence {
        assert_eq!(site["startLine"], 3);
        assert!(code[site["startByte"].as_u64().unwrap() as usize..].starts_with("run("));
    }
    fs::write(
        &config,
        r#"{"compilerOptions":{"paths":{"@/*":["../escape/*"]}}}"#,
    )
    .unwrap();
    let (next, graph, _, _) = engine.index(&Deadline::new(30000)).unwrap();
    let other = graph
        .entities
        .iter()
        .find(|e| e.path == "src/math.ts" && e.name == "calc")
        .unwrap();
    assert_eq!(
        incoming(&mut engine, &next.id, &other.id)["observations"],
        json!([])
    );
    assert_eq!(incoming(&mut engine, &old.id, &target.id), data);
}

#[test]
fn only_named_value_imports_of_exported_functions_are_candidates() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("sub")).unwrap();
    fs::write(
        root.join("tsconfig.json"),
        r#"{"compilerOptions":{"paths":{"@/*":["./*"]}}}"#,
    )
    .unwrap();
    fs::write(root.join("sub/tsconfig.json"), "{}").unwrap();
    fs::write(root.join("math.ts"), "export function calc(x: number) { return x; } function hidden() {} export default function other() {}").unwrap();
    for (path, code) in [
        ("type.ts", "import type { calc } from '@/math'; calc(1);"),
        (
            "specifier.ts",
            "import { type calc } from '@/math'; calc(1);",
        ),
        ("sub/ui.ts", "import { calc } from '@/math'; calc(1);"),
        (
            "private.ts",
            "import { hidden, other } from '@/math'; hidden(); other();",
        ),
        ("bad.ts", "import { calc } from '@/math'; calc();"),
    ] {
        fs::write(root.join(path), code).unwrap();
    }
    let mut engine = Engine::open(root).unwrap();
    let (snap, graph, _, _) = engine.index(&Deadline::new(30000)).unwrap();
    for name in ["calc", "hidden", "other"] {
        let entity = graph
            .entities
            .iter()
            .find(|e| e.path == "math.ts" && e.name == name)
            .unwrap();
        assert_eq!(
            incoming(&mut engine, &snap.id, &entity.id)["observations"],
            json!([]),
            "{name}"
        );
    }
}

#[test]
fn unsupported_configs_report_limits_and_preserve_ordinary_calls() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("main.ts"),
        "function calc() {} function caller() { calc(); }",
    )
    .unwrap();
    let mut engine = Engine::open(root).unwrap();
    for (config, reason) in [
        (r#"{"extends":"../base.json"}"#, "unsupported_extends"),
        (
            r#"{"compilerOptions":{},"compilerOptions":{}}"#,
            "unsupported_config",
        ),
    ] {
        fs::write(root.join("tsconfig.json"), config).unwrap();
        let (snap, graph, _, _) = engine.index(&Deadline::new(30000)).unwrap();
        let target = graph.entities.iter().find(|e| e.name == "calc").unwrap();
        let data = incoming(&mut engine, &snap.id, &target.id);
        assert_eq!(data["pathResolution"]["status"], reason);
        assert_eq!(data["complete"], false);
        assert_eq!(data["observations"].as_array().unwrap().len(), 1);
    }
}
