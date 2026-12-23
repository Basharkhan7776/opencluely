import katex from 'katex';
import { Marked, Renderer } from 'marked';

export interface RenderedMarkdown {
  html: string;
  codeBlocks: Array<{ language: string; code: string }>;
}

export interface MarkdownRenderOptions {
  stripCodeBlocksToSidebar?: boolean;
}

const MATH_TOKEN_PREFIX = 'OPENCLUELY_MATH_TOKEN_';

function escapeHtml(raw: string): string {
  return raw
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

function sanitizeHref(href: string | null | undefined): string | null {
  if (!href) return null;
  const trimmed = href.trim();
  if (/^https?:\/\//i.test(trimmed)) {
    return trimmed;
  }
  return null;
}

function renderLatexExpression(expr: string, displayMode: boolean): string {
  try {
    return katex.renderToString(expr.trim(), {
      displayMode,
      throwOnError: false,
      strict: 'ignore',
    });
  } catch {
    return escapeHtml(expr);
  }
}

/**
 * Extracts LaTeX spans outside fenced and inline code so Marked never mangles underscores or asterisks.
 */
function protectMathSegments(markdown: string): {
  text: string;
  placeholders: string[];
} {
  const placeholders: string[] = [];
  const stash = (expr: string, displayMode: boolean) => {
    const idx = placeholders.length;
    placeholders.push(renderLatexExpression(expr, displayMode));
    return `${MATH_TOKEN_PREFIX}${idx}_END`;
  };

  // Split by fenced code blocks and inline code spans first so `$HOME` / `$1` stay literal.
  const codeAwareSplit = markdown.split(/(```[\s\S]*?```|`[^`\n]+`)/g);
  const transformed = codeAwareSplit
    .map((segment, index) => {
      if (index % 2 === 1) {
        return segment;
      }

      let out = segment.replace(/\$\$([\s\S]+?)\$\$/g, (_, expr: string) => stash(expr, true));
      out = out.replace(/\\\[([\s\S]+?)\\\]/g, (_, expr: string) => stash(expr, true));
      out = out.replace(/\\\((.+?)\\\)/g, (_, expr: string) => stash(expr, false));
      out = out.replace(/(?<!\\)\$([^\s$][^$\n]*?[^\s$]|[^\s$])\$/g, (_, expr: string) =>
        stash(expr, false)
      );
      return out;
    })
    .join('');

  return { text: transformed, placeholders };
}

/**
 * Renders untrusted LLM Markdown into sanitized HTML with KaTeX math and indexed copyable code blocks.
 */
export function renderAssistantMarkdown(
  source: string,
  options: MarkdownRenderOptions = {}
): RenderedMarkdown {
  if (!source.trim()) {
    return { html: '', codeBlocks: [] };
  }

  const codeBlocks: Array<{ language: string; code: string }> = [];
  const { text, placeholders } = protectMathSegments(source);

  const renderer = new Renderer();
  renderer.html = ({ text: rawHtml }) => escapeHtml(rawHtml);
  renderer.link = ({ href, title, text: linkText }) => {
    const safeUrl = sanitizeHref(href);
    const titleAttr = title ? ` title="${escapeHtml(title)}"` : '';
    if (!safeUrl) {
      return `<span>${linkText}</span>`;
    }
    return `<a href="${escapeHtml(safeUrl)}"${titleAttr} target="_blank" rel="noreferrer noopener" class="text-[#1d9bf0] underline decoration-[#1d9bf0]/40 hover:text-[#58b8f8]">${linkText}</a>`;
  };
  renderer.code = ({ text: codeText, lang }) => {
    const index = codeBlocks.length;
    const normalizedLang = (lang ?? 'text').trim().toLowerCase() || 'text';
    codeBlocks.push({ language: normalizedLang, code: codeText });
    if (options.stripCodeBlocksToSidebar) {
      return '';
    }
    return [
      `<div class="hud-code-block group relative my-4 rounded-xl border border-[#2f3336] bg-[#0a0a0a] overflow-hidden" data-code-index="${index}">`,
      `<div class="flex items-center justify-between px-4 py-2 border-b border-[#2f3336] bg-[#16181c] text-[11px] text-[#71767b] font-mono">`,
      `<span>${escapeHtml(normalizedLang)}</span>`,
      `<div class="flex items-center gap-2">`,
      `<button type="button" data-action="copy-code" data-code-index="${index}" class="px-2.5 py-1 rounded-full bg-[#eff3f4] text-[#0f1419] font-medium hover:bg-white transition-colors cursor-pointer">Copy</button>`,
      `<button type="button" data-action="type-code" data-code-index="${index}" class="px-2.5 py-1 rounded-full bg-[#1d9bf0]/20 hover:bg-[#1d9bf0]/30 text-[#58b8f8] border border-[#1d9bf0]/30 font-medium transition-colors cursor-pointer" title="Humanized Auto-Type (Esc stops)">Type</button>`,
      `</div>`,
      `</div>`,
      `<pre class="p-4 overflow-x-auto text-[12.5px] leading-relaxed font-mono text-[#e7e9ea]"><code class="language-${escapeHtml(normalizedLang)}">${escapeHtml(codeText)}</code></pre>`,
      `</div>`,
    ].join('');
  };

  const parser = new Marked({
    gfm: true,
    breaks: false,
    renderer,
  });

  let html = parser.parse(text) as string;
  placeholders.forEach((renderedMath, idx) => {
    html = html.replaceAll(`${MATH_TOKEN_PREFIX}${idx}_END`, renderedMath);
  });

  return { html, codeBlocks };
}
