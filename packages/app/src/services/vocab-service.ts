import type { VocabLevel } from "@/store/vocab-store";
import { invoke } from "@tauri-apps/api/core";

/** 词表：word -> 等级(1-4)；词形还原表：变形 -> 原形。均懒加载，常驻内存 */
let wordLevels: Record<string, number> | null = null;
let lemmas: Record<string, string> | null = null;
let loading: Promise<void> | null = null;

export async function ensureVocabData(): Promise<void> {
  if (wordLevels && lemmas) return;
  if (!loading) {
    loading = (async () => {
      const [levelsModule, lemmasModule] = await Promise.all([
        import("@/assets/vocab/word-levels.json"),
        import("@/assets/vocab/lemmas-en.json"),
      ]);
      // 用无原型对象承载词表：普通对象查 "constructor"/"toString" 等词会命中 Object.prototype 成员
      wordLevels = Object.assign(Object.create(null), levelsModule.default) as Record<string, number>;
      lemmas = Object.assign(Object.create(null), lemmasModule.default) as Record<string, string>;
    })();
  }
  await loading;
}

/** 词表外单词的虚拟等级（高于所有读者等级） */
export const OFF_LIST_LEVEL = 5;

/** 统一弯引号并剥离缩写后缀（don't -> do, it's -> it） */
export function normalizeToken(raw: string): string {
  return raw
    .toLowerCase()
    .replace(/’/g, "'")
    .replace(/n't$/, "")
    .replace(/'(?:s|ll|ve|re|d|m|t)$/, "");
}

/** 变形还原为原形；不在表中则原样返回 */
export function lemmatize(word: string): string {
  const normalized = normalizeToken(word);
  return lemmas?.[normalized] ?? normalized;
}

/** 词的等级：1-4；不在词表中视为 OFF_LIST_LEVEL。表面形优先（data 直接命中，不被还原成 datum） */
export function getWordLevel(word: string): number {
  const normalized = normalizeToken(word);
  const direct = wordLevels?.[normalized];
  if (direct !== undefined) return direct;
  const lemma = lemmas?.[normalized] ?? normalized;
  return wordLevels?.[lemma] ?? OFF_LIST_LEVEL;
}

/** 是否为读者的生词 */
export function isUnknownWord(word: string, readerLevel: VocabLevel): boolean {
  if (readerLevel <= 0) return false;
  return getWordLevel(word) > readerLevel;
}

export interface TestWord {
  word: string;
  level: number;
}

/** 每级随机抽 perLevel 个词，按等级从低到高排列 */
export function sampleTestWords(perLevel = 5): TestWord[] {
  if (!wordLevels) return [];
  const byLevel = new Map<number, string[]>();
  for (const [word, level] of Object.entries(wordLevels)) {
    // 太短的词（a, an, ox…）不适合做测试题
    if (word.length < 4) continue;
    const bucket = byLevel.get(level);
    if (bucket) bucket.push(word);
    else byLevel.set(level, [word]);
  }

  const result: TestWord[] = [];
  for (const level of [1, 2, 3, 4]) {
    const bucket = byLevel.get(level) ?? [];
    for (let i = 0; i < perLevel && bucket.length > 0; i++) {
      const index = Math.floor(Math.random() * bucket.length);
      result.push({ word: bucket[index], level });
      bucket.splice(index, 1);
    }
  }
  return result;
}

// ---------- 数据库（Rust 端）----------

export interface BookWordRecord {
  lemma: string;
  contextSentence: string | null;
}

export interface WordGlossRecord {
  lemma: string;
  gloss: string;
  level: number | null;
}

/** 提取整本书各章节的纯文本（用于生词扫描） */
export async function extractBookText(bookId: string): Promise<string[]> {
  return invoke<string[]>("plugin:epub|extract_book_text", { bookId });
}

/** 覆盖式保存一本书的生词扫描结果 */
export async function saveBookWords(bookId: string, words: BookWordRecord[]): Promise<void> {
  await invoke("save_book_words", { bookId, words });
}

export async function getBookWords(bookId: string): Promise<BookWordRecord[]> {
  return invoke<BookWordRecord[]>("get_book_words", { bookId });
}

/** 保存语境释义（按书），同时回填全局兜底缓存 */
export async function saveBookGlosses(
  bookId: string,
  glosses: { lemma: string; gloss: string; level: number | null }[],
): Promise<void> {
  await invoke("save_book_glosses", { bookId, glosses });
}

export async function getBookGlosses(bookId: string): Promise<WordGlossRecord[]> {
  return invoke<WordGlossRecord[]>("get_book_glosses", { bookId });
}

/** 全局兜底缓存批量查询 */
export async function getWordGlosses(lemmas: string[]): Promise<WordGlossRecord[]> {
  if (lemmas.length === 0) return [];
  return invoke<WordGlossRecord[]>("get_word_glosses", { lemmas });
}

export async function addKnownWord(lemma: string, source: "marked" | "test"): Promise<void> {
  await invoke("add_known_word", { lemma, source });
}

export async function removeKnownWord(lemma: string): Promise<void> {
  await invoke("remove_known_word", { lemma });
}

export async function getKnownWords(): Promise<string[]> {
  return invoke<string[]>("get_known_words");
}

/** 判级：某级认识率 >= 60% 视为通过，取最高通过级 */
export function evaluateTestResult(answers: { level: number; known: boolean }[]): VocabLevel {
  let resolved = 0;
  for (const level of [1, 2, 3, 4]) {
    const group = answers.filter((answer) => answer.level === level);
    if (group.length === 0) break;
    const knownCount = group.filter((answer) => answer.known).length;
    if (knownCount / group.length >= 0.6) {
      resolved = level;
    } else {
      break;
    }
  }
  return resolved as VocabLevel;
}
