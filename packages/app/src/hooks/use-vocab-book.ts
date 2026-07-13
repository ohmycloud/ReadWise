import { VOCAB_BOOK_CHANGED_EVENT, type VocabBookEntry, listVocabBook } from "@/services/vocab-book-service";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";

/** 生词本词条列表；监听变更事件自动刷新 */
export function useVocabBook() {
  const queryClient = useQueryClient();
  const query = useQuery<VocabBookEntry[]>({
    queryKey: ["vocab-book"],
    queryFn: listVocabBook,
    staleTime: 30_000,
  });

  useEffect(() => {
    const handleChanged = () => {
      queryClient.invalidateQueries({ queryKey: ["vocab-book"] });
    };
    window.addEventListener(VOCAB_BOOK_CHANGED_EVENT, handleChanged);
    return () => {
      window.removeEventListener(VOCAB_BOOK_CHANGED_EVENT, handleChanged);
    };
  }, [queryClient]);

  return query;
}
