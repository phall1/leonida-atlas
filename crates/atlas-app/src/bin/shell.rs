//! Writes the app's shell page, `<dist>/index.html`: the title, description, Open Graph tags and
//! the links agents read (llms.txt, the Markdown twin, the API), a first paint in the theme's own
//! colours (the sea and the panel as they will arrive), and the mount:
//!
//! ```html
//! <div id="atlas" data-route="/"></div>
//! <script type="module" src="/app/app.js"></script>  <!-- via the loader below -->
//! ```
//!
//! A prerendered page opens the app at its own record by writing its path into `data-route`.
//!
//! Usage: `atlas-shell [--dist dist]`, after `web-build.sh atlas-app --out <dist>/app`, whose
//! `index.html` carries the cache-busting versions of `app.js` and `app_bg.wasm`.

use std::fmt::Write as _;
use std::path::PathBuf;

use atlas_theme::{THEME_KEY, THEME_PARAM, Theme};

const TITLE: &str = "Leonida Atlas · GTA VI map, data API and MCP server";
const DESCRIPTION: &str = "Open GTA VI data for people and AI agents: every known place in Leonida plus vehicles, robbery targets, missions, chapters, properties and characters, each fact with its source and verification status. Interactive map, HTTP API, MCP server and plain pages.";
const OG_DESCRIPTION: &str =
    "Every known place in GTA VI: fastest cars, biggest scores, collectible hunts and routes.";
const SITE: &str = "https://gta.phall.io";

fn main() {
    let mut args = std::env::args().skip(1);
    let mut dist = PathBuf::from("dist");
    while let Some(arg) = args.next() {
        if arg == "--dist" {
            dist = args.next().map(PathBuf::from).unwrap_or(dist);
        }
    }
    let built = std::fs::read_to_string(dist.join("app/index.html")).unwrap_or_default();
    let js = version(&built, "app.js?v=");
    let wasm = version(&built, "app_bg.wasm?v=");
    let page = page(&js, &wasm);
    let out = dist.join("index.html");
    if let Err(e) = std::fs::write(&out, page) {
        eprintln!("atlas-shell: {}: {e}", out.display());
        std::process::exit(1);
    }
    // The build's own page would shadow nothing, but keep one entry point.
    let _ = std::fs::remove_file(dist.join("app/index.html"));
    println!("atlas-shell: wrote {}", out.display());
}

/// The `?v=` token after `marker` in the build's page, or empty.
fn version(html: &str, marker: &str) -> String {
    html.split_once(marker)
        .map(|(_, rest)| {
            rest.chars()
                .take_while(char::is_ascii_alphanumeric)
                .collect()
        })
        .unwrap_or_default()
}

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
            "html[data-theme=\"{}\"]{{--sea:{};--sheet:{};--raised:{};--rule:{};--text:{};--muted:{};--signal:{};--handle:{};color-scheme:{}}}",
            t.id(),
            linear_hex(t.map().water),
            hex(ui.sheet),
            hex(ui.raised),
            hex(ui.rule),
            hex(ui.text_strong),
            hex(ui.muted),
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

/// `Theme::pick` in the page, so the first paint is already in the app's theme.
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
document.documentElement.dataset.theme=t;const m=document.querySelector('meta[name=theme-color]');if(m)m.content=getComputedStyle(document.documentElement).getPropertyValue('--sea').trim()}})()",
        ids = ids.join(","),
        default = Theme::fallback().id(),
    )
}

/// The panel's resting shape, from the app's own constants (`model::PANEL_*`, `sheet::PEEK`).
fn shell_css() -> String {
    let t = Theme::fallback();
    let r = t.radii();
    format!(
        "html,body{{margin:0;width:100%;height:100%;overflow:hidden;overscroll-behavior:none;touch-action:pinch-zoom;background:var(--sea)}}\
#shell{{position:fixed;inset:0;font:15px/1.3 {text};pointer-events:none;transition:opacity .18s}}\
#shell.gone{{opacity:0}}\
.sp{{position:absolute;left:{m}px;top:{m}px;bottom:{m}px;width:{w}px;background:var(--sheet);border:1px solid var(--rule);border-radius:{panel}px;box-sizing:border-box;padding:12px}}\
.wm{{display:flex;align-items:center;gap:9px;height:24px;padding:0 4px;color:var(--text);font:600 15px/1 {display};letter-spacing:1.2px}}\
.wm i{{width:10px;height:10px;border-radius:5px;background:var(--signal)}}\
.sf{{margin-top:14px;height:44px;border-radius:{plate}px;background:var(--raised);border:1px solid var(--rule);color:var(--muted);display:flex;align-items:center;padding-left:42px;box-sizing:border-box}}\
.hd{{display:none}}\
@media (max-width:{phone}px){{.sp{{left:0;right:0;top:auto;bottom:0;width:auto;height:calc({peek}px + env(safe-area-inset-bottom));border-radius:{sheet}px {sheet}px 0 0;border:0;padding:0 12px}}.wm{{display:none}}.hd{{display:block;width:36px;height:5px;border-radius:3px;background:var(--handle);margin:10px auto 11px}}.sf{{margin-top:0;height:48px}}}}\
#atlas{{position:fixed;inset:0}}\
noscript main{{position:relative;max-width:52rem;margin:0 auto;padding:2rem 1.25rem;color:var(--text);font:16px/1.55 system-ui,sans-serif}}noscript a{{color:var(--signal)}}",
        text = t.typography().text,
        display = t.typography().display,
        m = atlas_app::model::PANEL_MARGIN,
        w = atlas_app::model::PANEL_W,
        panel = r.panel,
        plate = r.plate + 4.0,
        sheet = r.sheet,
        phone = atlas_app::model::DESKTOP_MIN_WIDTH - 1.0,
        peek = atlas_app::sheet::PEEK,
    )
}

/// Loads the app, then lifts the first paint once Rune's canvas has drawn.
fn loader(js: &str, wasm: &str) -> String {
    format!(
        "import init from '/app/app.js?v={js}';\
performance.mark('atlas-shell');\
const lift=()=>{{const s=document.getElementById('shell');if(!s)return;s.classList.add('gone');setTimeout(()=>s.remove(),220)}};\
new MutationObserver((_,o)=>{{if(document.querySelector('canvas')){{o.disconnect();requestAnimationFrame(()=>requestAnimationFrame(()=>setTimeout(lift,60)))}}}}).observe(document.body,{{childList:true,subtree:true}});\
try{{await init({{module_or_path:'/app/app_bg.wasm?v={wasm}'}})}}catch(e){{console.error(e);const s=document.querySelector('#shell .sf');if(s)s.textContent='The atlas needs WebGPU or WebGL2: '+e}}"
    )
}

fn page(js: &str, wasm: &str) -> String {
    let night = Theme::fallback();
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
{fonts}<link rel="preload" href="/app/app_bg.wasm?v={wasm}" as="fetch" type="application/wasm" crossorigin>
<link rel="preload" href="/data/atlas-version.json" as="fetch" crossorigin>
<link rel="modulepreload" href="/app/app.js?v={js}">
<style>{faces}{themes}{shell}</style>
<script>{pick}</script>
</head>
<body>
<div id="shell" aria-hidden="true"><div class="sp"><div class="hd"></div><div class="wm"><i></i>LEONIDA ATLAS</div><div class="sf">Search Leonida</div></div></div>
<div id="atlas" data-route=""></div>
<noscript><main><h1>Leonida Atlas</h1><p>{DESCRIPTION}</p><p>The map needs JavaScript. Everything in it is also in plain pages and APIs: <a href="/llms.txt">llms.txt</a>, <a href="/index.md">Markdown</a>, <a href="/api/docs">the HTTP API</a>, <a href="/about">about</a>.</p></main></noscript>
<script type="module">{load}</script>
</body>
</html>
"#,
        default = night.id(),
        sea = linear_hex(night.map().water),
        fonts = font_preloads(),
        faces = font_faces(),
        themes = theme_css(),
        shell = shell_css(),
        pick = theme_script(),
        load = loader(js, wasm),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_mounts_the_app_with_its_versions() {
        let built = "import init from './app.js?v=84fa2b1d';\nawait init({ module_or_path: './app_bg.wasm?v=e5169eb7' });";
        let (js, wasm) = (
            version(built, "app.js?v="),
            version(built, "app_bg.wasm?v="),
        );
        assert_eq!((js.as_str(), wasm.as_str()), ("84fa2b1d", "e5169eb7"));
        let html = page(&js, &wasm);
        assert!(html.contains(r#"<div id="atlas" data-route=""></div>"#));
        assert!(html.contains("/app/app.js?v=84fa2b1d"));
        assert!(html.contains(r#"href="/index.md""#) && html.contains(r#"href="/llms.txt""#));
        for t in Theme::all() {
            assert!(html.contains(&format!("html[data-theme=\"{}\"]", t.id())));
        }
        assert!(html.contains(
            r#"@font-face{font-family:"Atlas Display";src:url(/fonts/atlas-display-2.woff2)"#
        ));
        assert!(html.contains(r#"<link rel="preload" href="/fonts/atlas-text-2.woff2""#));
    }
}
