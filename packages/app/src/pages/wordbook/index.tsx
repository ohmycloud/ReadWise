import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { useT } from "@/hooks/use-i18n";
import { useVocabBook } from "@/hooks/use-vocab-book";
import {
  type VocabBookEntry,
  removeVocabBookEntry,
  reviewVocabBookEntry,
  setVocabBookStatus,
} from "@/services/vocab-book-service";
import clsx from "clsx";
import { BookMarked, Search } from "lucide-react";
import { useMemo, useState } from "react";
import { toast } from "sonner";

type FilterTab = "all" | "learning" | "mastered";
type SortMode = "recent" | "az" | "level";

const LEVEL_LABELS: Record<number, string> = { 1: "高考", 2: "四级", 3: "六级", 4: "考研" };
const LEVEL_COLORS: Record<number, string> = {
  1: "bg-green-100 text-green-700 dark:bg-green-900/50 dark:text-green-300",
  2: "bg-lime-100 text-lime-700 dark:bg-lime-900/50 dark:text-lime-300",
  3: "bg-amber-100 text-amber-700 dark:bg-amber-900/50 dark:text-amber-300",
  4: "bg-orange-100 text-orange-700 dark:bg-orange-900/50 dark:text-orange-300",
};

function LevelBadge({ level }: { level: number | null }) {
  if (!level || !LEVEL_LABELS[level]) return null;
  return (
    <span className={clsx("rounded px-1.5 py-0.5 font-medium text-[10px]", LEVEL_COLORS[level])}>
      {LEVEL_LABELS[level]}
    </span>
  );
}

/** 例句中高亮命中的单词 */
function HighlightedSentence({ sentence, word }: { sentence: string; word: string }) {
  const parts = useMemo(() => {
    if (!word) return [sentence];
    const re = new RegExp(`(${word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\w*)`, "i");
    return sentence.split(re);
  }, [sentence, word]);
  return (
    <span>
      {parts.map((part, index) =>
        index % 2 === 1 ? (
          // biome-ignore lint/suspicious/noArrayIndexKey: 静态分段
          <span key={index} className="font-medium text-primary">
            {part}
          </span>
        ) : (
          part
        ),
      )}
    </span>
  );
}

export default function WordbookPage() {
  const t = useT();
  const { data: entries = [], isLoading } = useVocabBook();
  const [tab, setTab] = useState<FilterTab>("all");
  const [keyword, setKeyword] = useState("");
  const [sort, setSort] = useState<SortMode>("recent");
  const [selected, setSelected] = useState<VocabBookEntry | null>(null);

  const counts = useMemo(
    () => ({
      all: entries.length,
      learning: entries.filter((entry) => entry.status === "learning").length,
      mastered: entries.filter((entry) => entry.status === "mastered").length,
    }),
    [entries],
  );

  const visible = useMemo(() => {
    let list = entries;
    if (tab !== "all") {
      list = list.filter((entry) => entry.status === tab);
    }
    const trimmed = keyword.trim().toLowerCase();
    if (trimmed) {
      list = list.filter(
        (entry) => entry.word.toLowerCase().includes(trimmed) || (entry.gloss ?? "").includes(trimmed),
      );
    }
    const sorted = [...list];
    if (sort === "az") {
      sorted.sort((a, b) => a.word.localeCompare(b.word));
    } else if (sort === "level") {
      sorted.sort((a, b) => (a.level ?? 99) - (b.level ?? 99) || a.word.localeCompare(b.word));
    }
    return sorted;
  }, [entries, tab, keyword, sort]);

  const levelDistribution = useMemo(() => {
    const dist = new Map<number, number>();
    for (const entry of entries) {
      if (entry.level) dist.set(entry.level, (dist.get(entry.level) ?? 0) + 1);
    }
    return [...dist.entries()].sort((a, b) => a[0] - b[0]);
  }, [entries]);

  const handleReview = async (entry: VocabBookEntry) => {
    try {
      await reviewVocabBookEntry(entry.lemma);
      setSelected({ ...entry, reviewCount: entry.reviewCount + 1 });
    } catch (error) {
      console.error("复习记录失败:", error);
    }
  };

  const handleToggleMastered = async (entry: VocabBookEntry) => {
    const next = entry.status === "mastered" ? "learning" : "mastered";
    try {
      await setVocabBookStatus(entry.lemma, next);
      setSelected(null);
      toast.success(
        next === "mastered" ? t("vocab.book.mastered", "已标记为掌握") : t("vocab.book.relearn", "已恢复学习"),
      );
    } catch (error) {
      console.error("更新状态失败:", error);
    }
  };

  const handleRemove = async (entry: VocabBookEntry) => {
    try {
      await removeVocabBookEntry(entry.lemma);
      setSelected(null);
      toast.success(t("vocab.book.removed", "已从生词本移除"));
    } catch (error) {
      console.error("移除失败:", error);
    }
  };

  const tabs: Array<{ key: FilterTab; label: string }> = [
    { key: "all", label: t("vocab.book.tab.all", "全部") },
    { key: "mastered", label: t("vocab.book.tab.mastered", "已掌握") },
    { key: "learning", label: t("vocab.book.tab.learning", "学习中") },
  ];

  const sortModes: Array<{ key: SortMode; label: string }> = [
    { key: "recent", label: t("vocab.book.sort.recent", "最近") },
    { key: "az", label: "A-Z" },
    { key: "level", label: t("vocab.book.sort.level", "等级") },
  ];

  return (
    <div className="flex h-full flex-col overflow-hidden p-6">
      <div className="mb-4 flex items-center gap-3">
        <BookMarked className="size-8 text-primary" />
        <div>
          <h1 className="font-bold text-2xl text-neutral-900 dark:text-neutral-100">
            {t("vocab.book.title", "生词本")}
          </h1>
          <p className="text-neutral-600 text-sm dark:text-neutral-400">
            {t("vocab.book.subtitle", "阅读时双击或选中的单词会自动收藏到这里")}
          </p>
        </div>
      </div>

      <div className="mb-3 flex items-center gap-2">
        {tabs.map((item) => (
          <button
            key={item.key}
            type="button"
            onClick={() => setTab(item.key)}
            className={clsx(
              "rounded-md border px-2.5 py-1 text-sm transition",
              tab === item.key
                ? "border-primary/50 bg-muted/60 font-medium text-neutral-900 dark:text-neutral-100"
                : "border-transparent text-neutral-600 hover:bg-muted/40 dark:text-neutral-400",
            )}
          >
            <span className="mr-1 font-semibold">{counts[item.key]}</span>
            {item.label}
          </button>
        ))}
        <div className="ml-auto flex items-center gap-1">
          {sortModes.map((mode) => (
            <button
              key={mode.key}
              type="button"
              onClick={() => setSort(mode.key)}
              className={clsx(
                "rounded-md px-2 py-1 text-xs transition",
                sort === mode.key
                  ? "bg-muted font-medium text-neutral-900 dark:text-neutral-100"
                  : "text-neutral-500 hover:bg-muted/40 dark:text-neutral-400",
              )}
            >
              {mode.label}
            </button>
          ))}
        </div>
      </div>

      <div className="relative mb-3">
        <Search className="-translate-y-1/2 absolute top-1/2 left-2.5 size-4 text-neutral-400" />
        <Input
          value={keyword}
          onChange={(event) => setKeyword(event.target.value)}
          placeholder={t("vocab.book.search", "搜索单词...")}
          className="pl-8"
        />
      </div>

      {levelDistribution.length > 0 && (
        <div className="mb-4">
          <div className="flex h-1.5 overflow-hidden rounded-full bg-muted">
            {levelDistribution.map(([level, count]) => (
              <div
                key={level}
                className={clsx("h-full", LEVEL_COLORS[level]?.split(" ")[0] ?? "bg-neutral-300")}
                style={{ width: `${(count / entries.length) * 100}%` }}
              />
            ))}
          </div>
          <div className="mt-1 flex gap-3 text-neutral-500 text-xs dark:text-neutral-400">
            {levelDistribution.map(([level, count]) => (
              <span key={level}>
                {LEVEL_LABELS[level]}: {count}
              </span>
            ))}
          </div>
        </div>
      )}

      <div className="flex-1 space-y-1 overflow-y-auto">
        {isLoading && <div className="py-8 text-center text-neutral-400 text-sm">{t("common.loading", "加载中...")}</div>}
        {!isLoading && visible.length === 0 && (
          <div className="py-16 text-center text-neutral-400 text-sm">
            {entries.length === 0
              ? t("vocab.book.empty", "还没有生词，阅读时双击单词即可收藏")
              : t("vocab.book.noMatch", "没有匹配的单词")}
          </div>
        )}
        {visible.map((entry) => (
          <button
            key={entry.lemma}
            type="button"
            onClick={() => setSelected(entry)}
            className="block w-full rounded-lg px-3 py-2.5 text-left transition hover:bg-muted/50"
          >
            <div className="flex items-baseline gap-2">
              <span className="font-semibold text-lg text-neutral-900 dark:text-neutral-50">{entry.word}</span>
              <LevelBadge level={entry.level} />
              {entry.status === "mastered" && (
                <Badge variant="secondary" className="text-[10px]">
                  {t("vocab.book.tab.mastered", "已掌握")}
                </Badge>
              )}
            </div>
            <div className="text-neutral-700 text-sm dark:text-neutral-300">{entry.gloss || "—"}</div>
            {entry.contextSentence && (
              <div className="mt-0.5 line-clamp-2 text-neutral-400 text-xs leading-5 dark:text-neutral-500">
                <HighlightedSentence sentence={entry.contextSentence} word={entry.word} />
              </div>
            )}
          </button>
        ))}
      </div>

      <Dialog open={!!selected} onOpenChange={(open) => !open && setSelected(null)}>
        <DialogContent className="max-w-md">
          {selected && (
            <div className="space-y-4">
              <div className="flex items-center gap-2">
                <DialogTitle className="font-bold text-3xl text-neutral-900 dark:text-neutral-50">
                  {selected.word}
                </DialogTitle>
                <LevelBadge level={selected.level} />
              </div>
              <div className="text-lg text-neutral-800 dark:text-neutral-200">{selected.gloss || "—"}</div>
              <div className="flex gap-8 text-sm">
                <div>
                  <div className="font-semibold text-neutral-900 text-xl dark:text-neutral-100">
                    {selected.reviewCount}
                  </div>
                  <div className="text-neutral-500 text-xs">{t("vocab.book.reviewCount", "复习次数")}</div>
                </div>
                <div>
                  <div className="font-semibold text-neutral-900 text-xl dark:text-neutral-100">
                    {selected.status === "mastered"
                      ? t("vocab.book.tab.mastered", "已掌握")
                      : t("vocab.book.tab.learning", "学习中")}
                  </div>
                  <div className="text-neutral-500 text-xs">{t("vocab.book.status", "状态")}</div>
                </div>
              </div>
              {selected.contextSentence && (
                <div>
                  <div className="mb-1 text-neutral-500 text-xs">{t("vocab.book.context", "语境例句")}</div>
                  <p className="text-neutral-700 text-sm italic leading-6 dark:text-neutral-300">
                    <HighlightedSentence sentence={selected.contextSentence} word={selected.word} />
                  </p>
                </div>
              )}
              <div className="flex gap-2 pt-2">
                <Button className="flex-1" onClick={() => handleReview(selected)}>
                  {t("vocab.book.review", "复习")} +1
                </Button>
                <Button variant="outline" className="flex-1" onClick={() => handleToggleMastered(selected)}>
                  {selected.status === "mastered"
                    ? t("vocab.book.relearnBtn", "恢复学习")
                    : t("vocab.book.masterBtn", "标为掌握")}
                </Button>
                <Button variant="destructive" className="flex-1" onClick={() => handleRemove(selected)}>
                  {t("vocab.book.remove", "移除")}
                </Button>
              </div>
            </div>
          )}
        </DialogContent>
      </Dialog>
    </div>
  );
}
