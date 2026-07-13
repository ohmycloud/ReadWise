import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { useT } from "@/hooks/use-i18n";
import {
  ensureVocabData,
  evaluateTestResult,
  sampleTestWords,
  type TestWord,
} from "@/services/vocab-service";
import { type VocabLevel, useVocabStore } from "@/store/vocab-store";
import clsx from "clsx";
import { GraduationCap } from "lucide-react";
import { useCallback, useMemo, useState } from "react";
import { toast } from "sonner";

const WORDS_PER_LEVEL = 5;
const PASS_RATIO = 0.6;

interface LevelOption {
  level: VocabLevel;
  title: string;
  desc: string;
}

type Phase = "idle" | "testing" | "done";

interface Answer {
  level: number;
  known: boolean;
}

export default function VocabPage() {
  const t = useT();
  const { level, enabled, testedAt, setLevel, setEnabled } = useVocabStore();
  const [phase, setPhase] = useState<Phase>("idle");
  const [words, setWords] = useState<TestWord[]>([]);
  const [current, setCurrent] = useState(0);
  const [answers, setAnswers] = useState<Answer[]>([]);
  const [result, setResult] = useState<VocabLevel>(0);
  const [loading, setLoading] = useState(false);

  const levelOptions: LevelOption[] = useMemo(
    () => [
      { level: 1, title: t("vocab.level1.title", "1 级 · 基础"), desc: t("vocab.level1.desc", "初中 / 高考核心词汇（约 3500 词）") },
      { level: 2, title: t("vocab.level2.title", "2 级 · 进阶"), desc: t("vocab.level2.desc", "大学英语四级词汇（约 4500 词）") },
      { level: 3, title: t("vocab.level3.title", "3 级 · 熟练"), desc: t("vocab.level3.desc", "大学英语六级词汇（约 5500 词）") },
      { level: 4, title: t("vocab.level4.title", "4 级 · 高阶"), desc: t("vocab.level4.desc", "考研 / 雅思 / 托福词汇（8000+ 词）") },
    ],
    [t],
  );

  const startTest = useCallback(async () => {
    setLoading(true);
    try {
      await ensureVocabData();
      const sampled = sampleTestWords(WORDS_PER_LEVEL);
      if (sampled.length === 0) {
        toast.error(t("vocab.test.loadFail", "词表加载失败"));
        return;
      }
      setWords(sampled);
      setCurrent(0);
      setAnswers([]);
      setPhase("testing");
    } finally {
      setLoading(false);
    }
  }, [t]);

  const finishTest = useCallback(
    (finalAnswers: Answer[]) => {
      const resolved = evaluateTestResult(finalAnswers);
      setResult(resolved);
      setPhase("done");
    },
    [],
  );

  const handleAnswer = useCallback(
    (known: boolean) => {
      const word = words[current];
      if (!word) return;
      const nextAnswers = [...answers, { level: word.level, known }];
      setAnswers(nextAnswers);

      // 当前等级全部答完且未通过时提前结束，不再考更高级的词
      const isLevelBoundary = current + 1 >= words.length || words[current + 1].level !== word.level;
      if (isLevelBoundary) {
        const group = nextAnswers.filter((answer) => answer.level === word.level);
        const knownCount = group.filter((answer) => answer.known).length;
        if (knownCount / group.length < PASS_RATIO) {
          finishTest(nextAnswers);
          return;
        }
      }

      if (current + 1 >= words.length) {
        finishTest(nextAnswers);
      } else {
        setCurrent(current + 1);
      }
    },
    [answers, current, finishTest, words],
  );

  const applyResult = useCallback(() => {
    // 结果为“1 级以下”时按 1 级应用（0 保留为未设置语义）
    setLevel(result === 0 ? 1 : result, "test");
    setPhase("idle");
    toast.success(t("vocab.test.applied", "词汇等级已更新"));
  }, [result, setLevel, t]);

  const pickLevel = useCallback(
    (picked: VocabLevel) => {
      setLevel(picked, "manual");
      toast.success(t("vocab.test.applied", "词汇等级已更新"));
    },
    [setLevel, t],
  );

  const currentWord = words[current];

  return (
    <div className="flex-1 space-y-6 overflow-y-auto p-6">
      <div className="flex items-center gap-3">
        <GraduationCap className="size-8 text-primary" />
        <div>
          <h1 className="font-bold text-2xl text-neutral-900 dark:text-neutral-100">
            {t("vocab.title", "词汇水平")}
          </h1>
          <p className="text-neutral-600 text-sm dark:text-neutral-400">
            {t("vocab.subtitle", "设定你的英语词汇等级，阅读英文书时将为生词自动显示中文注音")}
          </p>
        </div>
      </div>

      {phase === "idle" && (
        <div className="max-w-2xl space-y-6">
          <div className="flex items-center justify-between rounded-xl border bg-background p-4">
            <div>
              <div className="font-medium text-neutral-900 text-sm dark:text-neutral-100">
                {t("vocab.current", "当前等级")}
              </div>
              <div className="text-neutral-600 text-sm dark:text-neutral-400">
                {level === 0
                  ? t("vocab.current.unset", "未设置 — 完成测试或直接选择等级后生效")
                  : levelOptions.find((option) => option.level === level)?.title}
                {level > 0 && testedAt != null && (
                  <span className="ml-2 text-neutral-400 text-xs">
                    {t("vocab.current.byTest", "（测试判定）")}
                  </span>
                )}
              </div>
            </div>
            <div className="flex shrink-0 items-center gap-2 pl-4">
              <span className="whitespace-nowrap text-neutral-600 text-sm dark:text-neutral-400">
                {t("vocab.gloss.switch", "生词注音")}
              </span>
              <Switch checked={enabled} onCheckedChange={setEnabled} />
            </div>
          </div>

          <div className="rounded-xl border bg-background p-4">
            <div className="mb-1 font-medium text-neutral-900 text-sm dark:text-neutral-100">
              {t("vocab.test.title", "词汇量测试")}
            </div>
            <p className="mb-3 text-neutral-600 text-sm dark:text-neutral-400">
              {t("vocab.test.desc", "15-20 个单词，只需回答认识或不认识，约 1 分钟")}
            </p>
            <Button onClick={startTest} disabled={loading}>
              {level === 0 ? t("vocab.test.start", "开始测试") : t("vocab.test.restart", "重新测试")}
            </Button>
          </div>

          <div className="rounded-xl border bg-background p-4">
            <div className="mb-3 font-medium text-neutral-900 text-sm dark:text-neutral-100">
              {t("vocab.pick.title", "或直接选择等级")}
            </div>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              {levelOptions.map((option) => (
                <button
                  key={option.level}
                  type="button"
                  onClick={() => pickLevel(option.level)}
                  className={clsx(
                    "flex flex-col items-start gap-0.5 rounded-lg border p-3 text-left transition hover:border-primary/50 hover:bg-muted/40",
                    level === option.level ? "border-primary bg-muted/40" : "border-neutral-200 dark:border-neutral-700",
                  )}
                >
                  <span className="font-medium text-neutral-900 text-sm dark:text-neutral-100">{option.title}</span>
                  <span className="text-neutral-600 text-xs dark:text-neutral-400">{option.desc}</span>
                </button>
              ))}
            </div>
          </div>
        </div>
      )}

      {phase === "testing" && currentWord && (
        <div className="mx-auto max-w-md space-y-8 pt-8">
          <div className="text-center text-neutral-500 text-sm dark:text-neutral-400">
            {current + 1} / {words.length}
          </div>
          <div className="select-none text-center font-semibold text-5xl text-neutral-900 dark:text-neutral-50">
            {currentWord.word}
          </div>
          <p className="text-center text-neutral-500 text-sm dark:text-neutral-400">
            {t("vocab.test.hint", "认识 = 看到单词能想起它的意思")}
          </p>
          <div className="flex justify-center gap-4">
            <Button variant="outline" size="lg" onClick={() => handleAnswer(false)}>
              {t("vocab.test.unknown", "不认识")}
            </Button>
            <Button size="lg" onClick={() => handleAnswer(true)}>
              {t("vocab.test.known", "认识")}
            </Button>
          </div>
          <div className="text-center">
            <Button variant="ghost" size="sm" onClick={() => setPhase("idle")}>
              {t("vocab.test.quit", "退出测试")}
            </Button>
          </div>
        </div>
      )}

      {phase === "done" && (
        <div className="mx-auto max-w-md space-y-6 pt-8 text-center">
          <div className="text-neutral-600 text-sm dark:text-neutral-400">
            {t("vocab.result.title", "测试结果")}
          </div>
          <div className="font-bold text-4xl text-neutral-900 dark:text-neutral-50">
            {result === 0
              ? t("vocab.result.level0", "1 级以下")
              : levelOptions.find((option) => option.level === result)?.title}
          </div>
          <p className="text-neutral-600 text-sm dark:text-neutral-400">
            {result === 0
              ? t("vocab.result.desc0", "建议按 1 级设置，为更多单词显示注音")
              : t("vocab.result.desc", "高于该等级的单词将在阅读时显示中文注音")}
          </p>
          <div className="flex justify-center gap-3">
            <Button variant="outline" onClick={startTest}>
              {t("vocab.test.restart", "重新测试")}
            </Button>
            <Button onClick={applyResult}>{t("vocab.result.apply", "应用该等级")}</Button>
          </div>
        </div>
      )}
    </div>
  );
}
