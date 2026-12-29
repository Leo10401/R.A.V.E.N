use crate::{DiagramScene, LayoutNode};
use std::collections::HashMap;

#[inline]
fn snap4(v: f32) -> i32 {
    ((v / 4.0).round() as i32) * 4
}

fn xml_escape(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max_chars.saturating_sub(1)).collect::<String>())
    }
}

/// Renders a self-contained editorial HTML + inline SVG document strictly adhering to
/// `cathrynlavery/diagram-design`:
/// - Obsidian Instrument brand tokens (`paper #090A0C`, `paper-2 #13161C`, `ink #F3F4F6`, single
///   focal `accent #F59E0B` capped at ≤2 focal nodes, WCAG 4.5:1+ contrast).
/// - Strict 4px grid geometry, zero drop-shadows, zero rainbow fills.
/// - Orthogonal connectors ONLY (`r=8` rounded right-angle elbows or aligned `<line>`), with
///   opaque label masks drawn BEFORE nodes (8px stroke gap) and ALL-CAPS ≤14-char Geist Mono labels.
/// - Accessible SVG contract (`role="img"`, `aria-labelledby`, `<title>` first child before `<defs>`).
/// - `animation.md` static-first live `reveal` + `step` controller (`480ms` step, `720ms` hold,
///   `pathLength="1"` stroke draw, Play/Pause/Replay/Prev/Next) + optional Live SSE stream listener.
pub fn render_editorial_html(scene: &DiagramScene, sse_url: Option<&str>) -> String {
    // 1. Respect `diagram-design` complexity budget (target density 4/10, ≤9 nodes per schematic).
    let mut nodes: Vec<LayoutNode> = scene.nodes.iter().take(9).cloned().collect();
    if nodes.is_empty() {
        nodes.push(LayoutNode {
            id: "idle".into(),
            label: "R.A.V.E.N Live Canvas".into(),
            kind: "focal".into(),
            sublabel: Some("READY · SPEAK OR TYPE".into()),
            group: Some("SYSTEM".into()),
            x: 48.0,
            y: 64.0,
            width: 224.0,
            height: 68.0,
            focused: true,
        });
    }

    // 2. Dispatch to the exact visual archetype chosen by the model (`SEQUENCE`, `TIMELINE`,
    //    `LAYER_STACK`, `COMPARISON`/`QUADRANT`, or default `ARCHITECTURE`/`FLOWCHART` DAG)!
    let dtype_upper = scene
        .diagram_type
        .as_deref()
        .unwrap_or("ARCHITECTURE")
        .to_uppercase();

    // Enforce `diagram-design` focal accent rule: strictly 1-2 focal elements max!
    let mut focal_ids: Vec<String> = nodes
        .iter()
        .filter(|n| n.focused || n.kind.eq_ignore_ascii_case("focal"))
        .map(|n| n.id.clone())
        .collect();
    if focal_ids.is_empty() {
        if let Some(last) = nodes.last() {
            focal_ids.push(last.id.clone());
        }
    }
    focal_ids.truncate(2);

    let (svg_w, svg_h, zones_svg, edges_svg, masks_svg, nodes_svg) =
        if dtype_upper.contains("SEQUENCE") {
            render_sequence_svg(&nodes, &scene.edges, &focal_ids)
        } else if dtype_upper.contains("TIMELINE") || dtype_upper.contains("STEPS") {
            render_timeline_svg(&nodes, &scene.edges, &focal_ids)
        } else if dtype_upper.contains("LAYER") || dtype_upper.contains("STACK") {
            render_layer_stack_svg(&nodes, &scene.edges, &focal_ids)
        } else if dtype_upper.contains("COMPARISON") || dtype_upper.contains("QUADRANT") {
            render_comparison_svg(&nodes, &focal_ids)
        } else {
            render_dag_svg(&mut nodes, &scene.edges, &focal_ids)
        };

    let diagram_type = dtype_upper;
    let h1_title = scene
        .title
        .as_deref()
        .unwrap_or("R.A.V.E.N Live Visual Explanation");
    let callout = scene
        .active_spoken_cue
        .as_deref()
        .unwrap_or("Speak a question or run a command — this schematic updates live in real time.");

    let total_steps = nodes.len().clamp(1, 8);
    let motion_total_ms = total_steps * 720;

    let sse_script = if let Some(url) = sse_url {
        format!(
            r#"
  // Live Server-Sent Events listener — hot-swaps <figure> in-place and runs live step-by-step reveal!
  function bindController(fig) {{
    const figItems = Array.from(fig.querySelectorAll('[data-motion-item]'));
    const figReadout = fig.querySelector('#voice-os-step-readout');
    let maxS = 1;
    figItems.forEach(el => {{
      const s = parseInt(el.getAttribute('data-step') || '1', 10);
      if (s > maxS) maxS = s;
    }});
    let cur = 0;
    let tmr = null;
    function setS(step) {{
      cur = Math.max(0, Math.min(maxS, step));
      figItems.forEach(el => {{
        const s = parseInt(el.getAttribute('data-step') || '1', 10);
        el.classList.toggle('is-visible', s <= cur);
      }});
      fig.setAttribute('data-frame', cur >= maxS ? 'end' : 'active');
      if (figReadout) figReadout.textContent = 'Step ' + cur + ' / ' + maxS;
    }}
    function clr() {{ if (tmr) {{ clearTimeout(tmr); tmr = null; }} }}
    function stepNext() {{
      clr();
      if (cur < maxS) {{
        setS(cur + 1);
        if (cur < maxS) tmr = setTimeout(stepNext, 720);
      }}
    }}
    fig.querySelectorAll('[data-act]').forEach(btn => {{
      btn.addEventListener('click', () => {{
        const a = btn.getAttribute('data-act');
        if (a === 'play') {{ if (cur >= maxS) setS(0); stepNext(); }}
        else if (a === 'pause') clr();
        else if (a === 'replay') {{ clr(); setS(0); setTimeout(stepNext, 160); }}
        else if (a === 'prev') {{ clr(); setS(cur - 1); }}
        else if (a === 'next') {{ clr(); setS(cur + 1); }}
      }});
    }});
    fig.classList.add('motion-ready');
    setS(0);
    tmr = setTimeout(stepNext, 160);
  }}
  try {{
    const es = new EventSource("{url}");
    let lastRev = null;
    es.onmessage = async (ev) => {{
      if (!ev.data) return;
      if (lastRev !== null && ev.data !== lastRev) {{
        const res = await fetch('/?t=' + Date.now());
        const txt = await res.text();
        const doc = new DOMParser().parseFromString(txt, 'text/html');
        const nextFig = doc.querySelector('[data-motion-root]');
        const curFig = document.querySelector('[data-motion-root]');
        if (nextFig && curFig) {{
          curFig.replaceWith(nextFig);
          bindController(nextFig);
        }}
      }}
      lastRev = ev.data;
    }};
  }} catch (_) {{}}"#
        )
    } else {
        String::new()
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1"/>
<title>{title_esc} — R.A.V.E.N Diagram Design</title>
<link rel="preconnect" href="https://fonts.googleapis.com"/>
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin/>
<link href="https://fonts.googleapis.com/css2?family=Geist+Mono:wght@400;500&family=Geist:wght@400;500;600&family=Instrument+Serif:ital@0;1&display=swap" rel="stylesheet"/>
<style>
  /* Brand Profile: Voice-OS Obsidian Instrument (onboarded to cathrynlavery/diagram-design) */
  :root {{
    --paper: #090A0C;
    --paper-2: #13161C;
    --ink: #F3F4F6;
    --ink-strong: #090A0C;
    --muted: #A1A9B8;
    --soft: #7E8799;
    --rule: rgba(243, 244, 246, 0.12);
    --rule-solid: rgba(191, 192, 192, 0.28);
    --accent: #F59E0B;
    --accent-tint: rgba(245, 158, 11, 0.11);
    --link: #739FDF;

    --motion-fast: 160ms;
    --motion-step: 480ms;
    --motion-hold: 720ms;
    --motion-total: {motion_total_ms}ms;
    --motion-ease: cubic-bezier(.2, .8, .2, 1);
  }}

  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  body {{
    background: var(--paper);
    color: var(--ink);
    font-family: 'Geist', -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;
    padding: 32px 40px;
    min-height: 100vh;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }}

  header.editorial-head {{
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 24px;
    border-bottom: 1px solid var(--rule);
    padding-bottom: 16px;
  }}
  .kicker {{
    font-family: 'Geist Mono', Consolas, monospace;
    font-size: 11px;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--accent);
    margin-bottom: 6px;
  }}
  h1 {{
    font-family: 'Instrument Serif', Georgia, serif;
    font-weight: 400;
    font-size: 34px;
    line-height: 1.12;
    color: var(--ink);
  }}
  p.callout {{
    font-family: 'Instrument Serif', Georgia, serif;
    font-style: italic;
    font-size: 19px;
    color: var(--muted);
    margin-top: 6px;
    max-width: 780px;
  }}

  .figure-card {{
    background: var(--paper);
    border: 1px solid var(--rule);
    border-radius: 8px;
    padding: 24px;
    overflow-x: auto;
  }}
  svg {{
    display: block;
    width: 100%;
    max-width: {svg_w}px;
    height: auto;
  }}
  .eyebrow {{
    font-family: 'Geist Mono', Consolas, monospace;
    font-size: 10px;
    letter-spacing: 0.08em;
    fill: var(--soft);
  }}
  .eyebrow.accent-text {{ fill: var(--accent); }}
  .node-name {{
    font-family: 'Geist', -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;
    font-size: 14px;
    font-weight: 600;
    fill: var(--ink);
  }}
  .sublabel {{
    font-family: 'Geist Mono', Consolas, monospace;
    font-size: 10px;
    fill: var(--muted);
  }}
  .arrow-label {{
    font-family: 'Geist Mono', Consolas, monospace;
    font-size: 10px;
    letter-spacing: 0.08em;
    fill: var(--muted);
  }}

  /* diagram-design animation.md static-first live reveal & step contract */
  .motion-ready [data-motion-item] {{
    opacity: 0.12;
    transform: translateY(8px);
    transition: opacity var(--motion-step) var(--motion-ease),
                transform var(--motion-step) var(--motion-ease);
  }}
  .motion-ready [data-motion-item].is-visible,
  .motion-ready[data-frame="end"] [data-motion-item] {{
    opacity: 1;
    transform: none;
  }}
  .edge-draw {{
    stroke-dasharray: 1;
    stroke-dashoffset: 1;
    opacity: 0;
  }}
  .motion-ready .edge-group.is-visible .edge-draw {{
    opacity: 0.9;
    stroke-dashoffset: 0;
    transition: stroke-dashoffset var(--motion-step) var(--motion-ease), opacity var(--motion-fast) linear;
  }}

  .controls-bar {{
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-top: 8px;
  }}
  .btn-row {{ display: flex; gap: 8px; }}
  button.ctrl-btn {{
    background: var(--paper-2);
    color: var(--ink);
    border: 1px solid var(--rule-solid);
    border-radius: 6px;
    padding: 6px 12px;
    font-family: 'Geist Mono', Consolas, monospace;
    font-size: 11px;
    cursor: pointer;
  }}
  button.ctrl-btn:hover {{ border-color: var(--accent); color: var(--accent); }}
  .step-status {{
    font-family: 'Geist Mono', Consolas, monospace;
    font-size: 11px;
    color: var(--soft);
  }}

  @media (prefers-reduced-motion: reduce) {{
    *, *::before, *::after {{
      animation-duration: 0.001ms !important;
      transition-duration: 0.001ms !important;
    }}
    [data-motion-item] {{ opacity: 1 !important; transform: none !important; }}
    [data-motion-decorative], [data-motion-controls] {{ display: none !important; }}
  }}
  @media print {{
    [data-motion-controls], [data-motion-decorative] {{ display: none !important; }}
    [data-motion-item] {{ opacity: 1 !important; transform: none !important; }}
  }}
</style>
</head>
<body>
  <figure data-motion-root data-motion-mode="reveal" data-frame="static">
    <header class="editorial-head">
      <div>
        <div class="kicker">R.A.V.E.N · {type_esc}</div>
        <h1>{title_esc}</h1>
        <p class="callout">{callout_esc}</p>
      </div>
      <div class="step-status" aria-live="polite" id="voice-os-live-status">LIVE SYNC ACTIVE</div>
    </header>

    <div class="figure-card" style="margin-top: 16px;">
      <svg role="img" aria-labelledby="voice-os-schematic-title voice-os-schematic-desc" viewBox="0 0 {svg_w} {svg_h}" xmlns="http://www.w3.org/2000/svg">
        <title id="voice-os-schematic-title">{short_title_esc}</title>
        <desc id="voice-os-schematic-desc">{callout_esc}</desc>
        <defs>
          <marker id="arrow-muted" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
            <path d="M 0 1.5 L 9 5 L 0 8.5 z" fill="var(--muted)"/>
          </marker>
          <marker id="arrow-accent" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
            <path d="M 0 1.5 L 9 5 L 0 8.5 z" fill="var(--accent)"/>
          </marker>
        </defs>
{zones_svg}{edges_svg}{masks_svg}{nodes_svg}      </svg>
    </div>

    <div class="controls-bar" data-motion-controls>
      <div class="btn-row">
        <button type="button" class="ctrl-btn" data-act="play">Play</button>
        <button type="button" class="ctrl-btn" data-act="pause">Pause</button>
        <button type="button" class="ctrl-btn" data-act="replay">Replay</button>
        <button type="button" class="ctrl-btn" data-act="prev">Previous</button>
        <button type="button" class="ctrl-btn" data-act="next">Next</button>
      </div>
      <div class="step-status" id="voice-os-step-readout">Step {total_steps} / {total_steps}</div>
    </div>
  </figure>

<script>
(function() {{
  const root = document.querySelector('[data-motion-root]');
  if (!root) return;
  const items = Array.from(root.querySelectorAll('[data-motion-item]'));
  const readout = document.getElementById('voice-os-step-readout');
  const maxStep = {total_steps};
  let curStep = 0;
  let timer = null;

  function applyStep(step) {{
    curStep = Math.max(0, Math.min(maxStep, step));
    items.forEach(el => {{
      const s = parseInt(el.getAttribute('data-step') || '1', 10);
      el.classList.toggle('is-visible', s <= curStep);
    }});
    root.setAttribute('data-frame', curStep >= maxStep ? 'end' : 'active');
    if (readout) readout.textContent = 'Step ' + curStep + ' / ' + maxStep;
  }}

  function clearClock() {{
    if (timer) {{ clearTimeout(timer); timer = null; }}
  }}

  function tick() {{
    clearClock();
    if (curStep < maxStep) {{
      applyStep(curStep + 1);
      if (curStep < maxStep) {{
        timer = setTimeout(tick, 720);
      }}
    }}
  }}

  root.querySelectorAll('[data-act]').forEach(btn => {{
    btn.addEventListener('click', () => {{
      const act = btn.getAttribute('data-act');
      if (act === 'play') {{ if (curStep >= maxStep) applyStep(0); tick(); }}
      else if (act === 'pause') {{ clearClock(); }}
      else if (act === 'replay') {{ clearClock(); applyStep(0); setTimeout(tick, 160); }}
      else if (act === 'prev') {{ clearClock(); applyStep(curStep - 1); }}
      else if (act === 'next') {{ clearClock(); applyStep(curStep + 1); }}
    }});
  }});

  if (!window.location.search.includes('motion=static')) {{
    root.classList.add('motion-ready');
    applyStep(0);
    timer = setTimeout(tick, 160);
  }} else {{
    applyStep(maxStep);
  }}{sse_script}
}})();
</script>
</body>
</html>
"#,
        title_esc = xml_escape(h1_title),
        short_title_esc = xml_escape(&truncate_chars(h1_title, 58)),
        type_esc = xml_escape(&diagram_type),
        callout_esc = xml_escape(callout),
    )
}

fn render_node_box(
    idx: usize,
    n: &LayoutNode,
    nx: i32,
    ny: i32,
    nw: i32,
    nh: i32,
    is_focal: bool,
    step_num: usize,
) -> String {
    let kind_lc = n.kind.to_lowercase();
    let (fill, stroke, sw, dash) = if is_focal {
        ("var(--accent-tint)", "var(--accent)", "1.5", "")
    } else if kind_lc.contains("opt") || kind_lc.contains("async") {
        (
            "var(--paper-2)",
            "var(--rule-solid)",
            "1",
            r#" stroke-dasharray="4,3""#,
        )
    } else {
        ("var(--paper-2)", "var(--rule-solid)", "1", "")
    };

    let store_band =
        if kind_lc.contains("store") || kind_lc.contains("db") || kind_lc.contains("data") {
            format!(
                r#"    <line x1="{x1}" y1="{sy}" x2="{x2}" y2="{sy}" stroke="{stroke}" stroke-width="1"/>
"#,
                x1 = nx,
                x2 = nx + nw,
                sy = ny + 8
            )
        } else {
            String::new()
        };

    let eyebrow = format!("{:02} · {}", idx + 1, n.kind.to_uppercase());
    let title_txt = truncate_chars(&n.label, 28);
    let sub_txt = n
        .sublabel
        .as_deref()
        .map(|s| truncate_chars(&s.to_uppercase(), 30))
        .unwrap_or_else(|| {
            if is_focal {
                "ACTIVE FOCUS".into()
            } else {
                "VERIFIED STAGE".into()
            }
        });

    format!(
        r#"  <g data-motion-item data-step="{step_num}" class="node-group{focal_cls}">
    <rect x="{nx}" y="{ny}" width="{nw}" height="{nh}" rx="6" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{dash}/>
{store_band}    <text x="{tx}" y="{ey}" class="eyebrow{ey_cls}">{eb}</text>
    <text x="{tx}" y="{ty}" class="node-name">{tt}</text>
    <text x="{tx}" y="{sy}" class="sublabel">{st}</text>
  </g>
"#,
        focal_cls = if is_focal { " is-focal" } else { "" },
        ey_cls = if is_focal { " accent-text" } else { "" },
        tx = nx + 16,
        ey = ny + 20,
        ty = ny + 40,
        sy = ny + 56,
        eb = xml_escape(&truncate_chars(&eyebrow, 24)),
        tt = xml_escape(&title_txt),
        st = xml_escape(&sub_txt),
    )
}

/// Archetype 1: UML Sequence Diagram (actor boxes + vertical dashed lifelines + chronological arrows)
fn render_sequence_svg(
    nodes: &[LayoutNode],
    edges: &[crate::LayoutEdge],
    focal_ids: &[String],
) -> (i32, i32, String, String, String, String) {
    let actors = nodes.len().max(1);
    let pad_x = 48_i32;
    let actor_w = 176_i32;
    let actor_h = 64_i32;
    let gap_x = 56_i32;
    let top_y = 32_i32;

    let msg_count = edges.len().max(1) as i32;
    let msg_step_y = 56_i32;
    let svg_w = snap4((pad_x * 2 + (actors as i32) * actor_w + ((actors - 1) as i32) * gap_x) as f32).max(640);
    let svg_h = snap4((top_y + actor_h + 48 + msg_count * msg_step_y + 32) as f32).max(280);
    let lifeline_end = svg_h - 24;

    let mut actor_cx: HashMap<String, i32> = HashMap::new();
    let mut zones_svg = String::new();
    let mut nodes_svg = String::new();

    for (idx, n) in nodes.iter().enumerate() {
        let nx = snap4((pad_x + (idx as i32) * (actor_w + gap_x)) as f32);
        let cx = nx + actor_w / 2;
        actor_cx.insert(n.id.clone(), cx);
        let is_focal = focal_ids.contains(&n.id);

        zones_svg.push_str(&format!(
            r#"  <line x1="{cx}" y1="{y1}" x2="{cx}" y2="{lifeline_end}" stroke="var(--rule-solid)" stroke-width="1" stroke-dasharray="4,4"/>
"#,
            y1 = top_y + actor_h
        ));
        nodes_svg.push_str(&render_node_box(
            idx,
            n,
            nx,
            top_y,
            actor_w,
            actor_h,
            is_focal,
            1,
        ));
    }

    let mut edges_svg = String::new();
    let mut masks_svg = String::new();

    for (e_idx, e) in edges.iter().enumerate() {
        let Some(&x1) = actor_cx.get(&e.from) else {
            continue;
        };
        let Some(&x2) = actor_cx.get(&e.to) else {
            continue;
        };
        let y = snap4((top_y + actor_h + 44 + (e_idx as i32) * msg_step_y) as f32);
        let step_num = (e_idx + 2).clamp(2, 8);
        let is_focal = focal_ids.contains(&e.to) || focal_ids.contains(&e.from);
        let stroke = if is_focal { "var(--accent)" } else { "var(--muted)" };
        let marker = if is_focal { "url(#arrow-accent)" } else { "url(#arrow-muted)" };

        edges_svg.push_str(&format!(
            r#"  <g data-motion-item data-step="{step_num}" class="edge-group">
    <line x1="{x1}" y1="{y}" x2="{x2}" y2="{y}" stroke="{stroke}" stroke-width="1.5" marker-end="{marker}"/>
  </g>
"#
        ));

        let lbl = format!(
            "{:02} · {}",
            e_idx + 1,
            e.label.as_deref().unwrap_or("MESSAGE").trim().to_uppercase()
        );
        let capped = truncate_chars(&lbl, 18);
        let mid_x = (x1 + x2) / 2;
        let mask_w = snap4((capped.chars().count() as f32 * 7.2 + 12.0).max(48.0));
        masks_svg.push_str(&format!(
            r#"  <g data-motion-item data-step="{step_num}" class="edge-label-group">
    <rect x="{mx}" y="{my}" width="{mask_w}" height="16" rx="4" fill="var(--paper)"/>
    <text x="{mid_x}" y="{ty}" text-anchor="middle" class="arrow-label">{txt}</text>
  </g>
"#,
            mx = mid_x - mask_w / 2,
            my = y - 22,
            ty = y - 10,
            txt = xml_escape(&capped)
        ));
    }

    (svg_w, svg_h, zones_svg, edges_svg, masks_svg, nodes_svg)
}

/// Archetype 2: Horizontal Editorial Timeline / Steps (central spine rail + alternating cards)
fn render_timeline_svg(
    nodes: &[LayoutNode],
    _edges: &[crate::LayoutEdge],
    focal_ids: &[String],
) -> (i32, i32, String, String, String, String) {
    let count = nodes.len().max(1);
    let pad_x = 48_i32;
    let card_w = 200_i32;
    let card_h = 68_i32;
    let step_x = 188_i32;
    let spine_y = 148_i32;

    let svg_w = snap4((pad_x * 2 + card_w + ((count.saturating_sub(1)) as i32) * step_x) as f32).max(680);
    let svg_h = 296_i32;

    let mut zones_svg = format!(
        r#"  <line x1="{pad_x}" y1="{spine_y}" x2="{end_x}" y2="{spine_y}" stroke="var(--rule-solid)" stroke-width="2"/>
"#,
        end_x = svg_w - pad_x
    );
    let mut nodes_svg = String::new();

    for (idx, n) in nodes.iter().enumerate() {
        let nx = snap4((pad_x + (idx as i32) * step_x) as f32);
        let cx = nx + card_w / 2;
        let above = idx % 2 == 0;
        let ny = if above { 36 } else { spine_y + 44 };
        let stem_y1 = if above { ny + card_h } else { spine_y };
        let stem_y2 = if above { spine_y } else { ny };
        let is_focal = focal_ids.contains(&n.id);
        let dot_fill = if is_focal { "var(--accent)" } else { "var(--muted)" };
        let step_num = (idx + 1).clamp(1, 8);

        zones_svg.push_str(&format!(
            r#"  <g data-motion-item data-step="{step_num}">
    <line x1="{cx}" y1="{stem_y1}" x2="{cx}" y2="{stem_y2}" stroke="{dot_fill}" stroke-width="1.5"/>
    <circle cx="{cx}" cy="{spine_y}" r="5" fill="{dot_fill}" stroke="var(--paper)" stroke-width="2"/>
  </g>
"#
        ));
        nodes_svg.push_str(&render_node_box(idx, n, nx, ny, card_w, card_h, is_focal, step_num));
    }

    (svg_w, svg_h, zones_svg, String::new(), String::new(), nodes_svg)
}

/// Archetype 3: Architectural Layer Stack (full-width horizontal tiers stacked top-to-bottom)
fn render_layer_stack_svg(
    nodes: &[LayoutNode],
    edges: &[crate::LayoutEdge],
    focal_ids: &[String],
) -> (i32, i32, String, String, String, String) {
    let pad_x = 48_i32;
    let pad_y = 32_i32;
    let layer_w = 608_i32;
    let layer_h = 68_i32;
    let gap_y = 36_i32;
    let count = nodes.len().max(1) as i32;

    let svg_w = pad_x * 2 + layer_w;
    let svg_h = snap4((pad_y * 2 + count * layer_h + (count - 1).max(0) * gap_y) as f32).max(240);
    let mid_x = pad_x + layer_w / 2;

    let mut edges_svg = String::new();
    let mut masks_svg = String::new();
    let mut nodes_svg = String::new();

    for (idx, n) in nodes.iter().enumerate() {
        let ny = snap4((pad_y + (idx as i32) * (layer_h + gap_y)) as f32);
        let is_focal = focal_ids.contains(&n.id);
        let step_num = (idx + 1).clamp(1, 8);

        nodes_svg.push_str(&render_node_box(idx, n, pad_x, ny, layer_w, layer_h, is_focal, step_num));

        if idx + 1 < nodes.len() {
            let y1 = ny + layer_h;
            let y2 = ny + layer_h + gap_y;
            let next_id = &nodes[idx + 1].id;
            let edge_lbl = edges
                .iter()
                .find(|e| e.from == n.id && e.to == *next_id)
                .and_then(|e| e.label.clone())
                .unwrap_or_default()
                .to_uppercase();
            let stroke = if is_focal { "var(--accent)" } else { "var(--muted)" };
            let marker = if is_focal { "url(#arrow-accent)" } else { "url(#arrow-muted)" };

            edges_svg.push_str(&format!(
                r#"  <g data-motion-item data-step="{next_s}" class="edge-group">
    <line x1="{mid_x}" y1="{y1}" x2="{mid_x}" y2="{y2}" stroke="{stroke}" stroke-width="1.5" marker-end="{marker}"/>
  </g>
"#,
                next_s = (idx + 2).clamp(1, 8)
            ));
            if !edge_lbl.is_empty() {
                let capped = truncate_chars(&edge_lbl, 14);
                let my = (y1 + y2) / 2;
                let mw = snap4((capped.chars().count() as f32 * 7.2 + 12.0).max(40.0));
                masks_svg.push_str(&format!(
                    r#"  <g data-motion-item data-step="{next_s}" class="edge-label-group">
    <rect x="{mx}" y="{ry}" width="{mw}" height="16" rx="4" fill="var(--paper)"/>
    <text x="{tx}" y="{ty}" text-anchor="start" class="arrow-label">{txt}</text>
  </g>
"#,
                    next_s = (idx + 2).clamp(1, 8),
                    mx = mid_x + 12,
                    ry = my - 8,
                    tx = mid_x + 16,
                    ty = my + 3,
                    txt = xml_escape(&capped)
                ));
            }
        }
    }

    (svg_w, svg_h, String::new(), edges_svg, masks_svg, nodes_svg)
}

/// Archetype 4: Side-by-Side Comparison / 2x2 Quadrant Matrix
fn render_comparison_svg(
    nodes: &[LayoutNode],
    focal_ids: &[String],
) -> (i32, i32, String, String, String, String) {
    let pad_x = 48_i32;
    let pad_y = 40_i32;
    let card_w = 280_i32;
    let card_h = 72_i32;
    let col_gap = 48_i32;
    let row_gap = 32_i32;
    let rows = (nodes.len().max(1) + 1) / 2;

    let svg_w = pad_x * 2 + card_w * 2 + col_gap;
    let svg_h = snap4((pad_y * 2 + (rows as i32) * card_h + ((rows.saturating_sub(1)) as i32) * row_gap) as f32).max(220);

    let mid_x = pad_x + card_w + col_gap / 2;
    let mut zones_svg = format!(
        r#"  <line x1="{mid_x}" y1="24" x2="{mid_x}" y2="{by}" stroke="var(--rule)" stroke-width="1" stroke-dasharray="4,4"/>
"#,
        by = svg_h - 24
    );
    if rows >= 2 {
        let mid_y = pad_y + card_h + row_gap / 2;
        zones_svg.push_str(&format!(
            r#"  <line x1="24" y1="{mid_y}" x2="{rx}" y2="{mid_y}" stroke="var(--rule)" stroke-width="1" stroke-dasharray="4,4"/>
"#,
            rx = svg_w - 24
        ));
    }

    let mut nodes_svg = String::new();
    for (idx, n) in nodes.iter().enumerate() {
        let col_i = (idx % 2) as i32;
        let row_i = (idx / 2) as i32;
        let nx = pad_x + col_i * (card_w + col_gap);
        let ny = pad_y + row_i * (card_h + row_gap);
        let is_focal = focal_ids.contains(&n.id);
        let step_num = (idx + 1).clamp(1, 8);
        nodes_svg.push_str(&render_node_box(idx, n, nx, ny, card_w, card_h, is_focal, step_num));
    }

    (svg_w, svg_h, zones_svg, String::new(), String::new(), nodes_svg)
}

/// Archetype 5 (Default): 4px-grid Topological Architecture / Flowchart DAG with Orthogonal Elbows
fn render_dag_svg(
    nodes: &mut [LayoutNode],
    edges: &[crate::LayoutEdge],
    focal_ids: &[String],
) -> (i32, i32, String, String, String, String) {
    let mut rank_map: HashMap<String, usize> = HashMap::new();
    for n in nodes.iter() {
        rank_map.insert(n.id.clone(), 0);
    }
    let max_passes = nodes.len().min(9);
    for _ in 0..max_passes {
        let mut changed = false;
        for e in edges {
            if let (Some(&rf), Some(&rt)) = (rank_map.get(&e.from), rank_map.get(&e.to)) {
                if rf + 1 > rt && rf < max_passes {
                    rank_map.insert(e.to.clone(), rf + 1);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let max_rank = rank_map.values().copied().max().unwrap_or(0);
    if max_rank == 0 && nodes.len() > 1 {
        for (i, n) in nodes.iter().enumerate() {
            rank_map.insert(n.id.clone(), i % 4);
        }
    }

    let mut cols: HashMap<usize, Vec<usize>> = HashMap::new();
    for (idx, n) in nodes.iter().enumerate() {
        let c = *rank_map.get(&n.id).unwrap_or(&0);
        cols.entry(c).or_default().push(idx);
    }

    let col_count = cols.keys().copied().max().unwrap_or(0) + 1;
    let pad_x = 48_i32;
    let pad_y = 64_i32;
    let col_gap = 88_i32;
    let row_gap = 40_i32;
    let box_w = 208_i32;
    let box_h = 68_i32;

    let mut max_rows = 1_usize;
    for c in 0..col_count {
        if let Some(indices) = cols.get(&c) {
            max_rows = max_rows.max(indices.len());
            for (row_idx, &node_idx) in indices.iter().enumerate() {
                let x = snap4((pad_x + (c as i32) * (box_w + col_gap)) as f32);
                let y = snap4((pad_y + (row_idx as i32) * (box_h + row_gap)) as f32);
                nodes[node_idx].x = x as f32;
                nodes[node_idx].y = y as f32;
                nodes[node_idx].width = box_w as f32;
                nodes[node_idx].height = box_h as f32;
            }
        }
    }

    let svg_w = snap4((pad_x * 2 + (col_count as i32) * box_w + ((col_count.saturating_sub(1)) as i32) * col_gap) as f32).max(640);
    let svg_h = snap4((pad_y * 2 + (max_rows as i32) * box_h + ((max_rows.saturating_sub(1)) as i32) * row_gap) as f32).max(220);

    let pos_map: HashMap<String, (i32, i32, i32, i32, usize)> = nodes
        .iter()
        .enumerate()
        .map(|(idx, n)| {
            (
                n.id.clone(),
                (n.x as i32, n.y as i32, n.width as i32, n.height as i32, idx + 1),
            )
        })
        .collect();

    let mut groups: HashMap<String, (i32, i32, i32, i32)> = HashMap::new();
    for n in nodes.iter() {
        if let Some(ref g) = n.group {
            let g_clean = g.trim();
            if !g_clean.is_empty() {
                let nx = n.x as i32;
                let ny = n.y as i32;
                let nw = n.width as i32;
                let nh = n.height as i32;
                let entry = groups
                    .entry(g_clean.to_uppercase())
                    .or_insert((nx, ny, nx + nw, ny + nh));
                entry.0 = entry.0.min(nx);
                entry.1 = entry.1.min(ny);
                entry.2 = entry.2.max(nx + nw);
                entry.3 = entry.3.max(ny + nh);
            }
        }
    }

    let mut zones_svg = String::new();
    for (g_name, (min_x, min_y, max_x, max_y)) in &groups {
        let zx = snap4((min_x - 16) as f32);
        let zy = snap4((min_y - 24) as f32);
        let zw = snap4(((max_x - min_x) + 32) as f32);
        let zh = snap4(((max_y - min_y) + 36) as f32);
        zones_svg.push_str(&format!(
            r#"  <g class="zone-group">
    <rect x="{zx}" y="{zy}" width="{zw}" height="{zh}" rx="8" fill="none" stroke="var(--rule-solid)" stroke-width="1" stroke-dasharray="4,3"/>
    <text x="{tx}" y="{ty}" class="eyebrow">{lbl}</text>
  </g>
"#,
            tx = zx + 12,
            ty = zy + 14,
            lbl = xml_escape(&truncate_chars(g_name, 22)),
        ));
    }

    let mut out_counts: HashMap<String, usize> = HashMap::new();
    let mut in_counts: HashMap<String, usize> = HashMap::new();
    for e in edges {
        if pos_map.contains_key(&e.from) && pos_map.contains_key(&e.to) {
            *out_counts.entry(e.from.clone()).or_insert(0) += 1;
            *in_counts.entry(e.to.clone()).or_insert(0) += 1;
        }
    }
    let mut out_seen: HashMap<String, usize> = HashMap::new();
    let mut in_seen: HashMap<String, usize> = HashMap::new();

    let mut edges_svg = String::new();
    let mut masks_svg = String::new();

    for (edge_idx, e) in edges.iter().enumerate() {
        let Some(&(fx, fy, fw, fh, _)) = pos_map.get(&e.from) else {
            continue;
        };
        let Some(&(tx, ty, tw, th, to_step)) = pos_map.get(&e.to) else {
            continue;
        };

        let out_n = *out_counts.get(&e.from).unwrap_or(&1);
        let out_k = {
            let entry = out_seen.entry(e.from.clone()).or_insert(0);
            *entry += 1;
            *entry
        };
        let in_n = *in_counts.get(&e.to).unwrap_or(&1);
        let in_k = {
            let entry = in_seen.entry(e.to.clone()).or_insert(0);
            *entry += 1;
            *entry
        };

        let is_focal_edge = focal_ids.contains(&e.to) || focal_ids.contains(&e.from);
        let stroke_var = if is_focal_edge { "var(--accent)" } else { "var(--muted)" };
        let marker_id = if is_focal_edge { "url(#arrow-accent)" } else { "url(#arrow-muted)" };

        let step_num = to_step.clamp(1, 8);
        let offset = ((edge_idx as i32 % 3) - 1) * 12;

        let (path_d, label_x, label_y, is_straight) = if tx > fx + fw {
            let y1 = snap4((fy as f32) + (fh as f32) * (out_k as f32) / ((out_n + 1) as f32));
            let y2 = snap4((ty as f32) + (th as f32) * (in_k as f32) / ((in_n + 1) as f32));
            let x1 = fx + fw;
            let x2 = tx;
            if (y1 - y2).abs() < 4 {
                (format!("M {x1} {y1} L {x2} {y1}"), (x1 + x2) / 2, y1 - 12, true)
            } else {
                let mid_x = snap4(((x1 + x2) / 2 + offset) as f32);
                let r = 8.min((y2 - y1).abs() / 2).min((mid_x - x1).abs() / 2).max(4);
                let dir = if y2 > y1 { 1 } else { -1 };
                let d = format!(
                    "M {x1} {y1} L {mx1} {y1} Q {mid_x} {y1} {mid_x} {my1} L {mid_x} {my2} Q {mid_x} {y2} {mx2} {y2} L {x2} {y2}",
                    mx1 = mid_x - r,
                    my1 = y1 + dir * r,
                    my2 = y2 - dir * r,
                    mx2 = mid_x + r,
                );
                (d, mid_x + 12, (y1 + y2) / 2, false)
            }
        } else {
            let x1 = snap4((fx as f32) + (fw as f32) * (out_k as f32) / ((out_n + 1) as f32));
            let x2 = snap4((tx as f32) + (tw as f32) * (in_k as f32) / ((in_n + 1) as f32));
            let y1 = fy + fh;
            let y2 = ty;
            if y2 > y1 && (x1 - x2).abs() < 4 {
                (format!("M {x1} {y1} L {x1} {y2}"), x1 + 14, (y1 + y2) / 2, true)
            } else {
                let bypass_y = (fy.max(ty) + fh + 24 + edge_idx as i32 * 12).min(svg_h - 16);
                let d = format!("M {x1} {y1} L {x1} {bypass_y} L {x2} {bypass_y} L {x2} {}", ty + th);
                (d, (x1 + x2) / 2, bypass_y - 10, false)
            }
        };

        if is_straight {
            let parts: Vec<&str> = path_d.split_whitespace().collect();
            if parts.len() == 6 {
                edges_svg.push_str(&format!(
                    r#"  <g data-motion-item data-step="{step_num}" class="edge-group">
    <line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{stroke_var}" stroke-width="1.5" marker-end="{marker_id}"/>
  </g>
"#,
                    parts[1], parts[2], parts[4], parts[5]
                ));
            }
        } else {
            edges_svg.push_str(&format!(
                r#"  <g data-motion-item data-step="{step_num}" class="edge-group">
    <path d="{path_d}" fill="none" stroke="{stroke_var}" stroke-width="1.5" marker-end="{marker_id}"/>
    <path d="{path_d}" fill="none" stroke="var(--accent)" stroke-width="2" pathLength="1" class="edge-draw" data-motion-decorative aria-hidden="true"/>
  </g>
"#
            ));
        }

        if let Some(ref raw_lbl) = e.label {
            let clean = raw_lbl.trim().to_uppercase();
            if !clean.is_empty() {
                let capped = truncate_chars(&clean, 14);
                let mask_w = snap4((capped.chars().count() as f32 * 7.2 + 12.0).max(36.0));
                let mask_x = label_x - mask_w / 2;
                let mask_y = label_y - 11;
                masks_svg.push_str(&format!(
                    r#"  <g data-motion-item data-step="{step_num}" class="edge-label-group">
    <rect x="{mask_x}" y="{mask_y}" width="{mask_w}" height="16" rx="4" fill="var(--paper)"/>
    <text x="{label_x}" y="{ly}" text-anchor="middle" class="arrow-label">{txt}</text>
  </g>
"#,
                    ly = label_y + 1,
                    txt = xml_escape(&capped)
                ));
            }
        }
    }

    let mut nodes_svg = String::new();
    for (idx, n) in nodes.iter().enumerate() {
        let step_num = (idx + 1).clamp(1, 8);
        let is_focal = focal_ids.contains(&n.id);
        nodes_svg.push_str(&render_node_box(
            idx,
            n,
            n.x as i32,
            n.y as i32,
            n.width as i32,
            n.height as i32,
            is_focal,
            step_num,
        ));
    }

    (svg_w, svg_h, zones_svg, edges_svg, masks_svg, nodes_svg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DrawOp;

    #[test]
    fn renders_distinct_sequence_and_layer_stack_archetypes() {
        let mut seq = DiagramScene::default();
        seq.apply_op(DrawOp::Meta {
            title: "Token Refresh".into(),
            diagram_type: Some("SEQUENCE".into()),
        });
        seq.apply_op(DrawOp::Node {
            id: "c".into(),
            label: "Client".into(),
            kind: "input".into(),
            sublabel: None,
            group: None,
        });
        seq.apply_op(DrawOp::Node {
            id: "a".into(),
            label: "Auth Server".into(),
            kind: "focal".into(),
            sublabel: None,
            group: None,
        });
        seq.apply_op(DrawOp::Edge {
            from: "c".into(),
            to: "a".into(),
            label: Some("REFRESH".into()),
        });
        let seq_html = render_editorial_html(&seq, None);
        assert!(seq_html.contains("stroke-dasharray=\"4,4\"")); // vertical lifelines
        assert!(seq_html.contains("01 · REFRESH"));

        let mut stack = DiagramScene::default();
        stack.apply_op(DrawOp::Meta {
            title: "OS Stack".into(),
            diagram_type: Some("LAYER_STACK".into()),
        });
        stack.apply_op(DrawOp::Node {
            id: "ui".into(),
            label: "Rune UI".into(),
            kind: "service".into(),
            sublabel: None,
            group: None,
        });
        stack.apply_op(DrawOp::Node {
            id: "kernel".into(),
            label: "Win32 Kernel".into(),
            kind: "focal".into(),
            sublabel: None,
            group: None,
        });
        let stack_html = render_editorial_html(&stack, None);
        assert!(stack_html.contains("width=\"608\"")); // full-width architectural layer tier
    }

    #[test]
    fn generates_accessible_orthogonal_diagram_design_svg() {
        let mut scene = DiagramScene::default();
        scene.apply_op(DrawOp::Meta {
            title: "Voice Command Pipeline".into(),
            diagram_type: Some("ARCHITECTURE".into()),
        });
        scene.apply_op(DrawOp::Node {
            id: "mic".into(),
            label: "Mic Capture".into(),
            kind: "input".into(),
            sublabel: Some("16KHZ PCM".into()),
            group: Some("LOCAL EDGE".into()),
        });
        scene.apply_op(DrawOp::Node {
            id: "llm".into(),
            label: "Visualizer LLM".into(),
            kind: "focal".into(),
            sublabel: Some("NDJSON STREAM".into()),
            group: Some("REASONING".into()),
        });
        scene.apply_op(DrawOp::Node {
            id: "fw".into(),
            label: "NOCA Firewall".into(),
            kind: "security".into(),
            sublabel: Some("GUARDED EXEC".into()),
            group: Some("LOCAL EDGE".into()),
        });
        scene.apply_op(DrawOp::Edge {
            from: "mic".into(),
            to: "llm".into(),
            label: Some("wav audio".into()),
        });
        scene.apply_op(DrawOp::Edge {
            from: "llm".into(),
            to: "fw".into(),
            label: Some("proposals".into()),
        });

        let html = render_editorial_html(&scene, Some("/events"));
        // Accessible SVG contract checks (§12)
        assert!(html.contains(r#"role="img" aria-labelledby="voice-os-schematic-title voice-os-schematic-desc""#));
        let title_pos = html.find("<title id=\"voice-os-schematic-title\">").unwrap();
        let defs_pos = html.find("<defs>").unwrap();
        assert!(title_pos < defs_pos, "<title> must precede <defs>");
        // Mask before node check (§6 rule 6)
        let mask_pos = html.find("class=\"edge-label-group\"").unwrap();
        let node_pos = html.find("class=\"node-group").unwrap();
        assert!(mask_pos < node_pos, "opaque label mask must precede nodes");
        // Uppercase <=14 char arrow labels
        assert!(html.contains(">WAV AUDIO<"));
        assert!(html.contains(">PROPOSALS<"));
        // Max 1-2 focal nodes
        assert_eq!(html.matches("is-focal").count(), 1);
    }
}
