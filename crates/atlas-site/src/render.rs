//! One small document model rendered two ways: HTML for browsers and plain
//! fetchers, Markdown for agents (`<canonical>.md`). Inline text uses
//! Markdown links and code spans; the HTML renderer escapes everything else.
//! A port of `src/server/Render.ts`; the output is byte for byte the same.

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

fn code_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"`([^`]+)`").expect("code pattern"))
}

/// Escapes text, then turns `[text](url)` into links and `code` into code spans.
pub fn inline(s: &str) -> String {
    let escaped = escape_html(s);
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

/// Page CSS, unchanged from the TypeScript pages (these pages predate the
/// theme tokens and are not part of the app UI).
const STYLE: &str = r#":root{font:16px/1.55 ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif;color:#d6e0e6;background:#0b1d2a}
main{max-width:60rem;margin:0 auto;padding:2rem 1.25rem 4rem}h1{font-size:1.8rem;color:#fff;margin:.2rem 0}h2{font-size:1.15rem;color:#fff;margin-top:2rem}h3{font-size:1rem;color:#fff}
a{color:#7dd3fc}code,pre{font:.85rem/1.5 ui-monospace,SFMono-Regular,Menlo,monospace}pre{background:#0d151c;border:1px solid #ffffff1a;border-radius:.6rem;overflow-x:auto;padding:.8rem}
table{border-collapse:collapse;width:100%;font-size:.9rem}th,td{border-bottom:1px solid #ffffff1a;padding:.35rem .5rem;text-align:left;vertical-align:top}th{color:#fff}
nav{font-size:.9rem;color:#8ba0ad}nav a{margin-right:.8rem}.muted{color:#8ba0ad}"#;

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
            format!("<table><thead><tr>{head}</tr></thead><tbody>{rows}</tbody></table>")
        }
    }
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
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"color-scheme\" content=\"dark\">\n<title>{title} · Leonida Atlas</title>\n<meta name=\"description\" content=\"{description}\">\n<link rel=\"canonical\" href=\"{canonical}\">\n<link rel=\"alternate\" type=\"text/markdown\" href=\"{canonical}.md\" title=\"Markdown\">\n{alternates}\n<link rel=\"service-desc\" type=\"application/openapi+json\" href=\"/openapi.json\">\n<link rel=\"ai-catalog\" href=\"/.well-known/ai-catalog.json\">\n{meta}\n<style>{STYLE}</style>\n{json_ld}\n</head>\n<body><main>\n<nav>{nav}</nav>\n<h1>{title}</h1>\n<p class=\"muted\">{lede}</p>\n{body}\n<p class=\"muted\">{footer}</p>\n</main></body>\n</html>\n",
        title = escape_html(&doc.title),
        description = escape_html(&doc.description),
        alternates = alternates.join("\n"),
        meta = agent_meta(),
        json_ld = json_ld_script(doc),
        nav = inline(NAV),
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
    fn cells_hold_no_pipes_or_newlines() {
        assert_eq!(cell("a|b\n\nc"), "a\\|b c");
    }
}
