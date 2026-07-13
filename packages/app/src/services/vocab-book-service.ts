import { ensureVocabData, getWordLevel, getWordGlosses, lemmatize, OFF_LIST_LEVEL } from "@/services/vocab-service";
import { invoke } from "@tauri-apps/api/core";

export type VocabBookStatus = "learning" | "mastered";

export interface VocabBookEntry {
  lemma: string;
  word: string;
  gloss: string | null;
  level: number | null;
  contextSentence: string | null;
  bookId: string | null;
  status: VocabBookStatus;
  reviewCount: number;
  createdAt: number;
  updatedAt: number;
}

/** 生词本变更事件，供侧边栏徽标和页面刷新 */
export const VOCAB_BOOK_CHANGED_EVENT = "vocab-book-changed";

const WORD_RE = /^[A-Za-z][A-Za-z'’-]*$/;

function emitChanged(): void {
  window.dispatchEvent(new CustomEvent(VOCAB_BOOK_CHANGED_EVENT));
}

export async function listVocabBook(): Promise<VocabBookEntry[]> {
  return invoke<VocabBookEntry[]>("vocab_book_list");
}

export async function removeVocabBookEntry(lemma: string): Promise<void> {
  await invoke("vocab_book_remove", { lemma });
  emitChanged();
}

export async function setVocabBookStatus(lemma: string, status: VocabBookStatus): Promise<void> {
  await invoke("vocab_book_set_status", { lemma, status });
  emitChanged();
}

export async function reviewVocabBookEntry(lemma: string): Promise<void> {
  await invoke("vocab_book_review", { lemma });
  emitChanged();
}

/**
 * 选中文本尝试自动加入生词本；仅接受单个英文单词。
 * 返回新加入的词条（已存在或非单词时返回 null）。
 */
export async function addSelectionToVocabBook(
  selectedText: string,
  contextSentence?: string | null,
  bookId?: string,
): Promise<{ lemma: string; word: string } | null> {
  const word = selectedText.trim();
  if (!WORD_RE.test(word)) return null;

  await ensureVocabData();
  const lemma = lemmatize(word);
  if (!lemma) return null;

  let gloss: string | null = null;
  try {
    const glosses = await getWordGlosses([lemma]);
    gloss = glosses[0]?.gloss ?? null;
  } catch {
    // 无释义时留空，页面显示占位
  }

  const wordLevel = getWordLevel(word);
  const level = wordLevel >= OFF_LIST_LEVEL ? null : wordLevel;

  const added = await invoke<boolean>("vocab_book_add", {
    entry: {
      lemma,
      word,
      gloss,
      level,
      contextSentence: contextSentence?.trim() ? contextSentence.trim().slice(0, 240) : null,
      bookId: bookId ?? null,
    },
  });

  if (added) {
    emitChanged();
    return { lemma, word };
  }
  return null;
}
