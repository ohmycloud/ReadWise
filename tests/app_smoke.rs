//! End-to-end headless NSH UI integration test exercising every primary ReadWise page,
//! sample chapter reader, ruby word card, in-place "Mark as Known", theme switching,
//! and bilingual Chinese/English live switching in an isolated temporary DB directory.

use std::time::Duration;

use nsh_core::prelude::{px, size};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};

#[test]
fn full_app_navigation_reader_word_card_themes_and_i18n() {
    let temp_dir = std::env::temp_dir().join(format!(
        "readwise-nsh-headless-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    ));
    std::fs::create_dir_all(&temp_dir).unwrap();
    // SAFETY: single test function inside its own integration test binary.
    unsafe {
        std::env::set_var("READWISE_DATA_DIR", &temp_dir);
    }

    let mut cfg = EngineConfig::new(windowed_root::<readwise::App>());
    cfg.viewport = size(px(1240.0), px(820.0));
    let mut app = Headless::start(cfg).expect("start headless ReadWise app");

    // 1. Wait for DB bootstrap & Library screen to render
    app.wait_for("导入书籍").expect("library screen loaded");
    app.wait_for("书架还是空的").expect("empty shelf state visible");
    // Sidebar footer must NOT render the old theme-name / dark toggle button above Settings
    assert!(
        !app.shows("玉簪"),
        "sidebar footer must not show theme-name dark toggle button above Settings"
    );

    // 2. Open Import & Wi-Fi Transfer modal and close it via Escape
    app.press("导入书籍 >> nth=0").expect("open import modal");
    app.wait_for("局域网传书").expect("import modal shows LAN transfer");
    app.press_key("Escape").expect("close import modal with Escape");
    app.wait_for_gone("局域网传书", Duration::from_secs(3))
        .expect("import modal closed");

    // 3. Visit Vocabulary Book
    app.press("生词本").expect("navigate to vocab");
    app.wait_for("生词本还是空的").expect("vocab empty state visible");

    // 4. Visit Statistics Dashboard
    app.press("统计").expect("navigate to statistics");
    app.wait_for("阅读统计").expect("statistics header visible");
    app.wait_for("最近 7 天阅读时长").expect("7-day chart visible");
    app.wait_for("词汇学习分布").expect("vocab histogram card visible");
    // Verify the 3 vocabulary histogram column labels sit side-by-side on the same horizontal row
    let learning_b = app.screen().layout("学习中").unwrap().unwrap().bounds;
    let mastered_b = app.screen().layout("已掌握").unwrap().unwrap().bounds;
    let reviews_b = app.screen().layout("累计复习").unwrap().unwrap().bounds;
    assert!(
        (learning_b.origin.y.0 - mastered_b.origin.y.0).abs() <= 1.0
            && (mastered_b.origin.y.0 - reviews_b.origin.y.0).abs() <= 1.0
            && learning_b.origin.x.0 < mastered_b.origin.x.0
            && mastered_b.origin.x.0 < reviews_b.origin.x.0,
        "vocab distribution must render as side-by-side vertical histogram columns: learning={learning_b:?}, mastered={mastered_b:?}, reviews={reviews_b:?}"
    );

    // 5. Visit Global Notes
    app.press("笔记").expect("navigate to notes");
    app.wait_for("还没有笔记").expect("notes empty state visible");

    // 6. Visit AI Chat
    app.press("AI 对话").expect("navigate to AI chat");
    app.wait_for("新对话").expect("chat screen visible");

    // 7. Visit AI Skills
    app.press("AI 技能").expect("navigate to AI skills");
    app.wait_for("新建模板").expect("skills editor visible");

    // 8. Visit Themes Gallery & Custom Theme Studio
    app.press("主题").expect("navigate to themes");
    app.wait_for("中国传统色与我的收藏").expect("themes gallery visible");
    app.press("自定义工坊").expect("switch to custom theme studio");
    app.wait_for("自定义主题工坊").expect("custom studio visible");
    app.wait_for("保存并收藏").expect("custom studio save visible");

    // 9. Visit Settings & open Sample Chapter
    app.press("设置").expect("navigate to settings");
    app.wait_for("阅读与排版").expect("settings screen visible");
    app.wait_for("本地 AI（桌面 llama.cpp）").expect("local AI settings visible");
    app.press("打开示例章节").expect("open sample chapter");

    // 10. Verify Sample Chapter Reader renders with ruby glosses (Chapter 1 Page 1 / 2)
    app.wait_for("第一章 山月大记 · Sample Chapter")
        .expect("sample chapter heading rendered");
    app.wait_for("taciturn").expect("ruby word rendered");
    app.wait_for("沉默寡言的").expect("ruby gloss rendered");

    // 11. Tap ruby word -> Offline Word Card -> Add to Vocab & Mark as Known (in-place silence)
    app.press("taciturn").expect("press ruby word taciturn");
    app.wait_for("加入生词本").expect("word card opened");
    app.press("加入生词本").expect("add taciturn to vocab");
    app.wait_for("已加入生词本 ✓").expect("word added feedback");
    app.press("标为已认识").expect("mark taciturn known");
    app.wait_for("已将「taciturn」标为认识")
        .expect("mark known persisted toast");
    app.wait_for_gone("沉默寡言的", Duration::from_secs(3))
        .expect("ruby gloss silenced in-place");

    // 11b. Tap a second ruby word -> Add to Vocab (keep as due/learning for FSRS review!)
    app.press("solitude").expect("press ruby word solitude");
    app.wait_for("加入生词本").expect("second word card opened");
    app.press("加入生词本").expect("add solitude to vocab");
    app.wait_for("已加入生词本 ✓").expect("solitude added");
    app.press_key("Escape").expect("close word card with Escape");

    // 12. Open aA Customise popover in Reader -> verify all 3 tabs render full non-zero bodies
    //     and mutate font/size so we can verify two-way sync in Settings below!
    app.press("aA").expect("open reader customise popover");
    app.wait_for("阅读设置").expect("customise popover opened");
    app.wait_for("选择色").expect("Theme tab selection swatches visible");
    app.wait_for("高亮色").expect("Theme tab highlight swatches visible");
    app.wait_for("重置主题").expect("Theme tab reset visible");

    app.press("文本").expect("switch aA to Text tab");
    app.wait_for("Original").expect("Text tab font dropdown visible");
    app.wait_for("粗体正文").expect("Text tab bold toggle visible");
    app.wait_for("↺  重置文本设置")
        .expect("Text tab reset visible");
    let aa_size_before = app
        .screen()
        .layout("正文字号")
        .expect("query 正文字号 layout in aA")
        .expect("正文字号 present in aA")
        .bounds;
    app.press("Original").expect("open font dropdown in aA");
    app.wait_for("Georgia").expect("font dropdown options visible");
    let aa_size_open = app
        .screen()
        .layout("正文字号")
        .expect("query 正文字号 layout while dropdown open in aA")
        .expect("正文字号 still present in aA")
        .bounds;
    assert!(
        (aa_size_before.origin.y.0 - aa_size_open.origin.y.0).abs() < 0.5,
        "font dropdown in aA must float without shifting 正文字号 downward (before={:.1}, open={:.1})",
        aa_size_before.origin.y.0,
        aa_size_open.origin.y.0
    );
    app.press_key("Escape")
        .expect("Escape dismisses floating font dropdown first");
    app.wait_for_gone("Georgia", Duration::from_secs(2))
        .expect("floating font dropdown closed on Escape");
    assert!(
        app.shows("阅读设置"),
        "Escape should close font dropdown without dismissing aA popover"
    );
    app.press("Original").expect("re-open font dropdown in aA");
    app.wait_for("Georgia").expect("font dropdown options visible");
    app.press("Georgia").expect("pick Georgia font in aA");
    app.wait_for_gone("Canela", Duration::from_secs(2))
        .expect("font dropdown closed after selecting Georgia");
    app.press("+ >> nth=0").expect("increase font size 14 -> 15");
    app.press("+ >> nth=0").expect("increase font size 15 -> 16");
    app.wait_for("16").expect("aA font size updated to 16");
    app.wait_for("笔记线粗").expect("aA Text tab exposes note dash thickness control");
    app.press("id:note-dash-thickness-inc")
        .expect("increase note dash thickness 4.0 -> 4.5");
    app.wait_for("4.5px")
        .expect("aA note dash thickness updated to 4.5px");

    app.press("左右滑动").expect("switch to Slide page-turn mode in aA");
    app.press("注音").expect("switch aA to Glosses tab");
    app.wait_for("注音预览").expect("Glosses tab live preview visible");
    app.wait_for("显示生词注音").expect("Glosses toggle visible");
    app.wait_for("注音背景").expect("Glosses bg swatches visible");
    app.wait_for("词字色").expect("Word color swatches visible");
    app.wait_for("词背景").expect("Word bg swatches visible");
    app.wait_for("↺  重置注音设置")
        .expect("Glosses reset visible");

    app.press_key("Escape").expect("dismiss popover with Escape");
    // Bottom clickable Prev/Next page buttons must be absent (status strip only)
    assert!(
        !app.shows("下一页 →") && !app.shows("← 上一页"),
        "bottom Prev/Next clickable buttons must be removed from paged footer"
    );
    // With calibrated full-height 2-column pagination at 1240×820, Chapter 1 (including the
    // syntax-highlighted Rust code block) fills Page 1 cleanly without wasting the bottom half!
    app.wait_for("RUST")
        .expect("syntax highlighter detected Rust code block badge on Chapter 1 spread");
    // Turn across chapter boundary (Ch 1 -> Ch 2)
    app.press_key("ArrowRight")
        .expect("slide across to Chapter 2");
    app.wait_for("第二章 观海 · By the Sea")
        .expect("chapter 2 rendered");
    // Turn backward across chapter boundary -> lands cleanly back on Chapter 1 (heading + Rust block)
    app.press_key("ArrowLeft")
        .expect("slide back to Chapter 1");
    app.wait_for("RUST")
        .expect("backward cross-chapter turn restored Chapter 1 code block");
    app.wait_for("第一章 山月大记 · Sample Chapter")
        .expect("chapter 1 heading rendered again");

    // 13. Return to Library -> Vocabulary Book -> launch FSRS-5 Review Stage
    app.press("书库").expect("return to library from reader");
    app.wait_for("生词本").expect("sidebar visible again");
    app.press("生词本").expect("navigate to vocab book");
    app.wait_for("taciturn").expect("taciturn persisted in vocab book");
    app.wait_for("solitude").expect("solitude persisted in vocab book");
    app.wait_for("已掌握 1").expect("taciturn graduated to mastered");
    app.press("开始复习 (1)").expect("start FSRS-5 review session");
    app.wait_for("显示释义").expect("review veil visible");
    app.press("显示释义").expect("reveal FSRS definition");
    app.wait_for("3 · 记得")
        .expect("FSRS 4-grade rating bar visible");
    app.press("3 · 记得").expect("rate Good in FSRS");
    app.wait_for("本组复习完成").expect("review round complete screen");
    app.press("返回生词本 >> nth=0").expect("exit review stage");

    // 14. Navigate to Settings -> verify 100% live sync from aA, zero-shift font dropdown,
    //     and live bilingual switch to English
    app.press("设置").expect("go to settings");
    app.wait_for("Georgia")
        .expect("Settings synced Georgia font from aA");
    app.wait_for("16 pt")
        .expect("Settings synced 16 pt font size from aA");
    app.wait_for("选择色").expect("Settings has synced selection colors");
    app.wait_for("注音预览").expect("Settings has synced live ruby preview");
    app.wait_for("词背景").expect("Settings has synced word background swatches");
    let settings_size_before = app
        .screen()
        .layout("正文字号")
        .expect("query 正文字号 layout in Settings")
        .expect("正文字号 present in Settings")
        .bounds;
    app.press("Georgia")
        .expect("open floating font dropdown in Settings");
    app.wait_for("Palatino")
        .expect("Settings floating font dropdown opened");
    let settings_size_open = app
        .screen()
        .layout("正文字号")
        .expect("query 正文字号 layout while dropdown open in Settings")
        .expect("正文字号 still present in Settings")
        .bounds;
    assert!(
        (settings_size_before.origin.y.0 - settings_size_open.origin.y.0).abs() < 0.5,
        "font dropdown in Settings must float without shifting 正文字号 downward (before={:.1}, open={:.1})",
        settings_size_before.origin.y.0,
        settings_size_open.origin.y.0
    );
    app.press("Palatino")
        .expect("pick Palatino from Settings floating font dropdown");
    app.wait_for_gone("Canela", Duration::from_secs(2))
        .expect("Settings font dropdown closed after picking Palatino");
    app.wait_for("Palatino")
        .expect("Settings font updated to Palatino");
    app.press("English").expect("switch UI language to English");
    app.wait_for("Reading & Typography")
        .expect("UI switched live to English");
    app.wait_for("Library").expect("sidebar switched to English");

    drop(app);
    let _ = std::fs::remove_dir_all(&temp_dir);
}
