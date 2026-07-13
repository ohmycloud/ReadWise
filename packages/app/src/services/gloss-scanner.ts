import { OFF_LIST_LEVEL, getWordLevel, lemmatize, normalizeToken } from "@/services/vocab-service";
import type { VocabLevel } from "@/store/vocab-store";

export interface ScannedWord {
  lemma: string;
  contextSentence: string | null;
}

const TOKEN_RE = /[A-Za-z][A-Za-z'’-]*/g;
/** 单本书生词上限（按词频取前 N），控制翻译成本 */
const MAX_WORDS = 3000;
const MAX_SENTENCE_LEN = 240;

export function splitSentences(text: string): string[] {
  return text
    .split(/(?<=[.!?])\s+|\n+/)
    .map((sentence) => sentence.trim())
    .filter((sentence) => sentence.length > 0);
}

interface WordStat {
  count: number;
  sentence: string | null;
  seenLowercase: boolean;
}

/**
 * 扫描全书生词：分词 -> 词形还原 -> 按读者等级过滤，记录词频与首现例句。
 * 从未以小写形式出现过的词视为专有名词，跳过。
 * 调用前需 ensureVocabData()。
 */
export function scanUnknownWords(chapters: string[], readerLevel: VocabLevel): ScannedWord[] {
  const stats = new Map<string, WordStat>();

  for (const chapter of chapters) {
    for (const sentence of splitSentences(chapter)) {
      for (const match of sentence.matchAll(TOKEN_RE)) {
        const raw = match[0];
        const normalized = normalizeToken(raw);
        if (normalized.length < 3) continue;
        const wordLevel = getWordLevel(raw);
        if (wordLevel <= readerLevel) continue;
        // 词表外的超短词多为域名/缩写等噪音
        if (wordLevel >= OFF_LIST_LEVEL && normalized.length < 4) continue;

        const lemma = lemmatize(raw);
        const isLowercaseForm = raw === raw.toLowerCase();
        let stat = stats.get(lemma);
        if (!stat) {
          stat = { count: 0, sentence: null, seenLowercase: false };
          stats.set(lemma, stat);
        }
        stat.count += 1;
        if (isLowercaseForm) {
          stat.seenLowercase = true;
          if (stat.sentence === null) {
            stat.sentence = sentence.slice(0, MAX_SENTENCE_LEN);
          }
        }
      }
    }
  }

  return [...stats.entries()]
    .filter(([, stat]) => stat.seenLowercase)
    .sort((a, b) => b[1].count - a[1].count)
    .slice(0, MAX_WORDS)
    .map(([lemma, stat]) => ({ lemma, contextSentence: stat.sentence }));
}
