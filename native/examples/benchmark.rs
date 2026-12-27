use anyhow::Result;
use serde_json::{Value, json};
use std::{fs, time::Instant};
use yoke::{Engine, capture::Deadline};

fn query_name(count: usize) -> String {
    // Keep the historical target whenever the fixture contains it.
    format!("work_{}", 123.min(count - 1))
}

fn verify_hit(reply: &Value, snapshot_id: &str, name: &str) -> Result<()> {
    anyhow::ensure!(
        reply["status"] == "ok" && reply["snapshotId"] == snapshot_id,
        "Expected a successful query against the original snapshot"
    );
    anyhow::ensure!(
        reply["data"]["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["name"] == name)),
        "Expected an exact hit for {name} in the first five results"
    );
    Ok(())
}

fn main() -> Result<()> {
    let count = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "500".into())
        .parse::<usize>()?;
    anyhow::ensure!((10..=10000).contains(&count), "Expected 10..10000 files");
    let fixture = tempfile::Builder::new()
        .prefix("yoke-benchmark-")
        .tempdir()?;
    for i in 0..count {
        fs::write(
            fixture.path().join(format!("unit_{i}.rs")),
            format!(
                "// WHY: synthetic measurement fixture\npub fn work_{i}(x:u32)->u32{{ x + 1 }}\npub fn run_{i}()->u32{{work_{i}(3)}}\n"
            ),
        )?;
    }
    let mut engine = Engine::open(fixture.path())?;
    let started = Instant::now();
    let (snapshot, graph, parsed, reused) = engine.index(&Deadline::new(120000))?;
    let cold = started.elapsed().as_secs_f64() * 1000.0;
    let started = Instant::now();
    let (_, _, warm_parsed, warm_reused) = engine.index(&Deadline::new(120000))?;
    let warm = started.elapsed().as_secs_f64() * 1000.0;
    fs::write(
        fixture.path().join("unit_0.rs"),
        "pub fn changed(x:u32)->u32{x+2}\n",
    )?;
    let started = Instant::now();
    let (_, _, change_parsed, change_reused) = engine.index(&Deadline::new(120000))?;
    let change = started.elapsed().as_secs_f64() * 1000.0;
    let name = query_name(count);
    let started = Instant::now();
    let found = engine.invoke(
        "ci_find",
        json!({"snapshotId":snapshot.id,"query":name,"limit":5}),
    )?;
    let query = started.elapsed().as_secs_f64() * 1000.0;
    verify_hit(&found, &snapshot.id, &name)?;
    println!(
        "{}",
        json!({"kind":"synthetic-native-microbenchmark","version":env!("CARGO_PKG_VERSION"),"files":count,"entities":graph.entities.len(),"observations":graph.observations.len(),"coldMs":cold,"unchangedStrictCaptureMs":warm,"oneFileChangeMs":change,"explicitSnapshotQueryMs":query,"cold":{"parsed":parsed,"reused":reused},"unchanged":{"parsed":warm_parsed,"reused":warm_reused},"oneFileChange":{"parsed":change_parsed,"reused":change_reused},"queryStatus":found["status"],"limitations":["One synthetic corpus and one process; no upstream comparison, whole-agent token/cost measurement or cross-platform performance claim."]})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_target_exists_at_fixture_boundaries() {
        assert_eq!(query_name(10), "work_9");
        assert_eq!(query_name(123), "work_122");
        assert_eq!(query_name(124), "work_123");
        assert_eq!(query_name(500), "work_123");
    }

    #[test]
    fn successful_status_alone_is_insufficient() {
        let mut reply = json!({"status":"ok","snapshotId":"old","data":{"items":[]}});
        assert!(verify_hit(&reply, "old", "work_9").is_err());
        reply["data"]["items"] = json!([{"name":"work_90"}]);
        assert!(verify_hit(&reply, "old", "work_9").is_err());
        reply["data"]["items"] = json!([{"name":"work_90"}, {"name":"work_9"}]);
        verify_hit(&reply, "old", "work_9").unwrap();
        assert!(verify_hit(&reply, "new", "work_9").is_err());
        reply["status"] = json!("error");
        assert!(verify_hit(&reply, "old", "work_9").is_err());
    }
}
