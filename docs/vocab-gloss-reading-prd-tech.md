# 分级注音阅读 PRD 与技术方案

> 状态：定稿（2026-07-13）
> 前置：登录/注册及简单模式已移除，AI 功能全部走读者本地配置的模型。

## 1. 背景与目标

划词翻译是"按需查询"式交互：读者遇到生词需要选中、等待、关闭弹窗，打断阅读心流。
本功能将翻译成本前置：一次词汇水平测定 + 每本书一次后台预翻译，阅读时生词以 ruby
注音形式静默展示中文释义，零等待、零弹窗。划词翻译保留，作为整句精读工具与注音互补。

## 2. 产品需求

### 2.1 词汇水平测定（侧边栏新增「词汇水平」/vocab 页面）

- 分级采用国内考试体系，共 4 档 + 关闭：

  | 等级 | 对标 | 词汇量约 |
  |---|---|---|
  | 1 级 | 初中/高考核心 | 3500 |
  | 2 级 | 大学四级 | 4500 |
  | 3 级 | 大学六级 | 5500 |
  | 4 级 | 考研/雅思 | 8000+ |
  | 关闭 | 不显示注音 | — |

- 测试：每级抽样 5 词共 15-20 词，从低到高逐词自报「认识 / 不认识」；
  某级认识率 ≥ 60% 视为通过，读者等级 = 最高通过级。
- 可跳过测试直接自选等级；可随时重测或手动改等级。

### 2.2 生词判定

- 生词 = 词表等级高于读者等级的词，且不在个人已认识词表（known_words）中。
- 词表外的词（专业词等）视为高于 4 级，对所有读者注音；
  专有名词（首字母大写且非句首）跳过。

### 2.3 按书预翻译（一次性、后台）

- 触发：首次打开英文 EPUB（books.language 判断），后台队列执行，不阻塞阅读。
- 流程：提取全文 → 分词 + 词形还原 → 判定生词并记录每词首现例句 →
  带例句批量调用读者配置的翻译模型 → 释义按书存储。
- 完成后注音自动生效，期间有进度提示。

### 2.4 阅读渲染与交互

- 生词每次出现都注音：`<ruby>word<rt>释义</rt></ruby>`，rt 为小号灰字。
- 点击注音弹出双按钮气泡：
  - **已认识**：写入 known_words，全书立即移除该词注音（个人生词本随阅读递减）；
  - **查详情**：将该词及所在句送入现有划词翻译面板精查（兼作释义纠错出口）。
- 首期仅支持 EPUB；PDF 后续评估。

## 3. 翻译质量保障

孤立单词翻译对多义词不可靠（bank=银行/河岸），因此：

1. **带例句上下文**：每个生词附书中首现句发给模型，要求给出该语境下的释义；
2. **提示词约束**：附书名/作者做领域提示；单义项、2-6 个汉字、禁止拼音/多义罗列；
3. **结构化校验**：JSON 输出，低 temperature；程序校验缺词/超长，自动补翻，
   整批失败重试 2 次；
4. **兜底交互**：注音不准时「查详情」直达划词翻译。

释义因语境而异，故按书存储（book_glosses）；全局 word_glosses 仅作无例句时的
兜底缓存与跨书预填充参考。

## 4. 技术方案

### 4.1 可复用的现有基础

| 需求 | 现有基础 |
|---|---|
| 数据库 | Rust 端 SQLite（sqlx），core/schema.sql 集中建表，core/ 按领域分模块，前端 invoke 调用 |
| 全文提取 | indexEpub 向量化管线已解析 EPUB 文本，新增 extract_book_words 命令复用 |
| 后台任务 | vectorization-queue 的 AsyncQueue + book_status.metadata 进度模式 |
| 渲染注入点 | foliate view 每章节触发 load 事件（handleLoad 拿到章节 iframe document） |
| AI 调用 | provider-store 的 selectedTranslateModel，现有 AI SDK 链路 |
| 入口 | sidebar.tsx 路由数组加 /vocab |

### 4.2 数据模型

```sql
-- 全局释义兜底缓存
CREATE TABLE word_glosses (
  lemma TEXT PRIMARY KEY,
  gloss TEXT NOT NULL,
  level INTEGER,               -- 词表等级，词表外为 NULL
  created_at INTEGER
);

-- 每本书扫描出的生词（含首现例句）
CREATE TABLE book_words (
  book_id TEXT NOT NULL,
  lemma TEXT NOT NULL,
  context_sentence TEXT,
  PRIMARY KEY (book_id, lemma),
  FOREIGN KEY (book_id) REFERENCES books(id) ON DELETE CASCADE
);

-- 按书存储的语境释义
CREATE TABLE book_glosses (
  book_id TEXT NOT NULL,
  lemma TEXT NOT NULL,
  gloss TEXT NOT NULL,
  created_at INTEGER,
  PRIMARY KEY (book_id, lemma),
  FOREIGN KEY (book_id) REFERENCES books(id) ON DELETE CASCADE
);

-- 读者已认识的词
CREATE TABLE known_words (
  lemma TEXT PRIMARY KEY,
  source TEXT,                 -- 'marked' | 'test'
  created_at INTEGER
);
```

前端 vocab-store（zustand + tauri-storage 持久化）：
`{ level: 0-4, enabled: boolean, testedAt }`，level=0 为未设置。

初始化进度存 book_status.metadata.glossInit：
`{ status: 'processing'|'success'|'failed', total, done, startedAt, finishedAt }`。

### 4.3 静态资产

- 分级词表：高考 3500 / 四级 / 六级 / 考研雅思，合并为 word → level 的 JSON
  （约 1 万词条），来源为开源词表项目；
- 词形还原表：开源 lemmatization list（ran→run，约 3-4 万映射对），JSON 懒加载。

### 4.4 翻译批处理

- 50 词/批，请求体 `[{ word, sentence }]` + 书名/作者；
- 响应 JSON `{ word: gloss }`，校验后写 book_glosses（同时回填 word_glosses 空缺）。

### 4.5 Ruby 注入

- 打开书时查询该书生词释义构建内存 Map（lemma → gloss）；
- 章节 load 时 TreeWalker 遍历文本节点，单词边界匹配 → 词形还原 → 命中则包裹
  ruby 标签；跳过代码块、已注音节点、专有名词；单章注入目标 < 50ms；
- CSS 走 style-manager 注入：rt 约 0.5em、灰色、user-select: none
  （不污染划词取词）、微调 line-height；
- 点击事件委托在章节 doc 上，stopPropagation 避免触发划词弹窗；
- 标记已认识后派发事件，当前已渲染章节即时解除该词包裹。

## 5. 改动清单

**Rust（src-tauri/src/core/）**
- 新增 vocab/ 模块：4 张表 + 命令（get/save glosses、book words、known words）
- 新增 extract_book_words 命令（复用 EPUB 解析）

**前端新增（packages/app/src/）**
- pages/vocab/：测级页（测试流程 + 直选等级 + 重测）
- store/vocab-store.ts
- services/vocab-service.ts（invoke 封装 + 分词/词形还原/判级）
- services/gloss-queue.ts（后台扫描翻译队列）
- pages/reader/hooks/use-ruby-annotator.ts（注入 + 点击气泡）
- assets：分级词表 JSON、词形还原表 JSON

**前端修改**
- components/sidebar.tsx：加「词汇水平」入口
- pages/reader/hooks/use-foliate-viewer/foliate-viewer-manager.ts：handleLoad 挂注入
- pages/reader/hooks/use-foliate-viewer/style-manager.ts：ruby 样式
- 设置：注音总开关

## 6. 里程碑

1. **M1**：词表/还原表资产 + vocab-store + 侧边栏入口 + 测级页
2. **M2**：Rust vocab 模块（建表 + 命令）+ extract_book_words
3. **M3**：gloss-queue 扫描 + 带例句批量翻译 + 进度提示
4. **M4**：ruby 注入 + 点击气泡（已认识 / 查详情）+ 设置开关

## 7. 风险与对策

- **排版撑高行距**：控制 rt 字号并微调 line-height，foliate 自动重排分页；
- **多义词注错**：例句上下文 + 领域提示 + 查详情纠错出口；
- **词表版权**：仅使用开源词表项目；
- **性能**：注入仅处理正文文本节点；释义 Map 常驻内存（每本书几百词，可忽略）。
