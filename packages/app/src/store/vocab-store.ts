import { tauriStorageKey } from "@/constants/tauri-storage";
import { tauriStorage } from "@/lib/tauri-storage";
import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";

/** 0 = 未设置；1-4 = 词汇等级（高考/四级/六级/考研雅思） */
export type VocabLevel = 0 | 1 | 2 | 3 | 4;

export const MAX_VOCAB_LEVEL = 4;

interface VocabStore {
  level: VocabLevel;
  enabled: boolean;
  testedAt: number | null;
  hasHydrated: boolean;
  setHasHydrated: (hasHydrated: boolean) => void;
  setLevel: (level: VocabLevel, source: "test" | "manual") => void;
  setEnabled: (enabled: boolean) => void;
}

export const useVocabStore = create<VocabStore>()(
  persist(
    (set) => ({
      level: 0,
      enabled: true,
      testedAt: null,
      hasHydrated: false,
      setHasHydrated: (hasHydrated) => set({ hasHydrated }),
      setLevel: (level, source) =>
        set({ level, testedAt: source === "test" ? Date.now() : null }),
      setEnabled: (enabled) => set({ enabled }),
    }),
    {
      name: tauriStorageKey.vocab,
      storage: createJSONStorage(() => tauriStorage),
      partialize: (state) => ({
        level: state.level,
        enabled: state.enabled,
        testedAt: state.testedAt,
      }),
      onRehydrateStorage: () => (state) => {
        state?.setHasHydrated(true);
      },
    },
  ),
);
