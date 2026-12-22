//! Writes the app's shell page, `<dist>/index.html`: the title, description, Open Graph tags and
//! the links agents read (llms.txt, the Markdown twin, the API), a first paint in the theme's own
//! colours (the sea, the island where the map will frame it, and the panel as they will arrive),
//! and the mount:
//!
//! ```html
//! <div id="atlas" data-route="/" data-atlas="/data/atlas.<hash>.bin" data-basemap="…"></div>
//! <script type="module">import init from '/app/app.<hash>.js'; …</script>
//! ```
//!
//! A prerendered page opens the app at its own record by writing its path into `data-route`.
//!
//! Before writing the page it fingerprints what the page loads ([`fingerprint`]): `app.js` and
//! `app_bg.wasm` are renamed to `app.<hash>.js` and `app_bg.<hash>.wasm`, the data packs get
//! hashed copies beside their stable names (`/data/atlas.bin` stays for API clients and the
//! Worker), and the wasm and the packs get a brotli-11 `.br` twin that the Worker serves as is.
//! Every hashed file is immutable, so a repeat visit loads nothing but this page.
//!
//! Usage: `atlas-shell [--dist dist] [--no-compress]`, after `web-build.sh atlas-app --out <dist>/app` and the
//! data packs in `<dist>/data`.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use atlas_map::basemap::{Basemap, LineClass};
use atlas_theme::{THEME_KEY, THEME_PARAM, Theme};
use sha2::{Digest, Sha256};

const TITLE: &str = "Leonida Atlas · GTA VI map, data API and MCP server";
const DESCRIPTION: &str = "Open GTA VI data for people and AI agents: every known place in Leonida plus vehicles, robbery targets, missions, chapters, properties and characters, each fact with its source and verification status. Interactive map, HTTP API, MCP server and plain pages.";
const OG_DESCRIPTION: &str =
    "Every known place in GTA VI: fastest cars, biggest scores, collectible hunts and routes.";
const SITE: &str = "https://gta.phall.io";

/// The service worker that answers a repeat visit to the app's page from the copy it kept, when
/// everything that copy loads is still in the HTTP cache (see the file). Registered once the app
/// is interactive and the page idle ([`loader`]).
const SERVICE_WORKER: &str = include_str!("sw.js");

/// What the page loads, by URL.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Assets {
    js: String,
    wasm: String,
    atlas: String,
    basemap: String,
    /// The JS snippets `app.js` imports (`/app/snippets/<crate>-<hash>/…`), in its order.
    snippets: Vec<String>,
    /// The 3D world's whole-island pack (`/3d/k/root.<hash>.bin`), named by `3d/world.json`.
    world_root: Option<String>,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut dist = PathBuf::from("dist");
    let mut compress = true;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dist" => dist = args.next().map(PathBuf::from).unwrap_or(dist),
            // A dev build is served by a static server that ignores `.br`: skip minutes of brotli.
            "--no-compress" => compress = false,
            _ => {}
        }
    }
    if let Err(e) = run(&dist, compress) {
        eprintln!("atlas-shell: {e}");
        std::process::exit(1);
    }
}

fn run(dist: &Path, compress: bool) -> Result<(), String> {
    let js = fingerprint(dist, "app/app.js", Keep::Rename, false)?;
    let source = std::fs::read_to_string(dist.join(js.trim_start_matches('/')))
        .map_err(|e| format!("{js}: {e}"))?;
    let assets = Assets {
        snippets: snippet_imports(&source),
        js,
        wasm: fingerprint(dist, "app/app_bg.wasm", Keep::Rename, compress)?,
        atlas: fingerprint(dist, "data/atlas.bin", Keep::Copy, compress)?,
        basemap: fingerprint(dist, "data/basemap.bin", Keep::Copy, compress)?,
        world_root: world_root(dist),
    };
    let island = std::fs::read(dist.join("data/basemap.bin"))
        .ok()
        .and_then(|bytes| Basemap::from_bytes(&bytes).ok())
        .map(|map| island_svg(&map));
    for (rel, view) in [("index.html", View::Map), ("3d/index.html", View::World)] {
        let out = dist.join(rel);
        if let Some(folder) = out.parent() {
            std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        }
        let html = page(&assets, island.as_deref().unwrap_or(""), view);
        std::fs::write(&out, html).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    let worker = dist.join("sw.js");
    std::fs::write(&worker, SERVICE_WORKER).map_err(|e| format!("{}: {e}", worker.display()))?;
    // The build's own page would shadow nothing, but keep one entry point.
    let _ = std::fs::remove_file(dist.join("app/index.html"));
    println!(
        "atlas-shell: wrote {}/index.html and 3d/index.html",
        dist.display()
    );
    Ok(())
}

// ------------------------------------------------------------------ fingerprinting

/// Whether the unhashed file stays: the app's files go, the data packs keep their stable URLs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keep {
    Rename,
    Copy,
}

/// `name.ext` → `name.<16 hex of sha256>.ext` in the same folder; returns the URL path. Older
/// hashed versions are removed. With `compress`, writes a brotli-11 twin, `<hashed>.br`.
fn fingerprint(dist: &Path, rel: &str, keep: Keep, compress: bool) -> Result<String, String> {
    let path = dist.join(rel);
    let dir = path.parent().ok_or("no folder")?.to_path_buf();
    let file = path.file_name().and_then(|n| n.to_str()).ok_or("no name")?;
    let (stem, ext) = file.rsplit_once('.').ok_or("no extension")?;
    let hashed = match std::fs::read(&path) {
        Ok(bytes) => {
            let name = format!("{stem}.{}.{ext}", hash16(&bytes));
            let target = dir.join(&name);
            if !target.exists() {
                std::fs::write(&target, &bytes).map_err(|e| format!("{name}: {e}"))?;
            }
            if keep == Keep::Rename {
                let _ = std::fs::remove_file(&path);
            }
            name
        }
        // Renamed by an earlier run: the one hashed version left is current.
        Err(_) => hashed_versions(&dir, stem, ext)
            .into_iter()
            .next()
            .ok_or_else(|| format!("{}: missing", path.display()))?,
    };
    for old in hashed_versions(&dir, stem, ext) {
        if old != hashed {
            let _ = std::fs::remove_file(dir.join(&old));
            let _ = std::fs::remove_file(dir.join(format!("{old}.br")));
        }
    }
    if compress {
        let br = dir.join(format!("{hashed}.br"));
        if !br.exists() {
            let bytes = std::fs::read(dir.join(&hashed)).map_err(|e| e.to_string())?;
            std::fs::write(&br, brotli11(&bytes)).map_err(|e| format!("{hashed}.br: {e}"))?;
        }
    }
    let folder = rel.rsplit_once('/').map_or("", |(d, _)| d);
    Ok(format!("/{folder}/{hashed}"))
}

/// The snippet modules `app.js` imports statically (`from"./snippets/…js"`), as site paths.
fn snippet_imports(source: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (at, _) in source.match_indices("./snippets/") {
        let rest = &source[at + 2..];
        let Some(end) = rest.find(['"', '\'']) else {
            continue;
        };
        let path = format!("/app/{}", &rest[..end]);
        if path.ends_with(".js") && !found.contains(&path) {
            found.push(path);
        }
    }
    found
}

fn hash16(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether `name` is `stem.<16 hex>.ext`.
fn is_hashed(name: &str, stem: &str, ext: &str) -> bool {
    name.strip_prefix(stem)
        .and_then(|r| r.strip_prefix('.'))
        .and_then(|r| r.strip_suffix(ext))
        .and_then(|r| r.strip_suffix('.'))
        .is_some_and(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn hashed_versions(dir: &Path, stem: &str, ext: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|name| is_hashed(name, stem, ext))
        .collect()
}

/// Brotli at its best setting, with the largest window: what a CDN's on-the-fly compression
/// (about quality 4) leaves on the table is 25–30% of these files.
fn brotli11(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() / 3);
    {
        let mut w = brotli::CompressorWriter::new(&mut out, 1 << 16, 11, 24);
        w.write_all(bytes).expect("compressing into memory");
    }
    out
}

// ------------------------------------------------------------------ the island

/// The island's outline as the map will first frame it: the coast rings of the basemap,
/// simplified to [`ISLAND_TOLERANCE`] metres, in one path. The rings keep their GeoJSON winding
/// (land anticlockwise, lakes clockwise), so the default nonzero fill cuts the lakes and fills
/// where land polygons touch or overlap without seams.
fn island_svg(map: &Basemap) -> String {
    let b = map.bounds;
    let q = ISLAND_QUANTUM;
    let mut path = String::new();
    for ring in map.polylines(LineClass::Coast) {
        let points: Vec<[f64; 2]> = ring
            .iter()
            .map(|p| {
                [
                    f64::from(p[0]) + map.origin.0,
                    f64::from(p[1]) + map.origin.1,
                ]
            })
            .collect();
        let simple = simplify(&points, ISLAND_TOLERANCE);
        if simple.len() < 4 || extent(&simple) < 3.0 * ISLAND_TOLERANCE {
            continue;
        }
        // SVG y runs down: north (game +y) is up.
        let cell = |p: &[f64; 2]| {
            (
                ((p[0] - b.min_x) / q).round() as i64,
                ((b.max_y - p[1]) / q).round() as i64,
            )
        };
        let mut at = cell(&simple[0]);
        let _ = write!(path, "M{} {}l", at.0, at.1);
        for next in simple[1..].iter().map(cell) {
            if next != at {
                push_pair(&mut path, next.0 - at.0, next.1 - at.1);
                at = next;
            }
        }
        path.push('z');
    }
    let (w, h) = (
        ((b.max_x - b.min_x) / q).round(),
        ((b.max_y - b.min_y) / q).round(),
    );
    format!(
        "<svg id=\"isl\" viewBox=\"0 0 {w} {h}\" preserveAspectRatio=\"xMidYMid meet\"><path d=\"{path}\"/></svg>"
    )
}

/// The simplification tolerance, in metres: about half a CSS pixel where the island fills a
/// desktop window, a device pixel or so on a 3x phone. It keeps the outline to ~16 KB on the
/// wire; 6 m would double that for a difference nobody sees before the map replaces it.
const ISLAND_TOLERANCE: f64 = 14.0;
/// The path's grid, in metres.
const ISLAND_QUANTUM: f64 = 8.0;

/// Appends a relative `dx dy`, with separators only where the next number needs one.
fn push_pair(path: &mut String, dx: i64, dy: i64) {
    for v in [dx, dy] {
        if v >= 0 && path.ends_with(|c: char| c.is_ascii_digit()) {
            path.push(' ');
        }
        let _ = write!(path, "{v}");
    }
}

fn extent(points: &[[f64; 2]]) -> f64 {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in points {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (hi[0] - lo[0]).max(hi[1] - lo[1])
}

/// Douglas–Peucker: the fewest points within `tolerance` of the line.
fn simplify(points: &[[f64; 2]], tolerance: f64) -> Vec<[f64; 2]> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    let (first, last) = (0, points.len() - 1);
    keep[first] = true;
    keep[last] = true;
    let mut stack = vec![(first, last)];
    while let Some((a, b)) = stack.pop() {
        let (mut far, mut index) = (0.0, a);
        for i in a + 1..b {
            let d = distance_to_segment(points[i], points[a], points[b]);
            if d > far {
                (far, index) = (d, i);
            }
        }
        if far > tolerance {
            keep[index] = true;
            stack.push((a, index));
            stack.push((index, b));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(p, k)| k.then_some(*p))
        .collect()
}

fn distance_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
    };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

// ------------------------------------------------------------------ the page

fn hex(c: rune::Color) -> String {
    let h = c.hex();
    if h.ends_with("ff") && h.len() == 9 {
        h[..7].to_owned()
    } else {
        h
    }
}

fn linear_hex(p: [f32; 4]) -> String {
    hex(rune::Color {
        r: p[0],
        g: p[1],
        b: p[2],
        a: p[3],
    })
}

/// One rule per theme: the first paint's colours as custom properties.
fn theme_css() -> String {
    let mut css = String::new();
    for t in Theme::all() {
        let ui = t.ui();
        let _ = write!(
            css,
            "html[data-theme=\"{}\"]{{--sea:{};--land:{};--sheet:{};--glass:{};--raised:{};--rule:{};--rule-soft:{};--text:{};--text2:{};--muted:{};--subtle:{};--signal:{};--handle:{};color-scheme:{}}}",
            t.id(),
            linear_hex(t.map().water),
            linear_hex(t.map().land),
            hex(ui.sheet),
            hex(ui.sheet.alpha(0.84)),
            hex(ui.raised),
            hex(ui.rule),
            hex(ui.rule_soft),
            hex(ui.text_strong),
            hex(ui.text2),
            hex(ui.muted),
            hex(ui.subtle),
            hex(ui.signal),
            hex(ui.rule_strong),
            if t.is_dark() { "dark" } else { "light" },
        );
    }
    css
}

/// The theme's faces, text then display, as (family, url): the family inside each file.
fn faces() -> [(&'static str, &'static str); 2] {
    let ty = Theme::fallback().typography();
    [
        (ty.text_face(), atlas_app::FONTS[0]),
        (ty.display_face(), atlas_app::FONTS[1]),
    ]
}

/// The page fetches the faces alongside the wasm; Rune's `font_url` then reads them from cache.
fn font_preloads() -> String {
    atlas_app::FONTS.iter().map(|url| format!("<link rel=\"preload\" href=\"{url}\" as=\"font\" type=\"font/woff2\" crossorigin>\n")).collect()
}

/// `@font-face` rules under the theme's family names, for the first paint.
fn font_faces() -> String {
    faces().iter().map(|(family, url)| format!("@font-face{{font-family:\"{family}\";src:url({url}) format(\"woff2\");font-display:swap}}")).collect()
}

/// `Theme::pick` in the page, so the first paint is already in the app's theme. It also drops
/// the island where the map will not open on it: the 3D world and `?at=` links.
fn theme_script() -> String {
    let light = Theme::all()
        .iter()
        .find(|t| !t.is_dark())
        .map_or(String::new(), |t| t.id().to_owned());
    let ids: Vec<String> = Theme::all()
        .iter()
        .map(|t| format!("\"{}\"", t.id()))
        .collect();
    format!(
        "(()=>{{const ids=[{ids}];let q=null,s=null;try{{q=new URLSearchParams(location.search).get(\"{THEME_PARAM}\");s=localStorage.getItem(\"{THEME_KEY}\")}}catch(e){{}}\
const t=ids.includes(q)?q:ids.includes(s)?s:(\"{light}\"&&matchMedia(\"(prefers-color-scheme: light)\").matches?\"{light}\":\"{default}\");\
const d=document.documentElement;d.dataset.theme=t;if(location.pathname.startsWith(\"/3d\")||/[?&]at=/.test(location.search))d.dataset.away=\"\";\
const m=document.querySelector('meta[name=theme-color]');if(m)m.content=getComputedStyle(d).getPropertyValue('--sea').trim()}})()",
        ids = ids.join(","),
        default = Theme::fallback().id(),
    )
}

/// Asks for a WebGPU adapter while the page parses, in parallel with the wasm's download:
/// `atlasGpu` resolves true for a hardware adapter (no adapter, a software one, an error or no
/// answer within 2 s leave the app on Rune's CPU-first start). Rune requests its own adapter; a
/// second request on a warm GPU process answers in milliseconds.
fn gpu_probe_script() -> &'static str {
    "globalThis.atlasGpu=(async()=>{try{const g=navigator.gpu;if(!g)return false;\
const a=await Promise.race([g.requestAdapter(),new Promise(r=>setTimeout(r,2000))]);\
return!!a&&!(a.info&&a.info.isFallbackAdapter)&&!a.isFallbackAdapter}catch(e){return false}})()"
}

/// The panel's resting shape, from the app's own constants (`model::PANEL_*`, `sheet::PEEK`,
/// `ui::chrome::PLATE`), laid out as the app lays out its header (`ui::chrome::wordmark`,
/// `ui::search_row`), and the island in the padded rectangle the map fits it to
/// (`State::padding`).
fn shell_css() -> String {
    let t = Theme::fallback();
    let r = t.radii();
    let ty = t.typography();
    let desk_left = atlas_app::model::PANEL_W + 2.0 * atlas_app::model::PANEL_MARGIN + 16.0;
    let phone_bottom = atlas_app::sheet::PEEK + 12.0;
    format!(
        "html,body{{margin:0;width:100%;height:100%;overflow:hidden;overscroll-behavior:none;touch-action:pinch-zoom;background:var(--sea)}}\
#shell{{position:fixed;inset:0;z-index:1;font:400 {s1}px/1.4 {text};pointer-events:none;transition:opacity .18s}}\
#shell.gone{{opacity:0}}#shell.up>:not(#isl){{display:none}}\
#shell svg.i{{fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round;flex:none}}\
#isl{{position:absolute;left:{desk_left}px;top:28px;width:calc(100% - {desk_w}px);height:calc(100% - 56px);fill:var(--land)}}\
html[data-away] #isl{{display:none}}\
.sp{{position:absolute;left:{m}px;top:{m}px;bottom:{m}px;width:{w}px;background:var(--glass);-webkit-backdrop-filter:blur(26px);backdrop-filter:blur(26px);border:1px solid var(--rule);border-radius:{panel}px;box-sizing:border-box;display:flex;flex-direction:column;overflow:hidden}}\
.hdr{{padding:11px;display:flex;flex-direction:column;gap:14px}}\
.wm{{display:flex;align-items:center;gap:8px;height:20px;padding:0 4px;color:var(--text);font:700 {s1}px/1 {text}}}\
.wm b{{width:5px;height:5px;margin:0 1px;background:var(--muted);transform:rotate(45deg)}}\
.wm span{{flex:1}}.wm nav{{display:flex;gap:14px;font:400 {s0}px/1 {text};color:var(--muted)}}\
.sr{{display:flex;gap:8px}}\
.sf{{position:relative;flex:1;height:44px;border-radius:{plate}px;background:var(--raised);border:1px solid var(--rule);color:var(--muted);display:flex;align-items:center;padding-left:42px;box-sizing:border-box}}\
.sf svg{{position:absolute;left:13px;top:12px}}\
.me{{width:44px;height:44px;border-radius:{plate}px;background:var(--raised);border:1px solid var(--rule);box-sizing:border-box;display:flex;align-items:center;justify-content:center;color:var(--text2)}}\
.rl{{height:1px;background:var(--rule-soft)}}\
.sb{{padding:4px 0 0}}\
.sb h2{{margin:0;padding:0 16px 10px;font:800 {s4}px/1.15 {display};color:var(--text)}}\
.sb h3{{margin:0;padding:0 16px 6px;font:600 {s0}px/1.4 {text};color:var(--text2)}}\
.sb p{{margin:0 4px 2px;height:48px;padding:0 12px;display:flex;align-items:center;gap:12px;color:var(--text)}}.sb p span{{flex:1}}.sb p svg{{color:var(--muted)}}.sb p svg+span+svg{{color:var(--subtle)}}\
.sk{{height:60px;padding:0 16px;display:flex;flex-direction:column;justify-content:center;gap:8px}}\
.sk i,.sb .tt{{display:block;height:11px;border-radius:4px;background:var(--rule)}}.sk i+i{{height:9px;width:30%;background:var(--rule-soft)}}\
.sb .tt{{height:24px;width:60%;margin:4px 16px 14px}}\
.hud{{position:absolute;top:12px;right:12px;width:{plate_w}px;height:{plate_w}px;border-radius:{plate}px;background:var(--glass);border:1px solid var(--rule);box-sizing:border-box;display:flex;align-items:center;justify-content:center;color:var(--text)}}\
html[data-away] .hud{{display:none}}\
.hd,.pk{{display:none}}\
@media (max-width:{phone}px){{#isl{{left:6px;top:64px;width:calc(100% - 12px);height:calc(100% - {phone_h}px)}}\
.sp{{left:0;right:0;top:auto;bottom:0;width:auto;height:calc({peek}px + env(safe-area-inset-bottom));border-radius:{sheet}px {sheet}px 0 0;border:0;border-top:1px solid var(--rule)}}\
.hdr{{padding:0 12px 12px;gap:0}}.wm,.rl,.sb{{display:none}}\
.hd{{display:flex;height:26px;align-items:center;justify-content:center}}.hd i{{width:36px;height:5px;border-radius:2.5px;background:var(--handle)}}\
.sf,.me{{height:48px;font-size:{s2}px}}.me{{width:48px}}.sf svg{{top:14px}}\
.pk{{display:flex;gap:20px;height:44px;align-items:center;padding:0 4px;color:var(--text2);white-space:nowrap;overflow:hidden}}}}\
#atlas{{position:fixed;inset:0}}\
noscript main{{position:relative;max-width:52rem;margin:0 auto;padding:2rem 1.25rem;color:var(--text);font:16px/1.55 system-ui,sans-serif}}noscript a{{color:var(--signal)}}",
        text = ty.text,
        display = ty.display,
        s0 = ty.size(0),
        s1 = ty.size(1),
        s2 = ty.size(2),
        s4 = ty.size(4),
        desk_w = desk_left + 28.0,
        phone_h = 64.0 + phone_bottom,
        m = atlas_app::model::PANEL_MARGIN,
        w = atlas_app::model::PANEL_W,
        panel = r.panel,
        plate = r.plate,
        plate_w = atlas_app::ui::chrome::PLATE,
        sheet = r.sheet,
        phone = atlas_app::model::DESKTOP_MIN_WIDTH - 1.0,
        peek = atlas_app::sheet::PEEK,
    )
}

/// An app icon as inline SVG, stroked like the app draws it.
fn icon(i: &rune::Icon, size: u32) -> String {
    format!(
        "<svg class=\"i\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 24 24\">{}</svg>",
        i.body
    )
}

/// The first paint's panel and HUD, element for element as the app will draw them.
fn shell_markup() -> String {
    use atlas_app::icons;
    use atlas_app::route::Intent;

    let answers: String = Intent::ALL
        .iter()
        .map(|i| {
            format!(
                "<p>{}<span>{}</span>{}</p>",
                icon(icons::intent_glyph(*i), 20),
                i.title(),
                icon(&icons::CHEVRON, 14)
            )
        })
        .collect();
    let peek: String = Intent::ALL
        .iter()
        .take(3)
        .map(|i| format!("<span>{}</span>", i.title()))
        .collect();
    format!(
        "<div class=\"sp\"><div class=\"hdr\"><div class=\"hd\"><i></i></div>\
<div class=\"wm\"><b></b><span>Leonida Atlas</span><nav><a>API</a><a>MCP</a><a>About</a></nav></div>\
<div class=\"sr\"><div class=\"sf\">{search}Search Leonida</div><div class=\"me\">{locate}</div></div>\
<div class=\"pk\">{peek}</div></div><div class=\"rl\"></div>\
<div class=\"sb\" id=\"sb\"><h3>Answers</h3>{answers}</div></div>\
<div class=\"hud\">{cube}</div>",
        search = icon(&icons::SEARCH, 18),
        locate = icon(&icons::LOCATE, 20),
        cube = icon(&icons::CUBE, 20),
    )
}

/// A deep link's placeholder, until the app draws: a list's or an answer's title over skeleton
/// rows, or a card's title bar. The titles are the app's own (`browse::LISTS`, `Intent`).
fn placeholder_script() -> String {
    use atlas_app::route::Intent;
    let lists: Vec<String> = atlas_app::browse::LISTS
        .iter()
        .map(|l| format!("\"{}\":\"{}\"", l.path, l.title))
        .collect();
    let intents: Vec<String> = Intent::ALL
        .iter()
        .map(|i| format!("\"{}\":\"{}\"", i.id(), i.title()))
        .collect();
    format!(
        "(()=>{{const L={{{lists}}},I={{{intents}}},q=new URLSearchParams(location.search),b=document.getElementById('sb');if(!b)return;\
const rows=n=>'<div class=\"sk\"><i style=\"width:'+[62,48,70,40,56][n%5]+'%\"></i><i></i></div>',sk=n=>Array.from({{length:n}},(_,i)=>rows(i)).join('');\
const t=L[q.get('list')]||I[q.get('intent')];const seg=location.pathname.split('/').filter(Boolean);\
if(t)b.innerHTML='<h2></h2>'+sk(10),b.firstChild.textContent=t;\
else if(q.get('place')||q.get('compare')||seg[0]==='places'||(seg.length===2&&seg[0]!=='3d'))b.innerHTML='<span class=\"tt\"></span>'+sk(6)}})()",
        lists = lists.join(","),
        intents = intents.join(","),
    )
}

/// Starts the app on the GPU where there is one, then lifts the first paint in two steps: the
/// placeholder panel as soon as the app's first frame is up (the app's own panel is live under
/// it), and the island once the map has drawn it (the basemap landed after that first frame,
/// `atlas-map`), or as soon as the canvas is up where the page shows no island, and at the
/// latest 4 s after the canvas.
///
/// This page is the app's first paint, so the app skips Rune's own CPU first frame and starts on
/// the GPU (`RUNE_CPU_FIRST = "off"`) when [`gpu_probe_script`] found a hardware adapter: the CPU
/// frame repainted the frosted panel's backdrop blur in software for over a second before the GPU
/// took over, and its map slot stayed empty anyway. Without one, Rune starts on the CPU canvas
/// as before (the panel works; the map needs WebGPU), and its first frame is `web.first.presented`
/// too; the app's first frame is that mark, except where a GPU is present but Rune was asked to
/// start on the CPU (`RUNE_CPU_FIRST` set), where it is the hand-over.
///
/// Once the app is interactive and the page idle, it registers the service worker that answers
/// the next visit from the page kept this time ([`SERVICE_WORKER`]).
///
/// The atlas download starts the moment the wasm's has finished (its resource timing entry), and
/// the app's own fetch picks it up. `atlasFirstFrame` resolves at the first frame on screen (or
/// 2.5 s after the app starts): the app decodes the atlas, a few hundred milliseconds on a phone,
/// only then, so the first frame comes first.
fn loader(a: &Assets) -> String {
    format!(
        "import init from '{js}';\
performance.mark('atlas-shell');\
const d=document.documentElement,seen=new Set();let drawn;globalThis.atlasFirstFrame=new Promise(r=>drawn=r);\
const gpu=await globalThis.atlasGpu;if(gpu&&globalThis.RUNE_CPU_FIRST===undefined)globalThis.RUNE_CPU_FIRST='off';\
const shown=globalThis.RUNE_CPU_FIRST==='off'||!gpu?'web.first.presented':'web.handover.drawn';\
const lift=()=>{{const s=document.getElementById('shell');if(!s||s.classList.contains('gone'))return;s.classList.add('gone');setTimeout(()=>s.remove(),220)}},\
soon=()=>requestAnimationFrame(()=>requestAnimationFrame(()=>setTimeout(lift,60)));\
const sw=()=>{{if('serviceWorker'in navigator)navigator.serviceWorker.register('/sw.js').catch(()=>{{}})}};\
new PerformanceObserver(l=>{{for(const e of l.getEntries()){{seen.add(e.name);if(e.name==='atlas-start')setTimeout(drawn,2500);if(e.name==='atlas-interactive')(globalThis.requestIdleCallback||setTimeout)(sw)}}if(seen.has('web.first.presented'))drawn();if(seen.has(shown)){{const s=document.getElementById('shell');if(s)s.classList.add('up');if(seen.has('atlas-map'))soon()}}}}).observe({{type:'mark',buffered:true}});\
new PerformanceObserver((l,o)=>{{if(l.getEntries().some(e=>e.name.endsWith('{wasm}'))){{o.disconnect();const p=document.createElement('link');p.rel='preload';p.as='fetch';p.crossOrigin='';p.href='{atlas}';document.head.append(p)}}}}).observe({{type:'resource',buffered:true}});\
new MutationObserver((_,o)=>{{if(document.querySelector('canvas')){{o.disconnect();if('away'in d.dataset)soon();setTimeout(lift,4000)}}}}).observe(document.body,{{childList:true,subtree:true}});\
try{{await init({{module_or_path:'{wasm}'}})}}catch(e){{drawn();console.error(e);const s=document.querySelector('#shell .sf');if(s)s.textContent='The atlas needs WebGPU or WebGL2: '+e}}",
        js = a.js,
        wasm = a.wasm,
        atlas = a.atlas,
    )
}

/// The whole-island pack the 3D world draws first, as `3d/world.json` names it.
fn world_root(dist: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dist.join("3d/world.json")).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&text).ok()?;
    let hash = manifest.get("packs")?.get("root")?.as_str()?;
    Some(format!("{}/k/root.{hash}.bin", atlas_app::WORLD_BASE))
}

/// Which view a page opens: the map (`/`) or the 3D world (`/3d/`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Map,
    World,
}

/// What the first view needs starts at once: the wasm, and the basemap for the map or the
/// world's manifest for the 3D world (which fetches the basemap once it has drawn). The atlas is
/// not needed for the first frame, so it waits for the wasm (see [`loader`]) instead of taking a
/// share of the bandwidth the wasm needs: on a 4G phone that brings the map seconds earlier,
/// and the places arrive no later.
fn preloads(a: &Assets, view: View) -> String {
    let first = match view {
        View::Map => format!(
            "<link rel=\"preload\" href=\"{}\" as=\"fetch\" crossorigin fetchpriority=\"high\">\n",
            a.basemap
        ),
        View::World => {
            let root = a.world_root.as_ref().map_or(String::new(), |root| {
                format!("<link rel=\"preload\" href=\"{root}\" as=\"fetch\" crossorigin>\n")
            });
            format!(
                "<link rel=\"preload\" href=\"{}/world.json\" as=\"fetch\" crossorigin fetchpriority=\"high\">\n{root}",
                atlas_app::WORLD_BASE
            )
        }
    };
    format!(
        "<link rel=\"modulepreload\" href=\"{js}\">\n\
<link rel=\"preload\" href=\"{wasm}\" as=\"fetch\" type=\"application/wasm\" crossorigin fetchpriority=\"high\">\n{first}",
        js = a.js,
        wasm = a.wasm,
    )
}

/// The JS snippets `app.js` imports, named in a comment for the service worker, which serves a
/// kept page only when every hashed file it loads is still cached. Not `modulepreload`: on a
/// repeat visit that compiled them ahead of the first paint (+20 ms), and on a first visit the
/// module graph's second round trip hides behind the wasm's download.
fn snippet_list(a: &Assets) -> String {
    format!("<!-- snippets: {} -->\n", a.snippets.join(" "))
}

/// The page for `view`. The world's page leaves out the island, which it never shows.
fn page(assets: &Assets, island: &str, view: View) -> String {
    let night = Theme::fallback();
    let island = if view == View::World { "" } else { island };
    format!(
        r#"<!doctype html>
<html lang="en" data-theme="{default}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="theme-color" content="{sea}">
<title>{TITLE}</title>
<meta name="description" content="{DESCRIPTION}">
<link rel="canonical" href="{SITE}/">
<meta property="og:title" content="Leonida Atlas">
<meta property="og:description" content="{OG_DESCRIPTION}">
<meta property="og:type" content="website">
<meta property="og:url" content="{SITE}/">
<meta name="twitter:card" content="summary">
<link rel="alternate" type="text/plain" href="/llms.txt" title="llms.txt">
<link rel="alternate" type="text/markdown" href="/index.md" title="Markdown">
<link rel="service-desc" type="application/openapi+json" href="/openapi.json">
<link rel="service-doc" href="/api/docs">
<link rel="sitemap" type="application/xml" href="/sitemap.xml">
<link rel="manifest" href="/manifest.webmanifest">
<link rel="apple-touch-icon" href="/icons/apple-touch-icon.png">
{preloads}{fonts}<style>{faces}{themes}{shell}</style>
<script>{pick};{gpu}</script>
{snippets}</head>
<body>
<div id="shell" aria-hidden="true">{island}{markup}</div>
<script>{placeholder}</script>
<div id="atlas" data-route="" data-atlas="{atlas}" data-basemap="{basemap}"></div>
<noscript><main><h1>Leonida Atlas</h1><p>{DESCRIPTION}</p><p>The map needs JavaScript. Everything in it is also in plain pages and APIs: <a href="/llms.txt">llms.txt</a>, <a href="/index.md">Markdown</a>, <a href="/api/docs">the HTTP API</a>, <a href="/about">about</a>.</p></main></noscript>
<script type="module">{load}</script>
</body>
</html>
"#,
        default = night.id(),
        sea = linear_hex(night.map().water),
        preloads = preloads(assets, view),
        snippets = snippet_list(assets),
        fonts = font_preloads(),
        faces = font_faces(),
        themes = theme_css(),
        shell = shell_css(),
        markup = shell_markup(),
        placeholder = placeholder_script(),
        pick = theme_script(),
        gpu = gpu_probe_script(),
        atlas = assets.atlas,
        basemap = assets.basemap,
        load = loader(assets),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> Assets {
        Assets {
            js: "/app/app.84fa2b1d00000000.js".into(),
            wasm: "/app/app_bg.e5169eb700000000.wasm".into(),
            atlas: "/data/atlas.0123456789abcdef.bin".into(),
            basemap: "/data/basemap.fedcba9876543210.bin".into(),
            snippets: vec!["/app/snippets/rune-ec7d7e57e0c90cfe/src/platform/web/bridge.js".into()],
            world_root: Some("/3d/k/root.00112233aabbccdd.bin".into()),
        }
    }

    #[test]
    fn the_page_mounts_the_app_with_its_hashed_assets() {
        let html = page(&assets(), "<svg id=\"isl\"></svg>", View::Map);
        assert!(html.contains(r#"<div id="atlas" data-route="" data-atlas="/data/atlas.0123456789abcdef.bin" data-basemap="/data/basemap.fedcba9876543210.bin"></div>"#));
        assert!(html.contains("import init from '/app/app.84fa2b1d00000000.js'"));
        assert!(html.contains(r#"<link rel="preload" href="/app/app_bg.e5169eb700000000.wasm" as="fetch" type="application/wasm" crossorigin fetchpriority="high">"#));
        // The atlas waits for the wasm; the basemap starts with it.
        assert!(!html.contains(r#"<link rel="preload" href="/data/atlas."#));
        assert!(html.contains("p.href='/data/atlas.0123456789abcdef.bin'"));
        assert!(html.contains(r#"<link rel="preload" href="/data/basemap.fedcba9876543210.bin" as="fetch" crossorigin fetchpriority="high">"#));
        assert!(html.contains(r#"<div id="shell" aria-hidden="true"><svg id="isl"></svg>"#));
        assert!(html.contains(r#"href="/index.md""#) && html.contains(r#"href="/llms.txt""#));
        for t in Theme::all() {
            assert!(html.contains(&format!("html[data-theme=\"{}\"]", t.id())));
        }
        assert!(html.contains(
            r#"@font-face{font-family:"Atlas Display";src:url(/fonts/atlas-display-2.woff2)"#
        ));
        assert!(html.contains(r#"<link rel="preload" href="/fonts/atlas-text-2.woff2""#));
        // The first paint's header is the app's: the wordmark, the field and the position plate.
        assert!(html.contains("<span>Leonida Atlas</span>"));
        assert!(html.contains(r#"<div class="me"><svg"#));
        // The adapter is asked for while the page parses, before the app starts, and a hardware
        // one starts the app on the GPU instead of Rune's CPU first frame.
        let probe = html.find("globalThis.atlasGpu=").expect("the GPU probe");
        assert!(probe < html.find("</head>").unwrap());
        assert!(html.contains("const gpu=await globalThis.atlasGpu;if(gpu&&globalThis.RUNE_CPU_FIRST===undefined)globalThis.RUNE_CPU_FIRST='off';"));
        assert!(html.find("RUNE_CPU_FIRST='off'").unwrap() < html.find("await init(").unwrap());
        // The placeholder panel goes at the app's first frame; the island waits for the map.
        assert!(html.contains("#shell.up>:not(#isl){display:none}"));
        assert!(html.contains("if(seen.has(shown)){const s=document.getElementById('shell');if(s)s.classList.add('up');if(seen.has('atlas-map'))soon()}"));
        // The world's page preloads its manifest instead of the basemap, and has no island.
        let world = page(&assets(), "<svg id=\"isl\"></svg>", View::World);
        assert!(world.contains(r#"<link rel="preload" href="/3d/world.json" as="fetch" crossorigin fetchpriority="high">"#));
        assert!(world.contains(
            r#"<link rel="preload" href="/3d/k/root.00112233aabbccdd.bin" as="fetch" crossorigin>"#
        ));
        assert!(!world.contains(r#"<link rel="preload" href="/data/basemap."#));
        assert!(!world.contains(r#"<svg id="isl">"#));
        assert!(world.contains(r#"data-basemap="/data/basemap.fedcba9876543210.bin""#));
        // Deep links name their list or answer before the app draws.
        assert!(html.contains(r#""vehicles":"Vehicles""#));
        assert!(html.contains(r#""plan":"Plan by chapter""#));
    }

    #[test]
    fn fingerprints_rename_or_copy_and_compress() {
        let dist = std::env::temp_dir().join(format!("atlas-shell-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dist);
        std::fs::create_dir_all(dist.join("app")).unwrap();
        std::fs::create_dir_all(dist.join("data")).unwrap();
        std::fs::write(dist.join("app/app.js"), "export default 1").unwrap();
        std::fs::write(dist.join("data/atlas.bin"), vec![7u8; 5000]).unwrap();
        std::fs::write(dist.join("data/atlas.00000000deadbeef.bin"), "stale").unwrap();
        let js = fingerprint(&dist, "app/app.js", Keep::Rename, false).unwrap();
        let bin = fingerprint(&dist, "data/atlas.bin", Keep::Copy, true).unwrap();
        assert!(
            is_hashed(js.trim_start_matches("/app/"), "app", "js"),
            "{js}"
        );
        assert!(!dist.join("app/app.js").exists());
        assert!(dist.join("data/atlas.bin").exists());
        assert!(!dist.join("data/atlas.00000000deadbeef.bin").exists());
        let br = std::fs::read(dist.join(format!("{}.br", bin.trim_start_matches('/')))).unwrap();
        let mut back = Vec::new();
        brotli::BrotliDecompress(&mut br.as_slice(), &mut back).unwrap();
        assert_eq!(back, vec![7u8; 5000]);
        // A second run finds the renamed file and changes nothing.
        assert_eq!(
            fingerprint(&dist, "app/app.js", Keep::Rename, false).unwrap(),
            js
        );
        let _ = std::fs::remove_dir_all(&dist);
    }

    #[test]
    fn snippet_imports_are_read_from_the_app_script() {
        let source = r#"import{a as b}from"./snippets/rune-ec7d7e57e0c90cfe/src/web/bridge.js";import{c}from'./snippets/rune-gpu-31d0099a100a2399/hot.js';import{d}from"./snippets/rune-ec7d7e57e0c90cfe/src/web/bridge.js";"#;
        assert_eq!(
            snippet_imports(source),
            vec![
                "/app/snippets/rune-ec7d7e57e0c90cfe/src/web/bridge.js",
                "/app/snippets/rune-gpu-31d0099a100a2399/hot.js",
            ]
        );
        let html = page(&assets(), "", View::Map);
        assert!(html.contains(
            "<!-- snippets: /app/snippets/rune-ec7d7e57e0c90cfe/src/platform/web/bridge.js -->"
        ));
    }

    #[test]
    fn simplification_keeps_corners_and_drops_wobble() {
        let line = [[0.0, 0.0], [5.0, 0.5], [10.0, 0.0], [10.0, 10.0]];
        assert_eq!(
            simplify(&line, 1.0),
            vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]]
        );
    }

    #[test]
    fn path_numbers_need_separators_only_before_positives() {
        let mut p = String::from("M1 2l");
        push_pair(&mut p, 3, -4);
        push_pair(&mut p, -5, 6);
        assert_eq!(p, "M1 2l3-4-5 6");
    }
}
