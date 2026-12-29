//! Built-in bilingual sample chapter demonstrating headings, mixed CJK/English,
//! blockquotes, lists, code, and interactive ruby vocabulary glosses.

use readwise_core::books::epub_meta::{ChapterInfo, TocEntry};
use readwise_core::vocab::annotate::RUBY_SEP;
use std::collections::HashMap;

pub fn build_sample_chapters() -> (Vec<ChapterInfo>, Vec<TocEntry>) {
    let ruby_demo = format!(
        "<p>The <ruby>lighthouse{s}灯塔</ruby> keeper was a <ruby>taciturn{s}沉默寡言的</ruby> man with a \
         <ruby>weather-beaten{s}饱经风霜的</ruby> face. He had grown used to <ruby>solitude{s}孤独</ruby>, \
         to the <ruby>murmur{s}低语</ruby> of waves against the rocks. At <ruby>dusk{s}黄昏</ruby> the lamp \
         <ruby>gleamed{s}闪烁</ruby> across the water, and a strange <ruby>melancholy{s}忧郁</ruby> settled \
         over him, <ruby>tempered{s}调和</ruby> only by the <ruby>resilience{s}韧性</ruby> he had earned \
         from years of keeping <ruby>vigil{s}守夜</ruby> alone.</p>",
        s = RUBY_SEP
    );

    let ch0 = format!(
        r#"<h1>第一章 山月大记 · Sample Chapter</h1>
<p>点击任意带有中文注音的英文生词，即可弹出离线词卡、听取美音/英音朗读、加入生词本或原地「标为已认识」（正文绝不闪烁重排）。拖选正文即可高亮、做笔记或向 AI 追问。</p>
<h2>一 · Ruby Vocabulary Glossing</h2>
{ruby_demo}
<blockquote>不敢发露的珍珠般的自尊心，与不肯藏拙的怯懦的羞耻心——这两者在我心中，都化作了猛虎。</blockquote>
<p>This paragraph mixes <b>bold English</b>, <i>italic phrases</i>, and inline <code>readwise::reader</code> code with 中文标点、引号“如此”，以及数字 1234 —— 用于验证中英混排的呼吸感与配色层次。</p>
<h2>二 · Structured Blocks</h2>
<p>• 支持 EPUB 与 PDF 双格式解析与目录跳转</p>
<p>• 内置 FSRS-5 间隔重复复习与 12 套中国传统色主题</p>
<p>• 支持 OpenAI 兼容流式 AI 对话与本地 llama.cpp 模型</p>
<pre><code>fn review_interval(stability_days: f64) -> String {{
    format!("Next review in {{:.0}} days", stability_days.round())
}}</code></pre>"#
    );

    let ch1 = format!(
        r##"<h1>第二章 观海 · By the Sea</h1>
<p>Long after the <ruby>storm{s}风暴</ruby> subsided, the <ruby>horizon{s}地平线</ruby> retained a <ruby>luminous{s}微光的</ruby> amber ribbon.<a href="#fn1">[1]</a> Every book you read leaves a quiet <ruby>imprint{s}印记</ruby> that resurfaces when you least expect it.</p>
<p>月光如水，虎影徘徊。他想起自己曾经的诗篇，那些未能传世的句子，如今只能在旷野的风里独自吟诵。Grammar and rhythm survive even when the poet does not. See Table 1 for the reading cadence comparison.</p>
<table>
  <tr><th>Mode</th><th>Retention</th><th>Speed</th></tr>
  <tr><td>Skim</td><td>48%</td><td>320</td></tr>
  <tr><td>Deep Focus</td><td>86%</td><td>210</td></tr>
  <tr><td>FSRS Review</td><td>94%</td><td>265</td></tr>
</table>
<blockquote>Reading is a conversation across centuries—made quieter and deeper when every unfamiliar word meets you halfway.</blockquote>
<p id="fn1">[1] 脚注示例：点击文内脚注链接时，ReadWise 会在当前页边弹出浮窗预览，无需跳离正在阅读的段落。</p>"##,
        s = RUBY_SEP
    );

    let chapters = vec![
        ChapterInfo {
            title: "第一章 山月大记 · Sample Chapter".into(),
            html: ch0,
            source_path: "sample-1.xhtml".into(),
            figure_targets: HashMap::new(),
        },
        ChapterInfo {
            title: "第二章 观海 · By the Sea".into(),
            html: ch1,
            source_path: "sample-2.xhtml".into(),
            figure_targets: HashMap::new(),
        },
    ];
    let toc = vec![
        TocEntry {
            title: "第一章 山月大记 · Sample Chapter".into(),
            level: 0,
            chapter: 0,
            fragment: None,
        },
        TocEntry {
            title: "第二章 观海 · By the Sea".into(),
            level: 0,
            chapter: 1,
            fragment: None,
        },
    ];
    (chapters, toc)
}
