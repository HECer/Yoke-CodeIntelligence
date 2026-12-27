use std::process::Command;

#[test]
fn live_view_rejects_invalid_revision_before_replacing_the_saved_frame() {
    let html = include_str!("../src/explorer_live.html");
    let load = html
        .split_once("async function load()")
        .unwrap()
        .1
        .split_once("async function operation(")
        .unwrap()
        .0;
    let script = format!(
        r#"
const assert = require('node:assert/strict');
let snapshot=null, revision=null, allowed=false, header='0', reads=0;
const frame={{}}, document={{getElementById:()=>({{}})}};
function status(){{}}
async function request(){{
  return {{
    headers:new Headers({{
      'X-Yoke-Snapshot':'a'.repeat(64),
      'X-Yoke-Rebuild':'true',
      ...(header===null?{{}}:{{'X-Yoke-Revision':header}})
    }}),
    text:async()=>String(++reads)
  }};
}}
async function load(){load}
(async()=>{{
  await load();
  assert.equal(revision,0);
  header='42';
  await load();
  for(header of [null,'',' ','-1','+1','01','1e2','0x10','1.5','9007199254740992']){{
    await assert.rejects(load(),/Invalid captured view binding/);
    assert.equal(revision,42);
    assert.equal(frame.srcdoc,'2');
    assert.equal(reads,2);
  }}
}})().catch(error=>{{console.error(error);process.exitCode=1;}});
"#
    );
    let result = Command::new("node").args(["-e", &script]).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn canvas_labels_stay_inside_the_viewport_at_multiple_zoom_levels() {
    let html = include_str!("../src/explorer.html");
    let body = html
        .split_once("function drawNodeLabel(")
        .unwrap()
        .1
        .split_once("function draw(")
        .unwrap()
        .0;
    let script = format!(
        r#"
const assert = require('node:assert/strict');
function drawNodeLabel({body}
const width=280, height=400;
let calls=0,outline=null,saved=false;
const transform={{x:30,y:-15}};
const ctx={{
  measureText(text){{return {{width:Array.from(text).length*8}};}},
  save(){{assert.equal(saved,false);saved=true;}},
  restore(){{assert.equal(saved,true);saved=false;}},
  strokeText(...args){{
    assert.ok(saved);
    assert.equal(this.strokeStyle,'#10171d');
    assert.equal(this.lineWidth*transform.scale,3);
    assert.equal(this.lineJoin,'round');
    outline=args;
  }},
  fillText(text,left,baseline,limit){{
    assert.equal(saved,false);
    assert.deepEqual(outline,[text,left,baseline,limit]);
    outline=null;
    const {{scale,x,y}}=transform;
    assert.ok(left*scale+x>=0);
    assert.ok((left+Math.min(limit,this.measureText(text).width))*scale+x<=width);
    assert.ok(baseline*scale+y>=0 && baseline*scale+y<=height);
    assert.ok(text==='validate' || text==='a'.repeat(54)+'🌍…');
    calls++;
  }}
}};
for(const scale of [.08,1,2.5]){{
  transform.scale=scale;
  for(const [x,y] of [[1,1],[279,1],[279,399],[140,200]]){{
    const node={{x:(x-transform.x)/scale,y:(y-transform.y)/scale}};
    drawNodeLabel(node,'validate');
    drawNodeLabel(node,'a'.repeat(54)+'🌍long');
  }}
  drawNodeLabel({{x:-1000,y:100}},'outside');
}}
assert.equal(calls,24);
"#
    );
    let result = Command::new("node").args(["-e", &script]).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn frame_scheduler_completes_once_when_animation_frames_starve_or_race() {
    let html = include_str!("../src/explorer.html");
    let body = html
        .split_once("function scheduleFrame(")
        .unwrap()
        .1
        .split_once("function startLayout(")
        .unwrap()
        .0;
    let scheduler = format!("function scheduleFrame({body}");
    let script = format!(
        r#"{scheduler}
const assert=require('node:assert/strict');
for(const first of ['timer','frame','cancel']){{
 let timer,frame,calls=0,cause;const cleared=[],cancelled=[];
 global.setTimeout=fn=>{{timer=fn;return 99;}};global.clearTimeout=id=>cleared.push(id);
 global.requestAnimationFrame=fn=>{{frame=fn;return 7;}};global.cancelAnimationFrame=id=>cancelled.push(id);
 const cancel=scheduleFrame(value=>{{calls++;cause=value;}});
 if(first==='cancel')cancel();else if(first==='timer')timer();else frame();
 timer();frame();timer();frame();
 assert.equal(calls,first==='cancel'?0:1,'scheduler callback count for '+first);
 if(first!=='cancel')assert.equal(cause,first==='timer','winner type for '+first);
 assert(cleared.includes(99),'pending timer cancelled');assert(cancelled.includes(7),'pending animation frame cancelled');
}}
"#
    );
    let result = Command::new("node")
        .args(["-e", &script])
        .output()
        .expect("Host Node runtime required for offline explorer scheduler checks");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn first_throttled_timer_finishes_bounded_layout_and_preserves_all_observations() {
    let html = include_str!("../src/explorer.html");
    let body = html
        .split_once("function startLayout(")
        .unwrap()
        .1
        .split_once("function fit(")
        .unwrap()
        .0;
    let layout = format!("function startLayout({body}");
    let script = format!(
        r#"
const assert=require('node:assert/strict');
const FORCE_STEPS=48;
for(const [nodeCount,edgeCount] of [[100,0],[101,5000]]){{
 let layoutVersion=0,layoutRunning=false,positions=new Map(),draws=0,status='',pending=[];
 const shown=Array.from({{length:nodeCount}},(_,i)=>({{id:String(i)}}));
 const visibleEdges=Array.from({{length:edgeCount}},(_,i)=>({{id:String(i),source:String(i%nodeCount),target:String((i+1)%nodeCount)}}));
 const unchanged=JSON.stringify(visibleEdges),image={{disabled:false}};
 const $=id=>id==='layout'?{{value:'force'}}:image;
 function fit(){{}}function scheduleDraw(){{}}function updateStatus(value){{status=value||'ready';}}
 function renderNow(){{draws++;image.disabled=layoutRunning;}}
 function scheduleFrame(callback){{pending.push(callback);}}
 {layout}
 startLayout();assert.equal(pending.length,1);assert.equal(layoutRunning,true);assert.equal(image.disabled,true);
 pending.shift()(true);
 assert.equal(layoutRunning,false);assert.equal(pending.length,0,'no nested timer chain after timer winner');
 assert.equal(draws,1,'synchronous final rendering');assert.equal(image.disabled,false);assert.equal(status,'ready');
 assert.equal(positions.size,nodeCount);assert([...positions.values()].every(p=>Number.isFinite(p.x)&&Number.isFinite(p.y)));
 assert.equal(JSON.stringify(visibleEdges),unchanged,'layout sampling must preserve all observations');
}}
"#
    );
    let result = Command::new("node")
        .args(["-e", &script])
        .output()
        .expect("Host Node runtime required for offline explorer layout checks");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
