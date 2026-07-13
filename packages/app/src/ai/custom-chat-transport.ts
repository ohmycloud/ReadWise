import { buildReadingPrompt } from "@/constants/prompt";
import type { ChatContext } from "@/hooks/use-chat-state";
import { useLlamaStore } from "@/store/llama-store";
import { useProviderStore } from "@/store/provider-store";
import { useI18nStore } from "@/store/i18n-store";
import type { UIMessage } from "@ai-sdk/react";
import {
  type ChatRequestOptions,
  type ChatTransport,
  type LanguageModel,
  type PrepareSendMessagesRequest,
  type UIMessageChunk,
  convertToModelMessages,
  stepCountIs,
  streamText,
} from "ai";
import {
  createRagContextTool,
  createRagSearchTool,
  createRagTocTool,
  getBooksTool,
  getReadingStatsTool,
  getSkillsTool,
  mindmapTool,
  notesTool,
} from "./tools";
import { processQuoteMessages, selectValidMessages } from "./utils";
import { createDsmlFilter } from "./utils/dsml-filter";

/**
 * Extracts the user question text from a UIMessage (concatenating all text parts).
 * Used to detect quick actions (e.g. selection translate/explain) so we can avoid sending tools.
 */
function getUserQuestionText(message: UIMessage | undefined): string {
  if (!message || message.role !== "user") return "";
  const parts = Array.isArray((message as any).parts) ? (message as any).parts : [];
  return parts
    .filter((p: any) => p?.type === "text" && typeof p.text === "string")
    .map((p: any) => p.text)
    .join("")
    .trim();
}

/**
 * Returns true when the user message looks like a "selection quick action" (translate/explain),
 * which should never require function-calling tools.
 */
function isSelectionTranslateOrExplain(message: UIMessage | undefined): boolean {
  if (!message || message.role !== "user") return false;
  const q = getUserQuestionText(message);
  if (!q) return false;

  // Selection-based quick actions do not need any tools; sending tools to some local models will error.
  return (
    q.includes("请将引用内容翻译成") ||
    q.includes("逐句翻译") ||
    q === "请解释这段文字" ||
    q === "这段内容有什么含义？" ||
    (q.includes("翻译") && q.includes("译文"))
  );
}

function hasQuickActionQuote(message: UIMessage | undefined): boolean {
  if (!message || message.role !== "user") return false;
  const parts = Array.isArray((message as any).parts) ? (message as any).parts : [];
  return parts.some((p: any) => p?.type === "quote" && p?.source === "引用");
}

/**
 * Best-effort detection for Ollama-local OpenAI-compatible endpoints.
 * These endpoints frequently reject tool-calling on some models, so we downgrade gracefully.
 */
function isLikelyOllamaBaseUrl(baseUrl?: string): boolean {
  if (!baseUrl) return false;
  try {
    const u = new URL(baseUrl);
    return (
      u.hostname === "localhost" ||
      u.hostname === "127.0.0.1" ||
      // Common Ollama default port
      u.port === "11434"
    );
  } catch {
    return false;
  }
}

/**
 * For Ollama local endpoints, default to disabling tools to avoid hard failures
 * like "does not support tools" (users can still chat/translate normally).
 */
function shouldDisableToolsForCurrentModel(): boolean {
  const state = useProviderStore.getState();
  const selected = state.selectedModel;
  if (!selected) return false;
  const provider = state.modelProviders.find((p) => p.provider === selected.providerId);
  // Only apply this downgrade for known-problematic models on Ollama's OpenAI-compatible endpoint.
  // Some Ollama models support tools well (e.g. gpt-oss), so we must not disable tools globally.
  if (!isLikelyOllamaBaseUrl(provider?.baseUrl)) return false;
  const modelId = (selected.modelId || "").toLowerCase();
  return modelId.includes("deepseek") || modelId.includes("r1");
}

export class CustomChatTransport implements ChatTransport<UIMessage> {
  private model: LanguageModel;
  private prepareSendMessagesRequest?: PrepareSendMessagesRequest<UIMessage>;

  constructor(
    model: LanguageModel,
    options?: {
      prepareSendMessagesRequest?: PrepareSendMessagesRequest<UIMessage>;
    },
  ) {
    this.model = model;
    this.prepareSendMessagesRequest = options?.prepareSendMessagesRequest;
  }

  updateModel(model: LanguageModel) {
    this.model = model;
  }

  async sendMessages(
    options: {
      chatId: string;
      messages: UIMessage[];
      abortSignal: AbortSignal | undefined;
    } & {
      trigger: "submit-message" | "regenerate-message";
      messageId: string | undefined;
    } & ChatRequestOptions,
  ): Promise<ReadableStream<UIMessageChunk>> {
    // 模型为字符串说明未能创建模型实例（未配置或未激活），直接报错，避免 AI SDK 走 Vercel 网关导致无响应
    if (typeof this.model === "string") {
      throw new Error("尚未配置可用的 AI 模型：请在设置中激活模型提供商、添加模型并填写 API Key");
    }
    console.log("[ai] 使用模型:", this.model.provider, this.model.modelId);

    let requestBody = options.body;

    if (this.prepareSendMessagesRequest) {
      const prepared = await this.prepareSendMessagesRequest({
        id: options.chatId,
        messages: options.messages,
        requestMetadata: options.metadata,
        body: options.body as Record<string, any> | undefined,
        credentials: undefined,
        headers: options.headers,
        api: "",
        trigger: options.trigger,
        messageId: options.messageId,
      });

      requestBody = prepared.body;
    }

    const chatContext = (requestBody as any)?.chatContext as ChatContext | undefined;
    const activeBookId = chatContext?.activeBookId;

    const rawLastUserMessage = [...(options.messages || [])].reverse().find((m) => m?.role === "user") as
      | UIMessage
      | undefined;

    const processedMessages = processQuoteMessages(options.messages);
    const selectedMessages = selectValidMessages(processedMessages, 8);
    const lastUserMessage = [...selectedMessages].reverse().find((m) => m?.role === "user");
    const disableToolsForThisRequest =
      isSelectionTranslateOrExplain(rawLastUserMessage) ||
      isSelectionTranslateOrExplain(lastUserMessage) ||
      hasQuickActionQuote(rawLastUserMessage) ||
      hasQuickActionQuote(lastUserMessage) ||
      // For Ollama local endpoints, default to disabling tools to avoid hard failures on models without tools support.
      shouldDisableToolsForCurrentModel();

    const hasVectorCapability = useLlamaStore.getState().hasVectorCapability();

    const activeTools = disableToolsForThisRequest
      ? undefined
      : (() => {
          const tools: any = {
            notes: notesTool,
            getBooks: getBooksTool,
            getReadingStats: getReadingStatsTool,
            getSkills: getSkillsTool,
            mindmap: mindmapTool,
          };

          if (hasVectorCapability && activeBookId) {
            tools.ragSearch = createRagSearchTool(activeBookId);
            tools.ragToc = createRagTocTool(activeBookId);
            tools.ragContext = createRagContextTool(activeBookId);
          }

          return tools;
        })();
    const convertedMessages = convertToModelMessages(selectedMessages, {
      tools: activeTools,
      ignoreIncompleteToolCalls: true,
    });

    console.log("[ai] 开始构建 system prompt");
    // buildReadingPrompt 内部依赖多个 Tauri invoke，任何一个挂起都会卡死整个请求，这里加超时兜底
    const systemPrompt = await Promise.race([
      buildReadingPrompt(chatContext, useI18nStore.getState().getResolvedLocale()),
      new Promise<string>((resolve) =>
        setTimeout(() => {
          console.warn("[ai] system prompt 构建超时（5s），使用空提示词继续");
          resolve("");
        }, 5000),
      ),
    ]);
    console.log("[ai] system prompt 就绪，开始请求模型");

    const result = streamText({
      model: this.model,
      messages: convertedMessages,
      abortSignal: options.abortSignal,
      ...(activeTools ? { toolChoice: "auto" as const, tools: activeTools } : {}),
      stopWhen: stepCountIs(20),
      system: systemPrompt,
    });

    const stream = result.toUIMessageStream({
      onError: (error) => {
        console.error("[ai] 流式请求出错:", error);
        if (error == null) {
          return "Unknown error";
        }
        if (typeof error === "string") {
          return error;
        }
        if (error instanceof Error) {
          if (/does not support tools/i.test(error.message)) {
            return "当前模型/接口不支持 tools（函数调用）。已自动禁用 tools 以保证可用；如需在聊天中使用工具，请升级 Ollama 并重新拉取支持 tools 的模型，或更换支持 tools 的模型。";
          }
          return error.message;
        }
        return JSON.stringify(error);
      },
      messageMetadata: ({ part }) => {
        if (part.type === "finish") {
          return {
            totalUsage: part.totalUsage,
          };
        }
      },
    });

    const textFilter = createDsmlFilter();
    const reasoningFilter = createDsmlFilter();
    let loggedFirstChunk = false;

    // 首包超时：模型迟迟不吐数据时（如服务端排队、代理拦截流式响应）报明确错误，避免界面无限 Thinking
    const FIRST_CHUNK_TIMEOUT_MS = 45_000;
    let gotData = false;
    let firstChunkTimer: ReturnType<typeof setTimeout> | undefined;

    return stream.pipeThrough(
      new TransformStream<UIMessageChunk, UIMessageChunk>({
        start(controller) {
          firstChunkTimer = setTimeout(() => {
            if (!gotData) {
              console.error("[ai] 首包超时：45 秒未收到模型数据");
              controller.error(
                new Error("模型 45 秒未返回任何数据。可能原因：模型服务繁忙排队、模型 ID 不存在、或代理拦截了流式响应。请稍后重试或在设置中更换模型。"),
              );
            }
          }, FIRST_CHUNK_TIMEOUT_MS);
        },
        flush() {
          if (firstChunkTimer) clearTimeout(firstChunkTimer);
        },
        transform(chunk, controller) {
          if (!loggedFirstChunk) {
            loggedFirstChunk = true;
            console.log("[ai] 收到首个流式分块:", chunk.type);
          }
          // "start"/"start-step" 是本地立即生成的分块，不代表模型已响应
          if (!gotData && chunk.type !== "start" && chunk.type !== "start-step") {
            gotData = true;
            if (firstChunkTimer) clearTimeout(firstChunkTimer);
            console.log("[ai] 模型开始返回数据:", chunk.type);
          }
          if (chunk.type === "text-delta") {
            const delta = textFilter.filter(chunk.delta);
            if (delta) {
              controller.enqueue({ ...chunk, delta });
            }
            return;
          }
          if (chunk.type === "text-end") {
            const flushed = textFilter.flush();
            if (flushed) {
              controller.enqueue({
                type: "text-delta",
                delta: flushed,
                id: chunk.id,
                providerMetadata: chunk.providerMetadata,
              });
            }
            controller.enqueue(chunk);
            return;
          }
          if (chunk.type === "reasoning-delta") {
            const delta = reasoningFilter.filter(chunk.delta);
            if (delta) {
              controller.enqueue({ ...chunk, delta });
            }
            return;
          }
          if (chunk.type === "reasoning-end") {
            const flushed = reasoningFilter.flush();
            if (flushed) {
              controller.enqueue({
                type: "reasoning-delta",
                delta: flushed,
                id: chunk.id,
                providerMetadata: chunk.providerMetadata,
              });
            }
            controller.enqueue(chunk);
            return;
          }
          controller.enqueue(chunk);
        },
      }),
    );
  }

  async reconnectToStream(
    _options: {
      chatId: string;
    } & ChatRequestOptions,
  ): Promise<ReadableStream<UIMessageChunk> | null> {
    return null;
  }
}
