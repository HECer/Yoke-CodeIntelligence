//! Supplement unresolved native calls at query time. Stored graphs, graph views
//! and the extraction epochs used to replay them remain byte-for-byte unchanged.
use crate::{
    capture::{self, Deadline},
    model::{Graph, Snapshot, identity},
    resolution::Resolver,
    store::Store,
};
use anyhow::Result;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const PRODUCER: &str = "yoke-ts-paths-1";
const MAX_CONFIG: usize = 256 * 1024;

fn candidate<'a>(config: &Value, module: &str, paths: &HashSet<&'a str>) -> Option<&'a str> {
    if module.starts_with('.') || module.contains('*') || crate::paths::normalized(module).is_err()
    {
        return None;
    }
    let options = config.get("compilerOptions")?;
    let rules = options.get("paths")?.as_object()?;
    if rules.len() > 128 {
        return None;
    }
    let base = match options.get("baseUrl") {
        None => "",
        Some(v) => {
            let raw = v.as_str()?;
            if raw.starts_with('/') {
                return None;
            }
            let base = raw.strip_prefix("./").unwrap_or(raw).trim_end_matches('/');
            if !matches!(base, "" | ".") {
                crate::paths::normalized(base).ok()?;
            }
            base
        }
    };
    let (targets, capture) = if let Some(exact) = rules.get(module) {
        (exact, "")
    } else {
        let mut matches = rules
            .iter()
            .filter_map(|(key, targets)| {
                let (prefix, suffix) = key.split_once('*')?;
                let capture = module.strip_prefix(prefix)?.strip_suffix(suffix)?;
                Some((prefix.len(), targets, capture))
            })
            .collect::<Vec<_>>();
        matches.sort_unstable_by_key(|r| r.0);
        let (length, targets, capture) = matches.pop()?;
        if matches.last().is_some_and(|r| r.0 == length) {
            return None;
        }
        (targets, capture)
    };
    let targets = targets.as_array()?;
    if targets.len() > 16 {
        return None;
    }
    for target in targets {
        let pattern = target.as_str()?;
        if pattern.len() > 4096 || pattern.matches('*').count() > 1 {
            return None;
        }
        let substituted = pattern.replacen('*', capture, 1);
        let relative = substituted.strip_prefix("./").unwrap_or(&substituted);
        let stem = if matches!(base, "" | ".") {
            relative.to_owned()
        } else {
            format!("{base}/{relative}")
        };
        crate::paths::normalized(&stem).ok()?;
        for suffix in [
            "",
            ".ts",
            ".tsx",
            ".js",
            ".jsx",
            "/index.ts",
            "/index.tsx",
            "/index.js",
            "/index.jsx",
        ] {
            if let Some(path) = paths.get(format!("{stem}{suffix}").as_str()) {
                return Some(*path);
            }
        }
    }
    None
}

pub(crate) fn trace(
    store: &Store,
    snapshot: &Snapshot,
    graph: &Graph,
    args: &Value,
    deadline: &Deadline,
) -> Result<Value> {
    let mut replacements = HashMap::new();
    let mut status = None;
    if let Some(file) = snapshot.files.iter().find(|f| f.path == "tsconfig.json")
        && args["relations"]
            .as_array()
            .is_none_or(|r| r.iter().any(|v| v == "calls"))
        && args["resolutions"]
            .as_array()
            .is_none_or(|r| r.iter().any(|v| v == "heuristic"))
    {
        status = Some(if file.size > MAX_CONFIG {
            "config_limit"
        } else {
            let scope = capture::source_scope_policy(store, snapshot)?;
            let view = scope.source_view(&file.path)?;
            match crate::json::parse(view.text().as_bytes(), MAX_CONFIG) {
                Ok(config) if config.get("extends").is_some() => "unsupported_extends",
                Ok(config) if config["compilerOptions"]["paths"].is_object() => supplement(
                    &scope,
                    snapshot,
                    graph,
                    args,
                    &config,
                    deadline,
                    &mut replacements,
                )?,
                Ok(_) => "no_paths",
                Err(_) => "unsupported_config",
            }
        });
    }
    let mut result = crate::query::trace_with_overrides(graph, args, deadline, &replacements)?;
    if let Some(status) = status {
        result["pathResolution"] = serde_json::json!({
            "producer": PRODUCER, "status": status, "complete": false
        });
    }
    Ok(result)
}

fn supplement(
    scope: &capture::CapturedSourceScope<'_>,
    snapshot: &Snapshot,
    graph: &Graph,
    args: &Value,
    config: &Value,
    deadline: &Deadline,
    replacements: &mut HashMap<usize, crate::model::Observation>,
) -> Result<&'static str> {
    let paths: HashSet<_> = snapshot.files.iter().map(|f| f.path.as_str()).collect();
    let entities: HashMap<_, _> = graph.entities.iter().map(|e| (e.id.as_str(), e)).collect();
    let outgoing = args["direction"].as_str().unwrap_or("out") == "out" && args["depth"] == 1;
    let incoming = args["direction"] == "in" && args["depth"] == 1;
    let requested: HashSet<_> = args["entityIds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|id| entities.get(id.as_str()?).map(|e| e.path.as_str()))
        .collect();
    let mut imports: HashMap<&str, HashMap<String, &str>> = HashMap::new();
    let mut selected = HashSet::new();
    for edge in &graph.observations {
        deadline.check()?;
        if edge.relation != "imports" {
            continue;
        }
        let Some(owner) = entities.get(edge.source.as_str()) else {
            continue;
        };
        if !matches!(
            owner.language.as_str(),
            "typescript" | "tsx" | "javascript" | "jsx"
        ) {
            continue;
        }
        if outgoing && !requested.contains(owner.path.as_str()) {
            continue;
        }
        let Some(target) = candidate(config, &edge.target_label, &paths) else {
            continue;
        };
        if incoming && !requested.contains(target) {
            continue;
        }
        let path = owner.path.as_str();
        if path
            .match_indices('/')
            .any(|(i, _)| paths.contains(format!("{}/tsconfig.json", &path[..i]).as_str()))
        {
            continue;
        }
        imports
            .entry(path)
            .or_default()
            .insert(edge.target_label.clone(), target);
        selected.insert(path);
        selected.insert(target);
    }
    if imports.is_empty() {
        return Ok("no_candidates");
    }
    let relevant: Vec<_> = graph
        .entities
        .iter()
        .filter(|e| selected.contains(e.path.as_str()))
        .cloned()
        .collect();
    let epochs: HashMap<_, _> = relevant
        .iter()
        .filter(|e| e.kind == "file")
        .filter_map(|e| {
            Some((
                e.path.as_str(),
                crate::analysis::AnalyzerEpoch::parse(&e.producer).ok()?,
            ))
        })
        .collect();
    let mut records = Vec::new();
    let mut remaining = 16_000_000usize;
    for file in &snapshot.files {
        if !selected.contains(file.path.as_str()) {
            continue;
        }
        deadline.check()?;
        let Some(left) = remaining.checked_sub(file.size) else {
            return Ok("source_limit");
        };
        remaining = left;
        let Some(&epoch) = epochs.get(file.path.as_str()) else {
            continue;
        };
        let view = scope.source_view(&file.path)?;
        let data = crate::source_encoding::extract(epoch, file, &view, deadline)?.resolution;
        records.push((file.path.clone(), data));
    }
    let resolver = Resolver::new(&relevant, records, deadline)?;
    let evidence: HashMap<_, _> = graph.evidence.iter().map(|e| (e.id.as_str(), e)).collect();
    for (index, edge) in graph.observations.iter().enumerate() {
        if edge.relation != "calls" || edge.target.is_some() {
            continue;
        }
        deadline.check()?;
        let [id] = edge.evidence_ids.as_slice() else {
            continue;
        };
        let Some(site) = evidence.get(id.as_str()) else {
            continue;
        };
        let Some(modules) = imports.get(site.path.as_str()) else {
            continue;
        };
        let Some(target) = resolver.named_call_target(site, &edge.target_label, modules) else {
            continue;
        };
        let mut edge = edge.clone();
        edge.id = identity(&(PRODUCER, &edge.id, target));
        edge.target = Some(target.to_owned());
        edge.resolution = "heuristic".into();
        edge.producer = PRODUCER.into();
        replacements.insert(index, edge);
    }
    Ok("heuristic")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_then_longest_prefix_and_no_unsafe_fallback() {
        let files = HashSet::from(["src/x.ts", "lib/x.ts", "lib/x/index.ts"]);
        let select = |rules: Value, base: &str| {
            candidate(
                &json!({"compilerOptions":{"baseUrl":base,"paths":rules}}),
                "@/lib/x",
                &files,
            )
        };
        let rules = json!({"@/*":["*"],"@/lib/*":["src/*"]});
        assert_eq!(select(rules.clone(), "."), Some("src/x.ts"));
        assert_eq!(select(rules, "/"), None);
        assert_eq!(
            select(json!({"@/lib/x":["lib/x"], "@/lib/*":["src/*"]}), "./"),
            Some("lib/x.ts")
        );
        for invalid in ["../lib/*", "/lib/*", "C:/lib/*", "lib/**", "node_modules/*"] {
            assert_eq!(select(json!({"@/lib/*":[invalid,"src/*"]}), "."), None);
        }
    }
}
