import { t } from "@/i18n";
import { GLOSS_PROGRESS_EVENT, type GlossProgressDetail } from "@/services/gloss-queue";
import { iframeService } from "@/services/iframe-service";
import {
  addKnownWord,
  ensureVocabData,
  getBookGlosses,
  getKnownWords,
  lemmatize,
  normalizeToken,
  removeKnownWord,
} from "@/services/vocab-service";
import { useI18nStore } from "@/store/i18n-store";
import { useVocabStore } from "@/store/vocab-store";
import { toast } from "sonner";

const TOKEN_RE = /[A-Za-z][A-Za-z'’-]*/g;
const STYLE_ID = "vocab-gloss-style";
const BUBBLE_ID = "vocab-gloss-bubble";
const RUBY_CLASS = "vocab-gloss";
/** 跳过这些容器内的文本（标签 + 常见代码块类名） */
const SKIP_SELECTOR = [
  "ruby, rt, code, pre, kbd, samp, var, tt, xmp, script, style, textarea, svg, math",
  '[class*="code" i], [class*="program" i], [class*="listing" i], [class*="source-code" i], [class*="sourcecode" i]',
].join(", ");
/** 等宽字体特征：EPUB 代码块常不用语义标签，只靠 monospace 排版 */
const MONO_FONT_RE = /mono|courier|consolas|menlo|monaco|typewriter/i;

const GLOSS_CSS = `
ruby.${RUBY_CLASS} { ruby-position: over; ruby-align: center; }
ruby.${RUBY_CLASS} > rt {
  font-size: 0.5em;
  opacity: 0.72;
  user-select: none;
  -webkit-user-select: none;
  cursor: pointer;
  padding: 0 0.15em;
  ruby-align: center;
  text-align: center;
  letter-spacing: normal;
  white-space: nowrap;
}
`;

function translateLabel(key: string, fallback: string): string {
  const locale = useI18nStore.getState().getResolvedLocale();
  return t(locale, key, fallback);
}

/**
 * 生词 ruby 注音器：为 foliate 章节文档注入 <ruby>word<rt>释义</rt></ruby>，
 * 并处理点击气泡（已认识 / 查详情）。
 */
export class GlossAnnotator {
  private bookId: string;
  private glossMap = new Map<string, string>();
  private known = new Set<string>();
  private ready = false;
  private destroyed = false;
  private liveDocs = new Set<Document>();
  private handleProgress = (event: Event) => {
    const detail = (event as CustomEvent<GlossProgressDetail>).detail;
    if (detail.bookId === this.bookId && detail.status === "success") {
      void this.reload();
    }
  };

  constructor(bookId: string) {
    this.bookId = bookId;
    window.addEventListener(GLOSS_PROGRESS_EVENT, this.handleProgress);
    void this.reload();
  }

  destroy(): void {
    this.destroyed = true;
    window.removeEventListener(GLOSS_PROGRESS_EVENT, this.handleProgress);
    this.liveDocs.clear();
    this.glossMap.clear();
  }

  /** 加载（或重载）释义与已认识词，并补注已渲染的章节 */
  private async reload(): Promise<void> {
    try {
      await ensureVocabData();
      const [glosses, knownWords] = await Promise.all([getBookGlosses(this.bookId), getKnownWords()]);
      if (this.destroyed) return;
      this.glossMap = new Map(glosses.map((item) => [item.lemma, item.gloss]));
      this.known = new Set(knownWords);
      this.ready = true;
      for (const doc of this.liveDocs) {
        this.annotateDocument(doc);
      }
    } catch (error) {
      console.warn("[gloss] annotator reload failed:", error);
    }
  }

  /** 章节 load 时调用 */
  annotate(doc: Document): void {
    if (this.destroyed) return;
    this.liveDocs.add(doc);
    this.injectStyle(doc);
    this.setupClickHandler(doc);
    if (this.ready) {
      this.annotateDocument(doc);
    }
  }

  private isEnabled(): boolean {
    const { enabled, level } = useVocabStore.getState();
    return enabled && level > 0 && this.glossMap.size > 0;
  }

  private injectStyle(doc: Document): void {
    if (doc.getElementById(STYLE_ID)) return;
    const style = doc.createElement("style");
    style.id = STYLE_ID;
    style.textContent = GLOSS_CSS;
    doc.head?.appendChild(style);
  }

  /** 判断元素是否处于等宽字体（代码）上下文，按元素缓存计算结果 */
  private monoCache = new WeakMap<Element, boolean>();

  private isMonospaceContext(el: Element): boolean {
    const cached = this.monoCache.get(el);
    if (cached !== undefined) return cached;
    const view = el.ownerDocument?.defaultView;
    const fontFamily = view ? view.getComputedStyle(el).fontFamily : "";
    const isMono = MONO_FONT_RE.test(fontFamily);
    this.monoCache.set(el, isMono);
    return isMono;
  }

  private annotateDocument(doc: Document): void {
    if (!this.isEnabled() || !doc.body) return;

    const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT, {
      acceptNode: (node) => {
        const parent = node.parentElement;
        if (!parent || parent.closest(SKIP_SELECTOR)) return NodeFilter.FILTER_REJECT;
        if (this.isMonospaceContext(parent)) return NodeFilter.FILTER_REJECT;
        return node.nodeValue?.trim() ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT;
      },
    });

    const targets: Text[] = [];
    while (walker.nextNode()) {
      targets.push(walker.currentNode as Text);
    }

    for (const textNode of targets) {
      this.annotateTextNode(doc, textNode);
    }
  }

  private lookupGloss(token: string): { lemma: string; gloss: string } | null {
    if (normalizeToken(token).length < 3) return null;
    const lemma = lemmatize(token);
    if (this.known.has(lemma)) return null;
    const gloss = this.glossMap.get(lemma);
    return gloss ? { lemma, gloss } : null;
  }

  private annotateTextNode(doc: Document, textNode: Text): void {
    const text = textNode.nodeValue ?? "";
    const matches = [...text.matchAll(TOKEN_RE)].filter((match) => this.lookupGloss(match[0]));
    if (matches.length === 0) return;

    const fragment = doc.createDocumentFragment();
    let cursor = 0;
    for (const match of matches) {
      const index = match.index ?? 0;
      const token = match[0];
      const hit = this.lookupGloss(token);
      if (!hit) continue;
      if (index > cursor) {
        fragment.appendChild(doc.createTextNode(text.slice(cursor, index)));
      }
      const ruby = doc.createElement("ruby");
      ruby.className = RUBY_CLASS;
      ruby.dataset.lemma = hit.lemma;
      ruby.appendChild(doc.createTextNode(token));
      const rt = doc.createElement("rt");
      rt.textContent = hit.gloss;
      ruby.appendChild(rt);
      fragment.appendChild(ruby);
      cursor = index + token.length;
    }
    if (cursor < text.length) {
      fragment.appendChild(doc.createTextNode(text.slice(cursor)));
    }
    textNode.parentNode?.replaceChild(fragment, textNode);
  }

  /** 全部文档中解除某词的注音包裹 */
  private unwrapLemma(lemma: string): void {
    for (const doc of this.liveDocs) {
      for (const ruby of doc.querySelectorAll(`ruby.${RUBY_CLASS}[data-lemma="${lemma}"]`)) {
        const word = ruby.firstChild?.textContent ?? "";
        ruby.replaceWith(doc.createTextNode(word));
      }
      doc.body?.normalize();
    }
  }

  private setupClickHandler(doc: Document & { vocabGlossClickAdded?: boolean }): void {
    if (doc.vocabGlossClickAdded) return;
    doc.vocabGlossClickAdded = true;

    doc.addEventListener(
      "click",
      (event: MouseEvent) => {
        const target = event.target as Element | null;
        if (target?.tagName?.toLowerCase() === "rt" && target.closest(`ruby.${RUBY_CLASS}`)) {
          event.preventDefault();
          event.stopPropagation();
          this.showBubble(doc, target.closest(`ruby.${RUBY_CLASS}`) as HTMLElement);
          return;
        }
        this.removeBubble(doc);
      },
      true,
    );
  }

  private removeBubble(doc: Document): void {
    doc.getElementById(BUBBLE_ID)?.remove();
  }

  private showBubble(doc: Document, ruby: HTMLElement): void {
    this.removeBubble(doc);
    const lemma = ruby.dataset.lemma;
    if (!lemma) return;
    const word = ruby.firstChild?.textContent ?? lemma;
    const sentence = this.extractSentence(ruby);

    const rect = ruby.getBoundingClientRect();
    const bubble = doc.createElement("div");
    bubble.id = BUBBLE_ID;
    bubble.style.cssText = [
      "position: fixed",
      "z-index: 2147483647",
      `left: ${Math.max(8, rect.left)}px`,
      `top: ${rect.bottom + 6}px`,
      "display: flex",
      "gap: 1px",
      "border-radius: 8px",
      "overflow: hidden",
      "box-shadow: 0 2px 12px rgba(0,0,0,0.25)",
      "font-size: 13px",
      "line-height: 1",
      "user-select: none",
    ].join(";");

    const makeButton = (label: string, onClick: () => void) => {
      const button = doc.createElement("button");
      button.textContent = label;
      button.style.cssText =
        "padding: 8px 12px; border: none; cursor: pointer; background: #262626; color: #fafafa; font-size: 13px;";
      button.addEventListener("click", (event) => {
        event.preventDefault();
        event.stopPropagation();
        this.removeBubble(doc);
        onClick();
      });
      return button;
    };

    bubble.appendChild(
      makeButton(translateLabel("vocab.bubble.known", "已认识"), () => {
        void this.markKnown(lemma);
      }),
    );
    bubble.appendChild(
      makeButton(translateLabel("vocab.bubble.detail", "查详情"), () => {
        const quoted = sentence ? `${word} — ${sentence}` : word;
        iframeService.sendExplainTextRequest(quoted, "explain", this.bookId);
      }),
    );
    doc.body.appendChild(bubble);
  }

  private extractSentence(ruby: HTMLElement): string {
    const block = ruby.closest("p, li, blockquote, div") ?? ruby.parentElement;
    if (!block) return "";
    // 克隆后剔除 rt，避免中文释义混入例句
    const clone = block.cloneNode(true) as HTMLElement;
    for (const rt of clone.querySelectorAll("rt")) {
      rt.remove();
    }
    return (clone.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 240);
  }

  private async markKnown(lemma: string): Promise<void> {
    try {
      await addKnownWord(lemma, "marked");
      this.known.add(lemma);
      this.unwrapLemma(lemma);
      toast.success(translateLabel("vocab.known.marked", "已标记为认识"), {
        action: {
          label: translateLabel("vocab.known.undo", "撤销"),
          onClick: () => {
            void (async () => {
              await removeKnownWord(lemma);
              this.known.delete(lemma);
              for (const doc of this.liveDocs) {
                this.annotateDocument(doc);
              }
            })();
          },
        },
      });
    } catch (error) {
      console.error("[gloss] mark known failed:", error);
      toast.error(translateLabel("vocab.known.fail", "标记失败"));
    }
  }
}
