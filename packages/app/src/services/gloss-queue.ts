import { createModelInstance } from "@/ai/providers/factory";
import { getBookStatus, getBookById, updateBookGlossInitMeta } from "@/services/book-service";
import { scanUnknownWords } from "@/services/gloss-scanner";
import {
  ensureVocabData,
  extractBookText,
  getBookGlosses,
  getWordGlosses,
  getWordLevel,
  saveBookGlosses,
  saveBookWords,
  type BookWordRecord,
} from "@/services/vocab-service";
import { useProviderStore } from "@/store/provider-store";
import { useVocabStore } from "@/store/vocab-store";
import type { SimpleBook } from "@/types/simple-book";
import { AsyncQueue } from "@/utils/queue";
import { generateText } from "ai";

interface GlossTask {
  bookId: string;
}

export interface GlossProgressDetail {
  bookId: string;
  status: "processing" | "success" | "failed";
  done: number;
  total: number;
}

export const GLOSS_PROGRESS_EVENT = "vocab-gloss-progress";

const BATCH_SIZE = 50;
const BATCH_RETRIES = 2;
/** 扫描管线版本：EPUB 文本提取修复后升为 2，旧结果作废重扫 */
const GLOSS_SCAN_VERSION = 2;
const CJK_RE = /[一-鿿]/;
const MAX_GLOSS_LEN = 12;

const queue = new AsyncQueue<GlossTask>();
let workerStarted = false;
const enqueuedBooks = new Set<string>();

function emitProgress(detail: GlossProgressDetail): void {
  window.dispatchEvent(new CustomEvent(GLOSS_PROGRESS_EVENT, { detail }));
}

function resolveTranslateModel() {
  const { selectedTranslateModel, selectedModel } = useProviderStore.getState();
  const selected = selectedTranslateModel ?? selectedModel;
  if (!selected) return null;
  try {
    return createModelInstance(selected.providerId, selected.modelId);
  } catch (error) {
    console.error("[gloss] Failed to create translate model:", error);
    return null;
  }
}

function sanitizeGloss(raw: unknown): string | null {
  if (typeof raw !== "string") return null;
  const gloss = raw.trim().replace(/[。，；.;,]+$/, "");
  if (!gloss || !CJK_RE.test(gloss)) return null;
  return gloss.slice(0, MAX_GLOSS_LEN);
}

function parseGlossResponse(text: string): Record<string, unknown> | null {
  const stripped = text
    .trim()
    .replace(/^```(?:json)?\s*/i, "")
    .replace(/\s*```$/, "");
  const start = stripped.indexOf("{");
  const end = stripped.lastIndexOf("}");
  if (start === -1 || end <= start) return null;
  try {
    return JSON.parse(stripped.slice(start, end + 1));
  } catch {
    return null;
  }
}

function buildPrompt(book: SimpleBook, batch: BookWordRecord[]): string {
  const items = batch.map((word) => ({
    word: word.lemma,
    sentence: word.contextSentence ?? "",
  }));
  return [
    `你是一名英汉词典编辑。以下英文单词来自书籍《${book.title}》（作者：${book.author}），每个单词附有它在书中的例句。`,
    "请给出每个单词在该例句语境下最贴切的简短中文释义：",
    "- 只给一个义项，2-6 个汉字",
    "- 不要拼音、不要英文、不要罗列多个义项",
    '严格输出 JSON 对象，键为单词原形，值为中文释义，例如 {"abandon":"抛弃"}。不要输出任何其他内容。',
    "单词列表：",
    JSON.stringify(items, null, 0),
  ].join("\n");
}

/** 翻译一批词，返回成功的释义；解析失败/缺词的留给上层重试 */
async function translateBatch(
  model: NonNullable<ReturnType<typeof resolveTranslateModel>>,
  book: SimpleBook,
  batch: BookWordRecord[],
): Promise<Map<string, string>> {
  const result = new Map<string, string>();
  let pending = batch;

  for (let attempt = 0; attempt <= BATCH_RETRIES && pending.length > 0; attempt++) {
    try {
      const { text } = await generateText({
        model,
        prompt: buildPrompt(book, pending),
        temperature: 0.2,
      });
      const parsed = parseGlossResponse(text);
      if (parsed) {
        for (const word of pending) {
          const gloss = sanitizeGloss(parsed[word.lemma]);
          if (gloss) {
            result.set(word.lemma, gloss);
          }
        }
      }
    } catch (error) {
      console.warn(`[gloss] translate batch failed (attempt ${attempt + 1}):`, error);
    }
    pending = pending.filter((word) => !result.has(word.lemma));
  }

  return result;
}

async function processTask(task: GlossTask): Promise<void> {
  const { bookId } = task;
  const { level, enabled } = useVocabStore.getState();
  if (!enabled || level <= 0) return;

  const status = await getBookStatus(bookId);
  const meta = status?.metadata?.glossInit;
  // processing 超过 10 分钟视为上次会话遗留的僵尸状态，允许重试
  const STALE_PROCESSING_MS = 10 * 60 * 1000;
  if (meta?.status === "processing" && Date.now() - (meta.updatedAt ?? 0) < STALE_PROCESSING_MS) return;
  if (meta?.status === "success" && meta.level === level && meta.version === GLOSS_SCAN_VERSION) return;

  const book = await getBookById(bookId);
  if (!book) return;

  await updateBookGlossInitMeta(bookId, {
    status: "processing",
    version: GLOSS_SCAN_VERSION,
    level,
    done: 0,
    total: 0,
    failedCount: 0,
    startedAt: Date.now(),
  });

  try {
    // 1. 提取全文并扫描生词
    const chapters = await extractBookText(bookId);
    const totalChars = chapters.reduce((sum, chapter) => sum + chapter.length, 0);
    await ensureVocabData();
    const scanned = scanUnknownWords(chapters, level);
    console.log(
      `[gloss] "${book.title}": ${chapters.length} chapters (${totalChars} chars), ${scanned.length} unknown words at level ${level}`,
    );
    if (totalChars < 1000) {
      console.warn("[gloss] extracted text is suspiciously short, EPUB parsing may have failed");
    }
    await saveBookWords(bookId, scanned);

    // 2. 预填充：跳过本书已有释义的词，全局缓存命中的直接落入本书释义
    const existing = new Set((await getBookGlosses(bookId)).map((item) => item.lemma));
    let pending = scanned.filter((word) => !existing.has(word.lemma));

    const cached = await getWordGlosses(pending.map((word) => word.lemma));
    if (cached.length > 0) {
      await saveBookGlosses(
        bookId,
        cached.map((item) => ({ lemma: item.lemma, gloss: item.gloss, level: item.level })),
      );
      const cachedSet = new Set(cached.map((item) => item.lemma));
      pending = pending.filter((word) => !cachedSet.has(word.lemma));
    }

    const total = pending.length;
    let done = 0;
    await updateBookGlossInitMeta(bookId, { total });
    emitProgress({ bookId, status: "processing", done, total });

    // 3. 分批 AI 翻译
    let failedCount = 0;
    if (total > 0) {
      const model = resolveTranslateModel();
      if (!model) {
        throw new Error("未配置 AI 模型，无法翻译生词");
      }
      for (let i = 0; i < pending.length; i += BATCH_SIZE) {
        const batch = pending.slice(i, i + BATCH_SIZE);
        const glosses = await translateBatch(model, book, batch);
        if (glosses.size > 0) {
          await saveBookGlosses(
            bookId,
            [...glosses.entries()].map(([lemma, gloss]) => ({
              lemma,
              gloss,
              level: getWordLevel(lemma) <= 4 ? getWordLevel(lemma) : null,
            })),
          );
        }
        done += batch.length;
        failedCount += batch.length - glosses.size;
        await updateBookGlossInitMeta(bookId, { done, failedCount });
        emitProgress({ bookId, status: "processing", done, total });
      }
    }

    await updateBookGlossInitMeta(bookId, {
      status: "success",
      done: total,
      failedCount,
      finishedAt: Date.now(),
    });
    emitProgress({ bookId, status: "success", done: total, total });
    console.log(`[gloss] init done for "${book.title}": ${scanned.length - failedCount}/${scanned.length} glossed`);
  } catch (error) {
    console.error("[gloss] init failed:", error);
    await updateBookGlossInitMeta(bookId, { status: "failed", finishedAt: Date.now() });
    emitProgress({ bookId, status: "failed", done: 0, total: 0 });
  } finally {
    enqueuedBooks.delete(bookId);
  }
}

async function startWorker(): Promise<void> {
  if (workerStarted) return;
  workerStarted = true;

  while (true) {
    const task = await queue.dequeue();
    if (!task) break;
    await processTask(task);
  }

  workerStarted = false;
}

/** 打开英文 EPUB 时调用：条件满足且未初始化过则入队 */
export function maybeEnqueueGlossInit(book: Pick<SimpleBook, "id" | "format" | "language">): void {
  const { level, enabled } = useVocabStore.getState();
  if (!enabled || level <= 0) return;
  if (book.format !== "EPUB") return;
  const language = (book.language ?? "").toLowerCase();
  if (!language.startsWith("en")) return;
  if (enqueuedBooks.has(book.id)) return;

  enqueuedBooks.add(book.id);
  queue.enqueue({ bookId: book.id });
  void startWorker();
}
