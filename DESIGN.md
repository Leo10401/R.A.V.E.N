# Voice-OS — DESIGN.md (Obsidian Instrument System)

## 1. Brand & Aesthetic Direction
**Obsidian Instrument** — inspired by precision audio hardware, Linear, and native macOS tools. Quiet monochrome obsidian surfaces, crisp `1px` architectural hairlines, recessed segmented controls, and a single warm **Signal Amber** acoustic accent reserved strictly for live voice activity and active focus.

## 2. Color System
- **Canvas (`#090A0C`):** Primary workspace background.
- **Sidebar & Track (`#0F1115`):** Navigation rail and recessed segmented-control / input wells.
- **Surface (`#14171D`):** Primary section panels, always paired with a `1px` `#222631` hairline border.
- **Elevated / Active Thumb (`#1D212B`):** Active segmented control thumb and hover surface (`1px` `#343B4A` border).
- **Primary Ink (`#F4F5F7`):** Headings, active values, primary actions.
- **Secondary Ink (`#949BA8`):** Descriptions, inactive tabs, metadata.
- **Muted Ink (`#5E6573`):** Captions, empty hints, structural labels.
- **Signature Accent — Signal Amber (`#F59E0B`):** Active sidebar indicator bar, live acoustic meter, focused diagram node.
- **Semantic Only:** `#22C55E` (6px status dot & saved keyring confirmation), `#EF4444` (Stop Agent safety action).

## 3. Typography & Copy Rules
- Sentence case everywhere — no `ALL-CAPS` shouting buttons or eyebrow chrome.
- Plain, user-facing verbs (`Start listening`, `Save keys`, `Stop agent`) — no internal enum dumps (`ProGpuPersonaPlex`) or library jargon (`cpal`, `wgpu`).
- No decorative em-dash titles or middle-dot soup.

## 4. Layout & Spacing
- Fixed `224px` left navigation rail separated by a `1px` vertical hairline (`#1D2029`).
- `28px` outer canvas padding, `16px` vertical section rhythm, `10px`–`12px` control gaps.
- Quiet bottom status rail (`1px` top hairline) replaces loud top notification banners.

## 5. Motion & Micro-Interactions (`transitions.dev` Standard)
- Tactile press feedback on all buttons & segments: `press_scale(0.97)` with asymmetric `80ms` press-in / `140ms` ease-out release.
- Always pair with `press_scale_snap_reduced_motion(true)` to respect reduced-motion preferences.
- `motion::SNAPPY` reserved for state-driven transitions (acoustic meter bars, segmented thumb, diagram focus).

## 6. Anti-Slop Guardrails (Do's & Don'ts)
- **Do:** Use 1px hairline borders to create depth without heavy shadows.
- **Do:** Group mutually exclusive choices inside recessed segmented tracks.
- **Don't:** Mix 4–5 neon accent colors on the same screen.
- **Don't:** Expose internal Rust enum names or raw pixel coordinates in primary UI text.
