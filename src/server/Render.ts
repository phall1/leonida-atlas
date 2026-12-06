/**
 * One small document model rendered two ways: HTML for browsers and plain
 * fetchers, Markdown for agents (`Accept: text/markdown` or a `.md` suffix).
 * Inline text uses Markdown links and code spans; the HTML renderer escapes
 * everything else.
 */

export type Block =
  | { readonly h2: string }
  | { readonly h3: string }
  | { readonly p: string }
  | { readonly ul: ReadonlyArray<string> }
  | { readonly table: { readonly head: ReadonlyArray<string>; readonly rows: ReadonlyArray<ReadonlyArray<string>> } }
  | { readonly code: string }

export interface Doc {
  readonly title: string
  readonly description: string
  /** Absolute canonical URL. */
  readonly canonical: string
  readonly blocks: ReadonlyArray<Block>
  /** schema.org JSON-LD for the page's subject. */
  readonly jsonLd?: object
  /** Machine-readable alternates: [type, href, title]. */
  readonly alternates?: ReadonlyArray<readonly [string, string, string]>
}

const escapeHtml = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;")

/** Escapes text, then turns `[text](url)` into links and `code` into code spans. */
export const inline = (s: string) =>
  escapeHtml(s)
    .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, text: string, href: string) => `<a href="${href}">${text}</a>`)
    .replace(/`([^`]+)`/g, "<code>$1</code>")

/** Markdown table cells cannot hold pipes or newlines. */
const cell = (s: string) => s.replace(/\|/g, "\\|").replace(/\n+/g, " ")

const STYLE = `:root{font:16px/1.55 ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif;color:#d6e0e6;background:#0b1d2a}
main{max-width:60rem;margin:0 auto;padding:2rem 1.25rem 4rem}h1{font-size:1.8rem;color:#fff;margin:.2rem 0}h2{font-size:1.15rem;color:#fff;margin-top:2rem}h3{font-size:1rem;color:#fff}
a{color:#7dd3fc}code,pre{font:.85rem/1.5 ui-monospace,SFMono-Regular,Menlo,monospace}pre{background:#0d151c;border:1px solid #ffffff1a;border-radius:.6rem;overflow-x:auto;padding:.8rem}
table{border-collapse:collapse;width:100%;font-size:.9rem}th,td{border-bottom:1px solid #ffffff1a;padding:.35rem .5rem;text-align:left;vertical-align:top}th{color:#fff}
nav{font-size:.9rem;color:#8ba0ad}nav a{margin-right:.8rem}.muted{color:#8ba0ad}`

export const NAV = "[Map](/) · [Data types](/types) · [Vehicles](/vehicles) · [Robberies](/robberies) · [Missions](/missions) · [Properties](/properties) · [API](/api/docs) · [llms.txt](/llms.txt) · [MCP](/.well-known/mcp/server-card.json)"

const SEARCH_INSTRUCTIONS = "Use this search API to find relevant GTA VI records and places across this site with keywords, instead of crawling individual pages. Results are returned in Markdown."
const SEARCH_ENDPOINT = "https://gta.phall.io/.well-known/search?q={query}"
const AGENT_META = [
  `<meta name="agent:instructions" content="${SEARCH_INSTRUCTIONS}">`,
  `<meta name="agent:endpoint" content="${SEARCH_ENDPOINT}">`,
  `<meta name="agent:method" content="GET">`,
  `<meta name="agent:documentation" content="https://gta.phall.io/llms.txt">`
].join("\n")
export const FRONT_MATTER = `---
agent:
  instructions: "${SEARCH_INSTRUCTIONS}"
  endpoint: "${SEARCH_ENDPOINT}"
  method: "GET"
  documentation: "https://gta.phall.io/llms.txt"
---
`

const FOOTER = "Leonida Atlas is a fan project, not affiliated with Rockstar Games or Take-Two Interactive. Every fact carries its source and licence: see [sources](/api/overview)."

export const toHtml = (doc: Doc) => {
  const body = doc.blocks.map((b) => {
    if ("h2" in b) return `<h2>${inline(b.h2)}</h2>`
    if ("h3" in b) return `<h3>${inline(b.h3)}</h3>`
    if ("p" in b) return `<p>${inline(b.p)}</p>`
    if ("ul" in b) return `<ul>${b.ul.map((li) => `<li>${inline(li)}</li>`).join("")}</ul>`
    if ("code" in b) return `<pre><code>${escapeHtml(b.code)}</code></pre>`
    return `<table><thead><tr>${b.table.head.map((h) => `<th>${inline(h)}</th>`).join("")}</tr></thead><tbody>${b.table.rows
      .map((r) => `<tr>${r.map((c) => `<td>${inline(c)}</td>`).join("")}</tr>`)
      .join("")}</tbody></table>`
  })
  const alternates = (doc.alternates ?? []).map(([type, href, title]) => `<link rel="alternate" type="${type}" href="${escapeHtml(href)}" title="${escapeHtml(title)}">`)
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="dark">
<title>${escapeHtml(doc.title)} · Leonida Atlas</title>
<meta name="description" content="${escapeHtml(doc.description)}">
<link rel="canonical" href="${escapeHtml(doc.canonical)}">
<link rel="alternate" type="text/markdown" href="${escapeHtml(doc.canonical)}.md" title="Markdown">
${alternates.join("\n")}
<link rel="service-desc" type="application/openapi+json" href="/openapi.json">
<link rel="ai-catalog" href="/.well-known/ai-catalog.json">
${AGENT_META}
<style>${STYLE}</style>
${doc.jsonLd ? `<script type="application/ld+json">${JSON.stringify(doc.jsonLd).replace(/</g, "\\u003c")}</script>` : ""}
</head>
<body><main>
<nav>${inline(NAV)}</nav>
<h1>${escapeHtml(doc.title)}</h1>
<p class="muted">${inline(doc.description)}</p>
${body.join("\n")}
<p class="muted">${inline(FOOTER)}</p>
</main></body>
</html>
`
}

export const toMarkdown = (doc: Doc) => {
  const lines = [FRONT_MATTER, `# ${doc.title}`, "", `> ${doc.description}`, "", `Canonical: ${doc.canonical}`, ""]
  for (const b of doc.blocks) {
    if ("h2" in b) lines.push(`## ${b.h2}`, "")
    else if ("h3" in b) lines.push(`### ${b.h3}`, "")
    else if ("p" in b) lines.push(b.p, "")
    else if ("ul" in b) lines.push(...b.ul.map((li) => `- ${li}`), "")
    else if ("code" in b) lines.push("```", b.code, "```", "")
    else {
      lines.push(`| ${b.table.head.map(cell).join(" | ")} |`, `| ${b.table.head.map(() => "---").join(" | ")} |`)
      lines.push(...b.table.rows.map((r) => `| ${r.map(cell).join(" | ")} |`), "")
    }
  }
  return `${lines.join("\n").trim()}\n`
}

/** A rough token count for the `x-markdown-tokens` header (about four characters a token). */
export const tokenEstimate = (text: string) => Math.ceil(text.length / 4)
