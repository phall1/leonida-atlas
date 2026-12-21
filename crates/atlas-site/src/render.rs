//! One small document model rendered two ways: HTML for browsers and plain
//! fetchers, Markdown for agents (`<canonical>.md`). Inline text uses
//! Markdown links and code spans; the HTML renderer escapes everything else.
//! A port of `src/server/Render.ts`, restyled in the atlas theme (December
//! 2026): the HTML no longer matches the TypeScript pages byte for byte.

use regex_lite::{Captures, Regex};
use serde_json::Value;
use std::sync::OnceLock;

pub enum Block {
    H2(String),
    H3(String),
    P(String),
    Ul(Vec<String>),
    Table {
        head: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Code(String),
    /// Label and value rows (`- Label: value` in Markdown).
    Dl(Vec<(String, String)>),
    /// The page's one primary action, a link ("See on the map").
    Action {
        label: String,
        href: String,
    },
    /// A record's facts or relations: a label with its status and source, the
    /// value with its note. Markdown gets a table under `head`: four columns
    /// (label, value, status, note) or five (with the source before the note).
    Facts {
        head: &'static [&'static str],
        rows: Vec<FactRow>,
    },
}

pub struct FactRow {
    pub label: String,
    pub value: String,
    /// The raw status (`confirmed`, `community-reported`, ...).
    pub status: String,
    pub source: String,
    pub note: String,
}

pub struct Doc {
    pub title: String,
    pub description: String,
    /// Absolute canonical URL.
    pub canonical: String,
    pub blocks: Vec<Block>,
    /// schema.org JSON-LD for the page's subject.
    pub json_ld: Option<Value>,
    /// Machine-readable alternates: (type, href, title).
    pub alternates: Vec<(String, String, String)>,
}

pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn link_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[([^\]]+)\]\(([^)\s]+)\)").expect("link pattern"))
}

fn strong_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\*\*([^*]+)\*\*").expect("strong pattern"))
}

fn code_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"`([^`]+)`").expect("code pattern"))
}

/// Escapes text, then turns `[text](url)` into links, `**text**` into strong
/// text and `code` into code spans.
pub fn inline(s: &str) -> String {
    let escaped = escape_html(s);
    let escaped = if escaped.contains("**") {
        strong_re()
            .replace_all(&escaped, |c: &Captures| {
                format!("<strong>{}</strong>", &c[1])
            })
            .into_owned()
    } else {
        escaped
    };
    let linked = link_re().replace_all(&escaped, |c: &Captures| {
        format!("<a href=\"{}\">{}</a>", &c[2], &c[1])
    });
    code_re()
        .replace_all(&linked, |c: &Captures| format!("<code>{}</code>", &c[1]))
        .into_owned()
}

/// Markdown table cells cannot hold pipes or newlines.
fn cell(s: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let newlines = RE.get_or_init(|| Regex::new(r"\n+").expect("newline pattern"));
    newlines
        .replace_all(&s.replace('|', "\\|"), " ")
        .into_owned()
}

/// Page CSS in the atlas theme (DESIGN.md): night's tokens, day's under a
/// light system preference (`tests::css_tokens_match_the_themes` keeps them
/// equal to `crates/atlas-theme/themes`), Atlas Display and Atlas Text, rows
/// on hairline rules, sodium only on the one action.
pub const STYLE: &str = concat!(
    r#"@font-face{font-family:"Atlas Display";src:url(/fonts/atlas-display-2.woff2) format("woff2");font-weight:800;font-display:swap}"#,
    r#"@font-face{font-family:"Atlas Text";src:url(/fonts/atlas-text-2.woff2) format("woff2");font-weight:400 700;font-display:swap}"#,
    ":root{--page:#0b1311;--sheet:#121b18;--raised:#1b2622;--rule:rgba(241, 234, 220, .12);--ruleStrong:rgba(241, 234, 220, .28);--underline:rgba(241, 234, 220, .4);--text:#f1eadc;--text2:#e4ddcf;--text3:#c9c6b8;--muted:#9ea89f;--subtle:#7d877f;--signal:#ffae1a;--signalHover:#ffbb3d;--onSignal:#1a1204;--unknown:#5f6a64;--sage:#93b394;--brass:#c4ab7c;--slate:#96a9c4;--dusk:#bf9db6}",
    "@media (prefers-color-scheme:light){:root{--page:#f3eee3;--sheet:#fbf8f1;--raised:#ece6d9;--rule:rgba(29, 36, 32, .14);--ruleStrong:rgba(29, 36, 32, .3);--underline:rgba(29, 36, 32, .45);--text:#1d2420;--text2:#2b332e;--text3:#3c4540;--muted:#59615b;--subtle:#626a64;--signal:#a14f00;--signalHover:#8c4500;--onSignal:#ffffff;--unknown:#8a918b;--sage:#4b774d;--brass:#8a6a28;--slate:#4a6896;--dusk:#83567b}}",
    r#":root{color-scheme:dark light;background:var(--page);color:var(--text);font:400 16px/1.4 "Atlas Text",ui-sans-serif,system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;font-variant-numeric:tabular-nums lining-nums;-webkit-text-size-adjust:100%;text-rendering:optimizeLegibility}"#,
    "body{margin:0}",
    "a{color:inherit;text-decoration:underline 1px var(--underline);text-underline-offset:3px}a:hover{text-decoration-color:currentColor}",
    ":focus-visible{outline:2px solid var(--signal);outline-offset:2px}",
    ".top{display:flex;align-items:center;gap:24px;max-width:52rem;margin:0 auto;padding:16px 20px;border-bottom:1px solid var(--rule)}",
    ".mark{display:flex;align-items:center;gap:8px;font-weight:700;font-size:14px;text-decoration:none;white-space:nowrap}",
    ".mark:before{content:\"\";width:7px;height:7px;background:var(--muted);transform:rotate(45deg)}",
    "nav{display:flex;gap:16px;overflow-x:auto;white-space:nowrap;font-size:14px;color:var(--muted);scrollbar-width:none;mask-image:linear-gradient(90deg,#000 90%,transparent)}",
    "nav a{text-decoration:none}nav a:hover{color:var(--text)}",
    "main{max-width:52rem;margin:0 auto;padding:40px 20px 64px}",
    r#"h1,h2,h3,.act a{font-family:"Atlas Display","Arial Narrow","Roboto Condensed",ui-sans-serif,sans-serif;font-weight:800;line-height:1.15;letter-spacing:0}"#,
    "h1{font-size:44px;margin:0 0 12px;color:var(--text)}",
    "h2{font-size:28px;margin:48px 0 4px;color:var(--text)}h3{font-size:20px;margin:32px 0 4px}",
    ".lede{font-size:20px;line-height:1.4;color:var(--text2);margin:0 0 24px;max-width:40rem}",
    "p{margin:12px 0;color:var(--text2)}strong{font-weight:600;color:var(--text)}",
    r#"code{font:inherit;font-size:14px;color:var(--text3);white-space:nowrap}"#,
    r#"pre{background:var(--sheet);border-top:1px solid var(--rule);border-bottom:1px solid var(--rule);overflow-x:auto;padding:12px 0}pre code{font:14px/1.5 ui-monospace,SFMono-Regular,Menlo,monospace;white-space:pre}"#,
    ".act{margin:0 0 32px}.act a{display:inline-flex;align-items:center;min-height:44px;padding:0 20px;border-radius:6px;background:var(--signal);color:var(--onSignal);font-size:20px;text-decoration:none}.act a:hover{background:var(--signalHover)}",
    "ul{list-style:none;margin:8px 0;padding:0}li{padding:12px 0;border-bottom:1px solid var(--rule)}",
    "dl{margin:8px 0;display:grid;grid-template-columns:minmax(9rem,max-content) 1fr}dt,dd{margin:0;padding:12px 0;border-bottom:1px solid var(--rule)}dt{color:var(--muted);padding-right:24px}dd{color:var(--text)}",
    "table{border-collapse:collapse;width:100%;margin:8px 0}th,td{border-bottom:1px solid var(--rule);padding:12px 16px 12px 0;text-align:left;vertical-align:top;overflow-wrap:break-word}",
    "thead th{font-size:14px;font-weight:600;color:var(--text3);padding-top:4px;border-bottom-color:var(--ruleStrong)}",
    ".wrap{overflow-x:auto}",
    ".facts th{font-weight:400;color:var(--text2);width:40%}.facts td{font-weight:600;color:var(--text)}.facts td a{font-weight:600}.note a{font-weight:400}",
    ".meta,.note{display:block;margin-top:4px;font-size:12px;font-weight:400;color:var(--subtle)}.meta code{font-size:inherit;color:inherit}.meta i{display:inline-block;width:7px;height:7px;border-radius:50%;margin-right:6px;background:var(--unknown)}",
    ".s-confirmed i{background:var(--sage)}.s-community-reported i{background:var(--brass)}.s-estimated i{background:var(--slate)}.s-speculative i{background:var(--dusk)}",
    "footer{max-width:52rem;margin:0 auto;padding:24px 20px 48px;border-top:1px solid var(--rule);font-size:14px;color:var(--muted)}",
    "@media (max-width:600px){h1{font-size:36px}h2{font-size:24px}.lede{font-size:16px}main{padding-top:28px}.top{gap:16px}dl{grid-template-columns:1fr}dt{padding-bottom:0;border:0}dd{padding-top:2px}.facts th{width:50%}}",
);

/// The header's links, without the Markdown separators.
fn nav_links() -> String {
    NAV.split(" · ").map(inline).collect()
}

pub const NAV: &str = "[Map](/) · [Data types](/types) · [Vehicles](/vehicles) · [Robberies](/robberies) · [Missions](/missions) · [Properties](/properties) · [API](/api/docs) · [llms.txt](/llms.txt) · [MCP](/.well-known/mcp/server-card.json)";

const SEARCH_INSTRUCTIONS: &str = "Use this search API to find relevant GTA VI records and places across this site with keywords, instead of crawling individual pages. Results are returned in Markdown.";
const SEARCH_ENDPOINT: &str = "https://gta.phall.io/.well-known/search?q={query}";

fn agent_meta() -> String {
    [
        format!("<meta name=\"agent:instructions\" content=\"{SEARCH_INSTRUCTIONS}\">"),
        format!("<meta name=\"agent:endpoint\" content=\"{SEARCH_ENDPOINT}\">"),
        "<meta name=\"agent:method\" content=\"GET\">".to_owned(),
        "<meta name=\"agent:documentation\" content=\"https://gta.phall.io/llms.txt\">".to_owned(),
    ]
    .join("\n")
}

/// YAML front matter on every Markdown page: where agents can search.
pub fn front_matter() -> String {
    format!(
        "---\nagent:\n  instructions: \"{SEARCH_INSTRUCTIONS}\"\n  endpoint: \"{SEARCH_ENDPOINT}\"\n  method: \"GET\"\n  documentation: \"https://gta.phall.io/llms.txt\"\n---\n"
    )
}

const FOOTER: &str = "Leonida Atlas is a fan project, not affiliated with Rockstar Games or Take-Two Interactive. Every fact carries its source and licence: see [sources](/api/overview).";

fn html_block(block: &Block) -> String {
    match block {
        Block::H2(t) => format!("<h2>{}</h2>", inline(t)),
        Block::H3(t) => format!("<h3>{}</h3>", inline(t)),
        Block::P(t) => format!("<p>{}</p>", inline(t)),
        Block::Ul(items) => format!(
            "<ul>{}</ul>",
            items
                .iter()
                .map(|li| format!("<li>{}</li>", inline(li)))
                .collect::<String>()
        ),
        Block::Code(code) => format!("<pre><code>{}</code></pre>", escape_html(code)),
        Block::Dl(rows) => format!(
            "<dl>{}</dl>",
            rows.iter()
                .map(|(k, v)| format!("<dt>{}</dt><dd>{}</dd>", inline(k), inline(v)))
                .collect::<String>()
        ),
        Block::Action { label, href } => format!(
            "<p class=\"act\"><a href=\"{}\">{}</a></p>",
            escape_html(href),
            escape_html(label)
        ),
        Block::Facts { rows, .. } => format!(
            "<table class=\"facts\"><tbody>{}</tbody></table>",
            rows.iter().map(html_fact).collect::<String>()
        ),
        Block::Table { head, rows } => {
            let head: String = head
                .iter()
                .map(|h| format!("<th>{}</th>", inline(h)))
                .collect();
            let rows: String = rows
                .iter()
                .map(|r| {
                    format!(
                        "<tr>{}</tr>",
                        r.iter()
                            .map(|c| format!("<td>{}</td>", inline(c)))
                            .collect::<String>()
                    )
                })
                .collect();
            format!(
                "<div class=\"wrap\"><table><thead><tr>{head}</tr></thead><tbody>{rows}</tbody></table></div>"
            )
        }
    }
}

/// A status class name: the status itself when it is one of the known few.
fn status_class(status: &str) -> &str {
    match status {
        "confirmed" | "community-reported" | "estimated" | "speculative" => status,
        _ => "unknown",
    }
}

fn url_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"https?://([^/\s]+)[^\s]*").expect("url pattern"))
}

/// A note with its bare URLs as short links to their host ("gtabase.com").
fn note_html(note: &str) -> String {
    url_re()
        .replace_all(&escape_html(note), |c: &Captures| {
            format!(
                "<a href=\"{}\">{}</a>",
                &c[0],
                c[1].trim_start_matches("www.")
            )
        })
        .into_owned()
}

fn html_fact(f: &FactRow) -> String {
    let source = if f.source.is_empty() {
        String::new()
    } else {
        format!(" · <code>{}</code>", escape_html(&f.source))
    };
    let note = if f.note.is_empty() {
        String::new()
    } else {
        format!("<span class=\"note\">{}</span>", note_html(&f.note))
    };
    format!(
        "<tr><th scope=\"row\">{label}<span class=\"meta s-{class}\"><i></i>{status}{source}</span></th><td>{value}{note}</td></tr>",
        label = inline(&f.label),
        class = status_class(&f.status),
        status = escape_html(&crate::text::status_text(&f.status)),
        value = inline(&f.value),
    )
}

/// `JSON.stringify(jsonLd)` made safe inside a `<script>` element.
fn json_ld_script(doc: &Doc) -> String {
    doc.json_ld.as_ref().map_or_else(String::new, |value| {
        format!(
            "<script type=\"application/ld+json\">{}</script>",
            atlas_core::wire::to_js_json(value).replace('<', "\\u003c")
        )
    })
}

pub fn to_html(doc: &Doc) -> String {
    let body: Vec<String> = doc.blocks.iter().map(html_block).collect();
    let alternates: Vec<String> = doc
        .alternates
        .iter()
        .map(|(kind, href, title)| {
            format!(
                "<link rel=\"alternate\" type=\"{kind}\" href=\"{}\" title=\"{}\">",
                escape_html(href),
                escape_html(title)
            )
        })
        .collect();
    let canonical = escape_html(&doc.canonical);
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"color-scheme\" content=\"dark light\">\n<title>{title} · Leonida Atlas</title>\n<meta name=\"description\" content=\"{description}\">\n<link rel=\"canonical\" href=\"{canonical}\">\n<link rel=\"alternate\" type=\"text/markdown\" href=\"{canonical}.md\" title=\"Markdown\">\n{alternates}\n<link rel=\"service-desc\" type=\"application/openapi+json\" href=\"/openapi.json\">\n<link rel=\"ai-catalog\" href=\"/.well-known/ai-catalog.json\">\n{meta}\n<style>{STYLE}</style>\n{json_ld}\n</head>\n<body>\n<header class=\"top\"><a class=\"mark\" href=\"/\">Leonida Atlas</a><nav>{nav}</nav></header>\n<main>\n<h1>{title}</h1>\n<p class=\"lede\">{lede}</p>\n{body}\n</main>\n<footer>{footer}</footer>\n</body>\n</html>\n",
        title = escape_html(&doc.title),
        description = escape_html(&doc.description),
        alternates = alternates.join("\n"),
        meta = agent_meta(),
        json_ld = json_ld_script(doc),
        nav = nav_links(),
        lede = inline(&doc.description),
        body = body.join("\n"),
        footer = inline(FOOTER),
    )
}

fn markdown_block(block: &Block, lines: &mut Vec<String>) {
    match block {
        Block::H2(t) => lines.extend([format!("## {t}"), String::new()]),
        Block::H3(t) => lines.extend([format!("### {t}"), String::new()]),
        Block::P(t) => lines.extend([t.clone(), String::new()]),
        Block::Ul(items) => {
            lines.extend(items.iter().map(|li| format!("- {li}")));
            lines.push(String::new());
        }
        Block::Code(code) => lines.extend([
            "```".to_owned(),
            code.clone(),
            "```".to_owned(),
            String::new(),
        ]),
        Block::Dl(rows) => {
            lines.extend(rows.iter().map(|(k, v)| format!("- {k}: {v}")));
            lines.push(String::new());
        }
        Block::Action { label, href } => {
            lines.extend([format!("[{label}]({href})"), String::new()])
        }
        Block::Facts { head, rows } => {
            let table = Block::Table {
                head: head.iter().map(|h| (*h).to_owned()).collect(),
                rows: rows
                    .iter()
                    .map(|f| {
                        let mut cells = vec![f.label.clone(), f.value.clone(), f.status.clone()];
                        if head.len() == 5 {
                            cells.push(f.source.clone());
                        }
                        cells.push(f.note.clone());
                        cells
                    })
                    .collect(),
            };
            markdown_block(&table, lines);
        }
        Block::Table { head, rows } => {
            let row = |cells: &[String]| {
                format!(
                    "| {} |",
                    cells
                        .iter()
                        .map(|c| cell(c))
                        .collect::<Vec<_>>()
                        .join(" | ")
                )
            };
            lines.push(row(head));
            lines.push(format!("| {} |", vec!["---"; head.len()].join(" | ")));
            lines.extend(rows.iter().map(|r| row(r)));
            lines.push(String::new());
        }
    }
}

pub fn to_markdown(doc: &Doc) -> String {
    let mut lines = vec![
        front_matter(),
        format!("# {}", doc.title),
        String::new(),
        format!("> {}", doc.description),
        String::new(),
        format!("Canonical: {}", doc.canonical),
        String::new(),
    ];
    for block in &doc.blocks {
        markdown_block(block, &mut lines);
    }
    format!("{}\n", lines.join("\n").trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_escapes_then_links() {
        assert_eq!(
            inline("a <b> [x & y](/p?q=1) `c`"),
            "a &lt;b&gt; <a href=\"/p?q=1\">x &amp; y</a> <code>c</code>"
        );
    }

    #[test]
    fn bold_becomes_strong() {
        assert_eq!(inline("**Gap:** a"), "<strong>Gap:</strong> a");
    }

    /// The `--token:value` pairs in one `:root{...}` block of [`STYLE`].
    fn tokens(block: &str) -> Vec<(&str, &str)> {
        block
            .split(';')
            .filter_map(|d| d.strip_prefix("--")?.split_once(':'))
            .collect()
    }

    /// The page CSS carries night's tokens, and day's under a light system
    /// preference, exactly as the theme files say.
    #[test]
    fn css_tokens_match_the_themes() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../atlas-theme/themes/");
        let night_block = STYLE
            .split(":root{")
            .nth(1)
            .and_then(|b| b.split('}').next())
            .expect("night tokens");
        let day_block = STYLE
            .split("@media (prefers-color-scheme:light){:root{")
            .nth(1)
            .and_then(|b| b.split('}').next())
            .expect("day tokens");
        for (theme, block) in [("night", night_block), ("day", day_block)] {
            let json: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(format!("{root}{theme}.json")).expect("theme file"),
            )
            .expect("theme json");
            let pairs = tokens(block);
            assert!(pairs.len() >= 19, "{theme}: {} tokens", pairs.len());
            for (name, value) in pairs {
                let want = json["ui"][name]
                    .as_str()
                    .or_else(|| json["tones"][name].as_str())
                    .unwrap_or_else(|| panic!("{theme} has no token {name}"));
                assert_eq!(value, want, "{theme} --{name}");
            }
        }
        assert!(STYLE.contains("url(/fonts/atlas-display-2.woff2)"));
        assert!(STYLE.contains("url(/fonts/atlas-text-2.woff2)"));
    }

    #[test]
    fn cells_hold_no_pipes_or_newlines() {
        assert_eq!(cell("a|b\n\nc"), "a\\|b c");
    }
}
