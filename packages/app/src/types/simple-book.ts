export interface SimpleBook {
  id: string;
  title: string;
  author: string;
  format: BookFormat;
  filePath: string;
  coverPath?: string;

  fileSize: number;
  language: string;

  tags?: string[];

  createdAt: number;
  updatedAt: number;
}

export interface BookUploadData {
  id: string;
  title: string;
  author: string;
  format: BookFormat;
  fileSize: number;
  language: string;
  tempFilePath: string;
  coverTempFilePath?: string;
  metadata: any;
}

export interface BookQueryOptions {
  limit?: number;
  offset?: number;
  searchQuery?: string;
  tags?: string[];
  sortBy?: "title" | "author" | "createdAt" | "updatedAt";
  sortOrder?: "asc" | "desc";
}

export interface BookUpdateData {
  title?: string;
  author?: string;
  tags?: string[];
}

export interface BookStatus {
  bookId: string;
  status: "unread" | "reading" | "completed";
  progressCurrent: number;
  progressTotal: number;
  location: string;
  lastReadAt?: number;
  startedAt?: number;
  completedAt?: number;
  metadata?: {
    vectorization?: BookVectorizationMeta;
    glossInit?: BookGlossInitMeta;
    [k: string]: any;
  };
  createdAt: number;
  updatedAt: number;
}

export interface BookStatusUpdateData {
  status?: "unread" | "reading" | "completed";
  progressCurrent?: number;
  progressTotal?: number;
  location?: string;
  lastReadAt?: number;
  startedAt?: number;
  completedAt?: number;
  metadata?: {
    vectorization?: BookVectorizationMeta;
    [k: string]: any;
  };
}

export interface BookWithStatus extends SimpleBook {
  status?: BookStatus;
}

export interface BookWithUrls extends SimpleBook {
  fileUrl: string;
  coverUrl?: string;
}

export interface BookWithStatusAndUrls extends BookWithStatus {
  fileUrl: string;
  coverUrl?: string;
}

export type BookFormat = "EPUB" | "PDF" | "MOBI" | "CBZ" | "FB2" | "FBZ" | "TXT";

// ---- Vectorization metadata (stored under book_status.metadata.vectorization) ----
export type VectorizationStatus = "idle" | "processing" | "success" | "failed";

export interface BookVectorizationMeta {
  status: VectorizationStatus;
  model: string;
  dimension: number;
  chunkCount: number;
  version: number;
  startedAt?: number;
  finishedAt?: number;
  updatedAt: number;
}

// ---- 生词注音初始化元数据（存于 book_status.metadata.glossInit） ----
export type GlossInitStatus = "idle" | "processing" | "success" | "failed";

export interface BookGlossInitMeta {
  status: GlossInitStatus;
  /** 扫描管线版本，升级后旧结果作废重扫 */
  version?: number;
  /** 扫描时的读者词汇等级，等级变化后需重新初始化 */
  level: number;
  total: number;
  done: number;
  /** 重试后仍翻译失败的词数 */
  failedCount: number;
  startedAt?: number;
  finishedAt?: number;
  updatedAt: number;
}
