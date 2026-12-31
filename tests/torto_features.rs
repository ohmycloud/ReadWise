//! Headless NSH integration test covering all Torto-inspired upgrades absorbed into ReadWise:
//! 1. Recursive Folder Batch Import option in Library Import Modal
//! 2. Focus Mode (`F` / toolbar toggle), `↑`/`↓` paragraph stepping, `Dim` vs `Highlight` styles,
//!    `aA -> Text` Focus Mode sync, and `3` Sentence Split (`按句拆读`)
//! 3. Data Table editorial header bar: `复制 Markdown` + `图表视图` / `表格视图` bar chart toggle
//! 4. In-place Footnote Preview (`[1]` -> floating footnote card without jumping away)
//! 5. Unlinked `Table 1` reference preview (`0` key in Focus Mode)
//! 6. Reader AI `Tab` paragraph context pinning + `/` Slash Skills menu + `Cmd/Ctrl+F` search

use std::time::Duration;

use nsh_core::prelude::{px, size};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};

#[test]
fn torto_focus_mode_tables_footnotes_slash_ai_and_folder_import() {
    let temp_dir = std::env::temp_dir().join(format!(
        "readwise-nsh-torto-test-{}-{}",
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

    // 1. Library Import Modal shows Recursive Folder Import card
    app.wait_for("导入书籍").expect("library screen loaded");
    app.press("导入书籍 >> nth=0").expect("open import modal");
    app.wait_for("导入文件夹")
        .expect("import modal offers recursive folder import");
    app.wait_for("选择文件夹")
        .expect("folder picker CTA button visible");
    app.press_key("Escape").expect("close import modal");

    // 2. Navigate to Settings -> Open Sample Chapter -> jump to Chapter 2 (has footnote + Table 1)
    app.press("设置").expect("navigate to settings");
    app.press("打开示例章节").expect("open sample chapter");
    app.wait_for("第一章 山月大记 · Sample Chapter")
        .expect("chapter 1 rendered");

    // Verify top toolbar exposes Focus Mode button
    app.wait_for("专注")
        .expect("reader top toolbar shows Focus Mode button");

    // Slide across to Chapter 2 and wait for the animated horizontal page transition to settle
    app.press_key("ArrowRight")
        .expect("turn from chapter 1 to chapter 2");
    app.wait_for("Ch 2/2 · 100%")
        .expect("animated slide settled on Chapter 2");
    app.wait_for("第二章 观海 · By the Sea")
        .expect("chapter 2 rendered");

    // 3. Verify Data Table editorial header bar: Copy Markdown + Chart toggle
    app.wait_for("复制 Markdown")
        .expect("table header shows Copy Markdown button");
    app.wait_for("图表视图")
        .expect("numeric table automatically offers Chart view toggle");
    app.press("图表视图")
        .expect("switch numeric table to native bar chart");
    app.wait_for("表格视图")
        .expect("table toggle switched to Table view label");
    app.wait_for("Retention")
        .expect("chart legend renders numeric series names");
    app.press("表格视图")
        .expect("switch back from chart to table grid");
    app.wait_for("图表视图")
        .expect("table switched back to grid view");

    // 4. Click inline footnote link `[1]` -> opens in-place Footnote Preview card (no abrupt jump!)
    app.press("[1]").expect("press inline footnote [1]");
    app.wait_for("脚注预览")
        .expect("in-place footnote preview overlay opened");
    app.wait_for("跳至原文")
        .expect("footnote preview offers jump-to-source button");
    app.wait_for("#fn1")
        .expect("footnote label shown in preview header");
    app.press_key("Escape")
        .expect("dismiss footnote preview with Escape");
    app.wait_for_gone("脚注预览", Duration::from_secs(3))
        .expect("footnote preview closed");

    // 5. Enter Focus Mode via toolbar button & verify keyboard flow
    app.press("专注").expect("enter Focus Mode");
    app.wait_for("专注模式 · 第 1 / 6 段")
        .expect("focus mode status strip visible on paragraph 1");
    app.wait_for("退出专注")
        .expect("focus mode exit button visible");

    // Step down to paragraph 3 (which mentions `Table 1` and has multiple sentences)
    app.press_key("ArrowDown")
        .expect("step focus to paragraph 2");
    app.wait_for("专注模式 · 第 2 / 6 段")
        .expect("focus moved to block 2");
    app.press_key("ArrowDown")
        .expect("step focus to paragraph 3");
    app.wait_for("专注模式 · 第 3 / 6 段")
        .expect("focus moved to block 3");

    // Toggle Sentence Split (`3` key) on paragraph 3 -> label flips from `按句拆读` to `合并段落`
    app.wait_for("按句拆读")
        .expect("focus ribbon shows sentence split action");
    app.press_key("3")
        .expect("press 3 to split paragraph sentence-by-sentence");
    app.wait_for("合并段落")
        .expect("sentence split activated and ribbon shows rejoin label");
    app.press_key("3")
        .expect("press 3 again to rejoin paragraph");
    app.wait_for("按句拆读")
        .expect("sentence split toggled back off");

    // Auto-detect unlinked `Table 1` reference (`0` key) -> opens Table Preview modal in-place!
    app.wait_for("预览图表")
        .expect("focus ribbon detected unlinked Table 1 reference");
    app.press_key("0")
        .expect("press 0 to preview referenced Table 1");
    app.wait_for("Table 1")
        .expect("in-place Table 1 preview modal opened");
    app.press_key("Escape")
        .expect("close Table 1 preview modal");

    // Switch Focus Style (`周边淡化` -> `背景高亮`)
    app.press("周边淡化")
        .expect("toggle focus style from Dim to Highlight");
    app.wait_for("背景高亮")
        .expect("focus style switched to Highlight Band");

    // Press `Tab` in Focus Mode -> opens Reader AI sidebar with active `[§3]` quote pinned + `/` slash commands
    app.press_key("Tab")
        .expect("press Tab in Focus Mode to ask AI about focused paragraph");
    app.wait_for("阅读 AI").expect("Reader AI side panel opened");
    app.wait_for("§3")
        .expect("focused paragraph §3 pinned as AI context");
    app.press("/").expect("open Reader AI slash command palette");
    app.wait_for("快捷指令")
        .expect("slash commands header visible");
    app.wait_for("/总结").expect("/summarize slash skill visible");
    app.wait_for("/精解").expect("/explain slash skill visible");
    app.wait_for("/考我").expect("/quiz slash skill visible");

    // Close Reader AI panel, verify `aA -> 文本` reflects Focus Mode state, then exit Focus Mode
    app.press("退出专注").expect("exit Focus Mode");
    app.wait_for_gone("退出专注", Duration::from_secs(3))
        .expect("exited Focus Mode cleanly");

    // Verify `aA -> 文本` exposes Focus Mode & Typography Polish controls
    app.press("aA").expect("open aA settings");
    app.press("文本").expect("switch to Text tab");
    app.wait_for("专注模式")
        .expect("aA Text tab exposes Focus Mode control");
    app.wait_for("排版优化")
        .expect("aA Text tab exposes Typography Polish control");
    app.press_key("Escape").expect("close aA settings");

    // Verify rapid back-and-forth cross-chapter flipping never stalls after closing Reader AI
    app.press("书库").expect("return to library");
    app.press("设置").expect("open settings");
    app.wait_for("排版优化（英文断词、中文标点挤压与中西混排微距）")
        .expect("Settings screen syncs Typography Polish control 1:1 with aA");
    app.press("打开示例章节").expect("reopen sample chapter");
    app.wait_for("Ch 1/2 · 50%")
        .expect("starts cleanly on Chapter 1");
    // Close Reader AI panel via Escape so keyboard page-turning shortcuts are active
    app.press_key("Escape").expect("close Reader AI side panel");
    app.wait_for_gone("阅读 AI", Duration::from_secs(3))
        .expect("Reader AI side panel dismissed");
    // Rapid consecutive right -> left -> right flips without waiting between presses
    app.press_key("ArrowRight").expect("rapid flip 1 -> ch 2");
    app.press_key("ArrowLeft").expect("rapid flip 2 -> ch 1");
    app.press_key("ArrowRight").expect("rapid flip 3 -> ch 2");
    app.wait_for("Ch 2/2 · 100%")
        .expect("rapid consecutive turns settle cleanly on Chapter 2 without stalling");
    app.press_key("ArrowLeft").expect("rapid flip 4 -> ch 1");
    app.wait_for("Ch 1/2 · 50%")
        .expect("rapid backward turn settles cleanly back on Chapter 1");

    drop(app);
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn reader_image_block_renders_with_nonzero_aspect_ratio_box() {
    use nsh_core::prelude::*;
    use nsh_engine::Root;
    use readwise::services::html_blocks::{BlockKind, ReaderBlock};
    use readwise::state::AppState;

    // Create a PNG header file inside a directory containing spaces (like macOS `Application Support`)
    let dir = std::env::temp_dir().join(format!(
        "readwise image test {}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let img_path = dir.join("figure 5-4.png");
    let mut png = vec![0u8; 24];
    png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
    png[16..20].copy_from_slice(&1200u32.to_be_bytes());
    png[20..24].copy_from_slice(&600u32.to_be_bytes());
    std::fs::write(&img_path, &png).unwrap();

    static TEST_IMG_PATH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let _ = TEST_IMG_PATH.set(img_path.to_string_lossy().into_owned());

    #[component]
    fn ImageBlockHarness() -> impl IntoElement {
        let state = AppState::new();
        let src = TEST_IMG_PATH.get().cloned().unwrap_or_default();
        let block = ReaderBlock {
            index: 0,
            kind: BlockKind::Image {
                src,
                alt: "figure".into(),
            },
            plain_text: String::new(),
            anchors: Vec::new(),
            centered: false,
            continuation: false,
        };
        view()
            .w(px(540.0))
            .h(px(600.0))
            .child(readwise::ui::reader::blocks::render_block(state, block))
            .child(text("after-image-sentinel"))
    }

    let mut cfg = EngineConfig::new(Root::of::<ImageBlockHarness>());
    cfg.viewport = size(px(640.0), px(640.0));
    let mut app = Headless::start(cfg).expect("start headless image test");
    app.wait_for("id:reader-image-card")
        .expect("image card rendered");
    app.wait_for("after-image-sentinel")
        .expect("sentinel below image rendered");

    // 1. Generic HTML `alt="figure"` must NOT render as spurious visible caption text below the image.
    assert!(
        app.screen().layout("figure").expect("query figure alt").is_none(),
        "HTML img alt='figure' must not render beneath the image"
    );

    // 2. Verify the image itself laid out at genuine aspect-ratio height (~266pt for 1200x600 in 532pt)
    let img_bounds = app
        .screen()
        .layout("id:reader-image-card")
        .expect("query image card layout")
        .expect("image card present")
        .bounds;
    assert!(
        img_bounds.size.height.0 >= 240.0,
        "image card must NOT collapse to 0x0 (height={:.1}, expected >= 240.0 for 1200x600 in 540px col)",
        img_bounds.size.height.0
    );

    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reader_table_columns_align_uniformly_and_bullet_items_stay_inline() {
    use nsh_core::prelude::*;
    use nsh_engine::Root;
    use readwise::services::html_blocks::{MathAssets, parse_chapter_blocks};
    use readwise::state::AppState;
    use std::collections::{HashMap, HashSet};

    #[component]
    fn TableAndListHarness() -> impl IntoElement {
        let state = AppState::new();
        let html = r#"
            <ul>
              <li>
                <p><em>Authority tier</em> gets its formal treatment after repeated usage.</p>
              </li>
            </ul>
            <table>
              <tr><th>Pointer Type</th><th>Description</th><th>Example</th></tr>
              <tr><td>*T</td><td>Pointer to a single value</td><td>*i32</td></tr>
              <tr><td>[*c]T</td><td>C-style pointer (nullable, no safety checks)</td><td>[*c]u8</td></tr>
              <tr><td>[*:0]T</td><td>Null-terminated pointer (for strings)</td><td>[*:0]u8</td></tr>
            </table>
        "#;
        let blocks = parse_chapter_blocks(
            html,
            &HashMap::new(),
            &HashSet::new(),
            false,
            &[],
            &MathAssets::default(),
        );
        view()
            .w(px(620.0))
            .h(px(640.0))
            .gap(px(12.0))
            .children(
                blocks
                    .into_iter()
                    .map(|b| readwise::ui::reader::blocks::render_block_with_width(state, b, Some(620.0))),
            )
    }

    let mut cfg = EngineConfig::new(Root::of::<TableAndListHarness>());
    cfg.viewport = size(px(680.0), px(680.0));
    let mut app = Headless::start(cfg).expect("start table & list harness");

    // 1. Bullet list item stays on the exact same line as `•` (no spurious `\n` after `•`)
    app.wait_for("• Authority tier gets its formal treatment after repeated usage.")
        .expect("bullet list item rendered inline without newline after bullet");

    // 2. Every cell in Column 1 & Column 2 must start at the EXACT same X coordinate across all rows
    app.wait_for("Pointer Type").expect("table header rendered");
    let desc_x = app.screen().layout("Description").unwrap().unwrap().bounds.origin.x.0;
    let row1_desc_x = app
        .screen()
        .layout("Pointer to a single value")
        .unwrap()
        .unwrap()
        .bounds
        .origin
        .x
        .0;
    let row2_desc_x = app
        .screen()
        .layout("C-style pointer (nullable, no safety checks)")
        .unwrap()
        .unwrap()
        .bounds
        .origin
        .x
        .0;
    assert!(
        (desc_x - row1_desc_x).abs() <= 0.5 && (desc_x - row2_desc_x).abs() <= 0.5,
        "Column 1 cells must align vertically: header={desc_x:.1}, row1={row1_desc_x:.1}, row2={row2_desc_x:.1}"
    );

    let ex_x = app.screen().layout("Example").unwrap().unwrap().bounds.origin.x.0;
    let row1_ex_x = app.screen().layout("*i32").unwrap().unwrap().bounds.origin.x.0;
    let row2_ex_x = app.screen().layout("[*c]u8").unwrap().unwrap().bounds.origin.x.0;
    let row3_ex_x = app.screen().layout("[*:0]u8").unwrap().unwrap().bounds.origin.x.0;
    assert!(
        (ex_x - row1_ex_x).abs() <= 0.5
            && (ex_x - row2_ex_x).abs() <= 0.5
            && (ex_x - row3_ex_x).abs() <= 0.5,
        "Column 2 cells must align vertically: header={ex_x:.1}, row1={row1_ex_x:.1}, row2={row2_ex_x:.1}, row3={row3_ex_x:.1}"
    );
}

#[test]
fn tall_code_block_paginates_without_clipping_and_callouts_render_inline() {
    use nsh_core::element::Root;
    use nsh_core::prelude::*;
    #[component]
    fn CodeAndCalloutHarness() -> impl IntoElement {
        let state = readwise::state::AppState::new();
        let yaml_lines: Vec<String> = (1..=42)
            .map(|i| format!("  signal_{i:02}: calibration_curve.capacity_agent.item_{i:02}"))
            .collect();
        let raw_html = format!(
            concat!(
                "<pre class=\"language-yaml\"><code>{}</code></pre>",
                "<dl class=\"calloutlist\">",
                "<dt><a class=\"co\" href=\"#comarker1\" id=\"c01\"><img alt=\"1\" height=\"12\" src=\"assets/1.png\" width=\"12\"/></a></dt>",
                "<dd><p>See “Pattern: Detect, Confirm, Act”</p></dd>",
                "<dt><a class=\"co\" href=\"#comarker2\" id=\"c02\"><img alt=\"2\" height=\"12\" src=\"assets/2.png\" width=\"12\"/></a></dt>",
                "<dd><p>See “Pattern: Simulate, Compare, Commit”</p></dd>",
                "</dl>"
            ),
            yaml_lines.join("\n")
        );
        let sanitized = readwise_core::books::epub_meta::sanitize_for_reader(&raw_html);
        let blocks = readwise::services::html_blocks::parse_chapter_blocks(
            &sanitized,
            &std::collections::HashMap::new(),
            &std::collections::HashSet::new(),
            false,
            &[],
            &readwise::services::html_blocks::MathAssets::default(),
        );
        assert!(
            !blocks
                .iter()
                .any(|b| matches!(b.kind, readwise::services::html_blocks::BlockKind::Image { .. })),
            "callout icons must never render as standalone images"
        );
        let spreads = readwise::ui::reader::paginate_spreads(
            &blocks, 680.0, 620.0, 18.0, 1.65, 1, false, 11.0, false,
        );
        assert!(
            spreads.len() >= 2,
            "42-line code block + callout list must paginate across >= 2 spreads"
        );
        // Render page 1 (first code chunk) and last page (callout list) side-by-side in harness
        let page1_blocks = spreads[0].left.clone();
        let last_blocks = spreads.last().unwrap().left.clone();
        view()
            .w(px(1400.0))
            .h(px(660.0))
            .flex_row()
            .gap(px(24.0))
            .child(
                view()
                    .w(px(680.0))
                    .h(px(620.0))
                    .gap(px(10.0))
                    .children(page1_blocks.into_iter().map(|b| {
                        readwise::ui::reader::blocks::render_block_with_bounds(
                            state,
                            b,
                            Some(680.0),
                            Some(620.0),
                        )
                    })),
            )
            .child(
                view()
                    .w(px(680.0))
                    .h(px(620.0))
                    .gap(px(10.0))
                    .children(last_blocks.into_iter().map(|b| {
                        readwise::ui::reader::blocks::render_block_with_bounds(
                            state,
                            b,
                            Some(680.0),
                            Some(620.0),
                        )
                    })),
            )
    }

    let mut cfg = EngineConfig::new(Root::of::<CodeAndCalloutHarness>());
    cfg.viewport = size(px(1440.0), px(700.0));
    let mut app = Headless::start(cfg).expect("start code & callout harness");

    // 1. Multi-page code block displays its part badge cleanly AND fits strictly within 620px
    app.wait_for("YAML · 1/2")
        .expect("paginated code block shows part indicator badge YAML · 1/2");
    let first_chunk_text: String = (1..=21)
        .map(|i| format!("  signal_{i:02}: calibration_curve.capacity_agent.item_{i:02}"))
        .collect::<Vec<_>>()
        .join("\n");
    let code_body = app
        .screen()
        .layout(first_chunk_text.as_str())
        .expect("query code body layout")
        .expect("code body present");
    let code_bottom = code_body.bounds.origin.y.0 + code_body.bounds.size.height.0;
    assert!(
        code_bottom <= 620.0,
        "paginated code block chunk must NOT overflow below 620px column: bottom={code_bottom:.1}"
    );

    // 2. Callout badges [1] / [2] merge cleanly inline onto the SAME line as their explanation
    app.wait_for("[1]").expect("callout [1] rendered inline");
    app.wait_for("[2]").expect("callout [2] rendered inline");
    let b1 = app.screen().layout("[1]").unwrap().unwrap().bounds;
    let t1 = app
        .screen()
        .layout("\u{FFFC} See “Pattern: Detect, Confirm, Act”")
        .unwrap()
        .unwrap()
        .bounds;
    assert!(
        b1.origin.y.0 >= t1.origin.y.0 - 1.0
            && (b1.origin.y.0 + b1.size.height.0) <= (t1.origin.y.0 + t1.size.height.0 + 1.0)
            && b1.size.height.0 <= 24.0
            && t1.size.height.0 <= 36.0,
        "callout [1] must sit inline inside the same text line without giant image blow-up: badge={b1:?}, text={t1:?}"
    );
    let b2 = app.screen().layout("[2]").unwrap().unwrap().bounds;
    let t2 = app
        .screen()
        .layout("\u{FFFC} See “Pattern: Simulate, Compare, Commit”")
        .unwrap()
        .unwrap()
        .bounds;
    assert!(
        b2.origin.y.0 >= t2.origin.y.0 - 1.0
            && (b2.origin.y.0 + b2.size.height.0) <= (t2.origin.y.0 + t2.size.height.0 + 1.0)
            && b2.size.height.0 <= 24.0
            && t2.size.height.0 <= 36.0,
        "callout [2] must sit inline inside the same text line without giant image blow-up: badge={b2:?}, text={t2:?}"
    );
}

#[test]
fn right_edge_note_ribbon_zero_gap_sums_to_unit_width_and_opens_inspector_card() {
    use nsh_core::element::Root;
    use nsh_core::prelude::*;
    use readwise_core::books::AnchoredNote;

    #[component]
    fn MarginNoteRibbonHarness() -> impl IntoElement {
        let state = readwise::state::AppState::new();
        let html = "<p>specifies its inputs, outputs, confidence reporting, authority footprint.</p>";
        let notes = vec![
            AnchoredNote {
                id: "n1".into(),
                chapter: 0,
                start_block: 0,
                start_char: 14,
                end_block: 0,
                end_char: 29,
                color: "amber".into(),
                quote: "inputs, outputs".into(),
                note: "短评十个字".into(),
                created_at: 1_798_500_000_000,
                updated_at: 1_798_500_000_000,
            },
            AnchoredNote {
                id: "n2".into(),
                chapter: 0,
                start_block: 0,
                start_char: 31,
                end_block: 0,
                end_char: 51,
                color: "jade".into(),
                quote: "confidence reporting".into(),
                note: "这是一段非常详尽的深度技术批注：置信度上报是自动决策系统决定放行或升级人工复核的根本依据，需要结合校准曲线持续追踪。".into(),
                created_at: 1_798_500_600_000,
                updated_at: 1_798_500_600_000,
            },
            AnchoredNote {
                id: "n3".into(),
                chapter: 0,
                start_block: 0,
                start_char: 53,
                end_block: 0,
                end_char: 72,
                color: "slate".into(),
                quote: "authority footprint".into(),
                note: "权限足迹即最小权限原则在智能体里的落地。".into(),
                created_at: 1_798_501_200_000,
                updated_at: 1_798_501_200_000,
            },
        ];
        let blocks = readwise::services::html_blocks::parse_chapter_blocks_with_notes(
            html,
            &std::collections::HashMap::new(),
            &std::collections::HashSet::new(),
            false,
            &[],
            &notes,
            &readwise::services::html_blocks::MathAssets::default(),
        );

        view()
            .w(px(900.0))
            .h(px(400.0))
            .pt(px(40.0))
            .gap(px(16.0))
            .children(blocks.into_iter().map(move |b| {
                readwise::ui::reader::notes_margin::render_block_row_with_edge_notes(
                    state,
                    b,
                    &notes,
                    Some(680.0),
                    16.0,
                    648.0,
                    None,
                    64.0,
                    readwise::ui::reader::notes_margin::RibbonDock::ScreenRight,
                )
            }))
            .child(
                view()
                    .w(px(280.0))
                    .child(readwise::ui::components::note_dash_thickness_control(
                        state, true,
                    )),
            )
    }

    let mut cfg = EngineConfig::new(Root::of::<MarginNoteRibbonHarness>());
    cfg.viewport = size(px(900.0), px(420.0));
    let mut app = Headless::start(cfg).expect("start margin note ribbon harness");

    // 1. All 3 colored dashes on the same line mount cleanly
    app.wait_for("id:note-dash-n1").expect("dash n1 visible");
    let d1 = app.screen().layout("id:note-dash-n1").unwrap().expect("dash n1");
    let d2 = app.screen().layout("id:note-dash-n2").unwrap().expect("dash n2");
    let d3 = app.screen().layout("id:note-dash-n3").unwrap().expect("dash n3");

    // 2. Zero gap between segments (`right(d1) == left(d2)` and `right(d2) == left(d3)`)
    let r1 = d1.bounds.origin.x.0 + d1.bounds.size.width.0;
    let r2 = d2.bounds.origin.x.0 + d2.bounds.size.width.0;
    let r3 = d3.bounds.origin.x.0 + d3.bounds.size.width.0;
    assert!(
        (r1 - d2.bounds.origin.x.0).abs() <= 0.5 && (r2 - d3.bounds.origin.x.0).abs() <= 0.5,
        "segments must join seamlessly with 0px gap: r1={r1:.2}, x2={:.2}, r2={r2:.2}, x3={:.2}",
        d2.bounds.origin.x.0,
        d3.bounds.origin.x.0
    );

    // 3. Flush-aligned to the very right edge of the 900px screen (`r3 == 900.0`)
    assert!(
        (r3 - 900.0).abs() <= 1.0,
        "rightmost segment must sit flush at right: 0 (900px), got {r3:.2}"
    );

    // 4. All segments on the line sum to EXACTLY 1.0 * 64px, ordered by note length (w1 < w3 < w2)
    let w1 = d1.bounds.size.width.0;
    let w2 = d2.bounds.size.width.0;
    let w3 = d3.bounds.size.width.0;
    assert!(
        ((w1 + w2 + w3) - 64.0).abs() <= 1.0,
        "sum of same-line segments must equal 1.0 (64px): w1={w1:.2}, w2={w2:.2}, w3={w3:.2}"
    );
    assert!(
        w1 < w3 && w3 < w2,
        "dash widths must reflect note lengths: w1={w1:.2}, w3={w3:.2}, w2={w2:.2}"
    );

    // 5. Adjusting note dash thickness dynamically resizes the rendered colored dash bar
    let bar1_before = app
        .screen()
        .layout("id:note-dash-bar-n1")
        .unwrap()
        .expect("bar n1 before");
    assert!(
        (bar1_before.bounds.size.height.0 - 4.0).abs() <= 0.2,
        "default dash thickness must be 4.0px, got {:.2}",
        bar1_before.bounds.size.height.0
    );
    app.press("id:note-dash-thickness-inc").expect("increase dash thickness +0.5");
    app.press("id:note-dash-thickness-inc").expect("increase dash thickness +0.5");
    app.wait_for("5px").expect("thickness label updates to 5px");
    let bar1_after = app
        .screen()
        .layout("id:note-dash-bar-n1")
        .unwrap()
        .expect("bar n1 after");
    assert!(
        (bar1_after.bounds.size.height.0 - 5.0).abs() <= 0.2,
        "updated dash thickness must be 5.0px, got {:.2}",
        bar1_after.bounds.size.height.0
    );

    // 6. Clicking dash n2 opens the contextual note card with body & edit controls,
    //    WITHOUT a redundant quoted original-text block or extra vertical end-bars,
    //    AND expands n2 cleanly via accordion magnification!
    app.press("id:note-dash-n2").expect("click note dash n2");
    app.wait_for("编辑").expect("note inspector card shows Edit button");
    app.wait_for("这是一段非常详尽的深度技术批注：置信度上报是自动决策系统决定放行或升级人工复核的根本依据，需要结合校准曲线持续追踪。")
        .expect("note inspector card shows note content");
    assert!(
        app.screen().layout("“confidence reporting”").unwrap().is_none(),
        "inspector card must NOT show redundant quoted excerpt"
    );
    let d2_expanded = app.screen().layout("id:note-dash-n2").unwrap().expect("dash n2 expanded");
    assert!(
        d2_expanded.bounds.size.width.0 > w2 + 4.0,
        "focused segment n2 should magnify via accordion expansion: rest={w2:.2}, active={:.2}",
        d2_expanded.bounds.size.width.0
    );
}

#[test]
fn two_column_mode_docks_note_ribbons_symmetrically_on_both_sides_of_center_spine() {
    use nsh_core::element::Root;
    use nsh_core::prelude::*;
    use readwise::ui::reader::notes_margin::{RibbonDock, TWO_COL_SPINE_GUTTER};
    use readwise_core::books::AnchoredNote;

    #[component]
    fn TwoColSpineHarness() -> impl IntoElement {
        let state = readwise::state::AppState::new();
        let left_html = "<p>Left column text with an anchored note near the spine.</p>";
        let right_html = "<p>Right column text with two anchored notes near the spine.</p>";
        let left_notes = vec![AnchoredNote {
            id: "l1".into(),
            chapter: 0,
            start_block: 0,
            start_char: 0,
            end_block: 0,
            end_char: 16,
            color: "terracotta".into(),
            quote: "Left column text".into(),
            note: "左栏贴中线右侧对齐笔记".into(),
            created_at: 1_798_500_000_000,
            updated_at: 1_798_500_000_000,
        }];
        let right_notes = vec![
            AnchoredNote {
                id: "r1".into(),
                chapter: 0,
                start_block: 0,
                start_char: 0,
                end_block: 0,
                end_char: 17,
                color: "amber".into(),
                quote: "Right column text".into(),
                note: "右栏短注".into(),
                created_at: 1_798_500_100_000,
                updated_at: 1_798_500_100_000,
            },
            AnchoredNote {
                id: "r2".into(),
                chapter: 0,
                start_block: 0,
                start_char: 23,
                end_block: 0,
                end_char: 41,
                color: "jade".into(),
                quote: "two anchored notes".into(),
                note: "右栏较长一些的贴中线左侧对齐批注内容".into(),
                created_at: 1_798_500_200_000,
                updated_at: 1_798_500_200_000,
            },
        ];
        let left_blocks = readwise::services::html_blocks::parse_chapter_blocks_with_notes(
            left_html,
            &std::collections::HashMap::new(),
            &std::collections::HashSet::new(),
            false,
            &[],
            &left_notes,
            &readwise::services::html_blocks::MathAssets::default(),
        );
        let right_blocks = readwise::services::html_blocks::parse_chapter_blocks_with_notes(
            right_html,
            &std::collections::HashMap::new(),
            &std::collections::HashSet::new(),
            false,
            &[],
            &right_notes,
            &readwise::services::html_blocks::MathAssets::default(),
        );

        let col_text_w = 500.0 - TWO_COL_SPINE_GUTTER;
        view()
            .w(px(1001.0))
            .h(px(300.0))
            .flex_row()
            .gap(px(0.0))
            .child(view().w(px(500.0)).children(left_blocks.into_iter().map(move |b| {
                readwise::ui::reader::notes_margin::render_block_row_with_edge_notes(
                    state,
                    b,
                    &left_notes,
                    None,
                    0.0,
                    col_text_w,
                    None,
                    46.0,
                    RibbonDock::SpineLeft,
                )
            })))
            .child(view().test_id("center-spine").w(px(1.0)).h_full())
            .child(view().w(px(500.0)).children(right_blocks.into_iter().map(move |b| {
                readwise::ui::reader::notes_margin::render_block_row_with_edge_notes(
                    state,
                    b,
                    &right_notes,
                    None,
                    0.0,
                    col_text_w,
                    None,
                    46.0,
                    RibbonDock::SpineRight,
                )
            })))
    }

    let mut cfg = EngineConfig::new(Root::of::<TwoColSpineHarness>());
    cfg.viewport = size(px(1020.0), px(320.0));
    let mut app = Headless::start(cfg).expect("start two-col spine harness");

    app.wait_for("id:note-dash-l1").expect("left dash visible");
    let spine = app.screen().layout("id:center-spine").unwrap().expect("center spine");
    let l1 = app.screen().layout("id:note-dash-l1").unwrap().expect("left dash");
    let r1 = app.screen().layout("id:note-dash-r1").unwrap().expect("right dash 1");
    let r2 = app.screen().layout("id:note-dash-r2").unwrap().expect("right dash 2");

    // Left column ribbon kisses the LEFT face of the center vertical spine (`x = 500.0`)
    let l1_right = l1.bounds.origin.x.0 + l1.bounds.size.width.0;
    assert!(
        (l1_right - spine.bounds.origin.x.0).abs() <= 1.0,
        "left-col ribbon must touch left side of spine ({:.1}), got {l1_right:.1}",
        spine.bounds.origin.x.0
    );

    // Right column ribbon kisses the RIGHT face of the center vertical spine (`x = 501.0`)
    let spine_right = spine.bounds.origin.x.0 + spine.bounds.size.width.0;
    assert!(
        (r1.bounds.origin.x.0 - spine_right).abs() <= 1.0,
        "right-col ribbon must touch right side of spine ({spine_right:.1}), got {:.1}",
        r1.bounds.origin.x.0
    );

    // Zero gap between r1 and r2, and total width sums to 1.0 * 46px
    let r1_right = r1.bounds.origin.x.0 + r1.bounds.size.width.0;
    assert!(
        (r1_right - r2.bounds.origin.x.0).abs() <= 0.5,
        "right-col sibling segments must have 0px gap: r1_right={r1_right:.2}, r2_x={:.2}",
        r2.bounds.origin.x.0
    );
    let total_r = r1.bounds.size.width.0 + r2.bounds.size.width.0;
    let expected_r: f32 = readwise::ui::reader::notes_margin::compute_normalized_dash_widths(
        &[
            "右栏短注".chars().count(),
            "右栏较长一些的贴中线左侧对齐批注内容".chars().count(),
        ],
        46.0,
    )
    .iter()
    .sum();
    assert!(
        (total_r - expected_r).abs() <= 1.0 && total_r <= 46.5,
        "right-col sibling segments must match harmonized length ({expected_r:.2}, <= 46px), got {total_r:.2}"
    );
}

#[test]
fn multiline_note_dashes_align_to_exact_text_line_optical_midline() {
    use std::sync::Arc;

    use nsh_core::{
        AttributedText, Points, Size, TextEngine, TextLayout, TextLine, element::Root, prelude::*,
    };
    use readwise::ui::reader::notes_margin::{RibbonDock, TWO_COL_SPINE_GUTTER};
    use readwise_core::books::AnchoredNote;

    /// Deterministic multi-line platform-faithful text engine returning real per-line CoreText
    /// typographic metrics (`y`, `ascender`, `descender`, `cap_height`, `x_height`) so we can
    /// verify the entire `Text::on_text_layout` -> `measured_ys` -> ribbon vertical placement loop
    /// end-to-end inside `nsh_testing::Headless`.
    struct MultiLineCoreTextSim;

    struct SimPrepared {
        text: String,
        font_size: f32,
        line_h: f32,
    }

    struct SimLayout {
        lines: Vec<TextLine>,
    }

    impl MultiLineCoreTextSim {
        fn wrap_lines(text: &str, max_w: f32, font_size: f32, line_h: f32) -> Vec<TextLine> {
            let char_w = font_size * 0.52;
            let cap_h = font_size * 0.70;
            let x_h = font_size * 0.49;
            // CoreText half-leading strut placement: ascent includes top half-leading.
            let ascender = (line_h * 0.71).max(font_size * 0.85);
            let descender = (line_h - ascender).max(0.0);
            let max_chars = ((max_w / char_w).floor() as usize).max(12);

            let mut out = Vec::new();
            let mut line_start_u16 = 0u32;
            let mut cur_u16 = 0u32;
            let mut line_chars = 0usize;
            let mut last_space_u16: Option<u32> = None;
            let mut last_space_chars = 0usize;

            for ch in text.chars() {
                let u16_len = ch.len_utf16() as u32;
                if ch == ' ' {
                    last_space_u16 = Some(cur_u16 + u16_len);
                    last_space_chars = line_chars + 1;
                }
                cur_u16 += u16_len;
                line_chars += 1;

                if line_chars > max_chars {
                    let (break_u16, width_chars) = if let Some(sp) = last_space_u16
                        && sp > line_start_u16
                    {
                        (sp, last_space_chars)
                    } else {
                        (cur_u16 - u16_len, line_chars - 1)
                    };
                    let idx = out.len() as f32;
                    out.push(TextLine {
                        text: String::new(),
                        start: line_start_u16,
                        end: break_u16,
                        x: px(0.0),
                        y: px(idx * line_h),
                        width: px(width_chars as f32 * char_w),
                        height: px(line_h),
                        ascender: px(ascender),
                        descender: px(descender),
                        cap_height: px(cap_h),
                        x_height: px(x_h),
                    });
                    line_start_u16 = break_u16;
                    line_chars = (cur_u16 - line_start_u16) as usize;
                    last_space_u16 = None;
                }
            }

            if line_start_u16 < cur_u16 || out.is_empty() {
                let idx = out.len() as f32;
                out.push(TextLine {
                    text: String::new(),
                    start: line_start_u16,
                    end: cur_u16,
                    x: px(0.0),
                    y: px(idx * line_h),
                    width: px((cur_u16 - line_start_u16) as f32 * char_w),
                    height: px(line_h),
                    ascender: px(ascender),
                    descender: px(descender),
                    cap_height: px(cap_h),
                    x_height: px(x_h),
                });
            }
            out
        }
    }

    impl TextEngine for MultiLineCoreTextSim {
        type Prepared = SimPrepared;

        fn prepare(&self, text: &AttributedText) -> Self::Prepared {
            let font_size = text
                .spans
                .first()
                .map(|s| s.style.font_size.0)
                .unwrap_or(18.0)
                .max(10.0);
            let line_h = text
                .spans
                .first()
                .map(|s| s.style.line_height.0)
                .filter(|h| *h > font_size)
                .unwrap_or(font_size * 1.68);
            SimPrepared {
                text: text.text.clone(),
                font_size,
                line_h,
            }
        }

        fn measure(&self, prepared: &Self::Prepared, max_width: Option<Points>) -> Size<Points> {
            let max_w = max_width.map(|w| w.0).unwrap_or(10_000.0);
            let lines = Self::wrap_lines(&prepared.text, max_w, prepared.font_size, prepared.line_h);
            let w = lines
                .iter()
                .map(|l| l.width.0)
                .fold(0.0_f32, f32::max)
                .min(max_w);
            size(px(w), px(lines.len() as f32 * prepared.line_h))
        }

        fn layout(&self, prepared: &Self::Prepared, box_size: Size<Points>) -> TextLayout {
            let lines = Self::wrap_lines(
                &prepared.text,
                box_size.width.0.max(40.0),
                prepared.font_size,
                prepared.line_h,
            );
            TextLayout(Arc::new(SimLayout { lines }))
        }

        fn lines(&self, layout: &TextLayout) -> Vec<TextLine> {
            layout
                .downcast::<SimLayout>()
                .map_or_else(Vec::new, |l| l.lines.clone())
        }
    }

    const PARA_TEXT: &str = "When teams treat reliability as an afterthought during early prototyping, subtle bottlenecks accumulate across every request boundary and the system would not scale beyond what the architecture currently supports.";

    #[component]
    fn MidlineHarness() -> impl IntoElement {
        let state = readwise::state::AppState::new();
        let html = format!("<p>{PARA_TEXT}</p>");
        let first_start = PARA_TEXT.find("reliability").unwrap();
        let mid_a_start = PARA_TEXT.find("subtle").unwrap();
        let mid_b_start = PARA_TEXT.find("bottlenecks").unwrap();
        let last_start = PARA_TEXT.find("architecture currently supports.").unwrap();

        let notes = vec![
            AnchoredNote {
                id: "n_first".into(),
                chapter: 0,
                start_block: 0,
                start_char: first_start,
                end_block: 0,
                end_char: first_start + "reliability".len(),
                color: "amber".into(),
                quote: "reliability".into(),
                note: "第一行笔记".into(),
                created_at: 1_798_500_000_000,
                updated_at: 1_798_500_000_000,
            },
            AnchoredNote {
                id: "n_mid_a".into(),
                chapter: 0,
                start_block: 0,
                start_char: mid_a_start,
                end_block: 0,
                end_char: mid_a_start + "subtle".len(),
                color: "terracotta".into(),
                quote: "subtle".into(),
                note: "中段同行短注".into(),
                created_at: 1_798_500_100_000,
                updated_at: 1_798_500_100_000,
            },
            AnchoredNote {
                id: "n_mid_b".into(),
                chapter: 0,
                start_block: 0,
                start_char: mid_b_start,
                end_block: 0,
                end_char: mid_b_start + "bottlenecks".len(),
                color: "indigo".into(),
                quote: "bottlenecks".into(),
                note: "中段同一行第二条更长一些的批注内容，用于验证自动合并归一".into(),
                created_at: 1_798_500_200_000,
                updated_at: 1_798_500_200_000,
            },
            AnchoredNote {
                id: "n_last".into(),
                chapter: 0,
                start_block: 0,
                start_char: last_start,
                end_block: 0,
                end_char: last_start + "architecture currently supports.".len(),
                color: "jade".into(),
                quote: "architecture currently supports.".into(),
                note: "末行中轴线对齐验证笔记".into(),
                created_at: 1_798_500_300_000,
                updated_at: 1_798_500_300_000,
            },
        ];

        let blocks = readwise::services::html_blocks::parse_chapter_blocks_with_notes(
            &html,
            &std::collections::HashMap::new(),
            &std::collections::HashSet::new(),
            false,
            &[],
            &notes,
            &readwise::services::html_blocks::MathAssets::default(),
        );
        let col_w = 420.0;
        let text_w = col_w - TWO_COL_SPINE_GUTTER;
        view()
            .w(px(col_w))
            .h(px(360.0))
            .test_id("para-host")
            .children(blocks.into_iter().map(move |b| {
                readwise::ui::reader::notes_margin::render_block_row_with_edge_notes(
                    state,
                    b,
                    &notes,
                    None,
                    0.0,
                    text_w,
                    None,
                    46.0,
                    RibbonDock::SpineRight,
                )
            }))
    }

    let mut cfg = EngineConfig::new(Root::of::<MidlineHarness>());
    cfg.viewport = size(px(460.0), px(400.0));
    let mut app = Headless::start_with_text_engine(cfg, || MultiLineCoreTextSim)
        .expect("start multiline midline harness");

    app.wait_for("id:note-dash-n_last").expect("last-line dash visible");

    // Compute ground-truth line layout from the exact same engine parameters.
    let default_settings = readwise_core::settings::ReaderSettings::default();
    let font_size = default_settings
        .font_size
        .unwrap_or(readwise::palette::DEFAULT_READER_FONT_SIZE);
    let line_h = font_size * default_settings.spacing.plain_line_spacing();
    let text_w = 420.0 - TWO_COL_SPINE_GUTTER;
    let sim_lines = MultiLineCoreTextSim::wrap_lines(PARA_TEXT, text_w, font_size, line_h);
    assert!(
        sim_lines.len() >= 5,
        "test paragraph must wrap to >= 5 lines, got {}",
        sim_lines.len()
    );

    let host = app.screen().layout("id:para-host").unwrap().expect("para-host");
    let first_dash = app.screen().layout("id:note-dash-n_first").unwrap().expect("n_first");
    let mid_a_dash = app.screen().layout("id:note-dash-n_mid_a").unwrap().expect("n_mid_a");
    let mid_b_dash = app.screen().layout("id:note-dash-n_mid_b").unwrap().expect("n_mid_b");
    let last_dash = app.screen().layout("id:note-dash-n_last").unwrap().expect("n_last");

    let expected_mid_for_word = |word: &str| -> f32 {
        let u16_off = PARA_TEXT[..PARA_TEXT.find(word).unwrap()].encode_utf16().count() as u32;
        let line = sim_lines
            .iter()
            .find(|l| l.start <= u16_off && u16_off < l.end)
            .expect("line for word");
        host.bounds.origin.y.0
            + readwise::ui::reader::blocks::text_line_optical_mid_y(line, font_size)
    };

    let dash_center_y = |b: &nsh_core::Bounds<Points>| b.origin.y.0 + b.size.height.0 * 0.5;

    let first_actual = dash_center_y(&first_dash.bounds);
    let first_expected = expected_mid_for_word("reliability");
    assert!(
        (first_actual - first_expected).abs() <= 0.75,
        "first-line dash center ({first_actual:.2}) must match real line optical midline ({first_expected:.2})"
    );

    let last_actual = dash_center_y(&last_dash.bounds);
    let last_expected = expected_mid_for_word("architecture currently supports.");
    assert!(
        (last_actual - last_expected).abs() <= 0.75,
        "last-line dash center ({last_actual:.2}) must match real last-line optical midline ({last_expected:.2})"
    );

    // Mid-paragraph sibling notes on the same real line must share identical Y, 0px gap, and sum to 1.0 (46px)
    let mid_expected = expected_mid_for_word("subtle");
    let mid_a_y = dash_center_y(&mid_a_dash.bounds);
    let mid_b_y = dash_center_y(&mid_b_dash.bounds);
    assert!(
        (mid_a_y - mid_expected).abs() <= 0.75 && (mid_b_y - mid_expected).abs() <= 0.75,
        "sibling notes must align to their real line midline ({mid_expected:.2}): a={mid_a_y:.2}, b={mid_b_y:.2}"
    );
    let mid_a_right = mid_a_dash.bounds.origin.x.0 + mid_a_dash.bounds.size.width.0;
    assert!(
        (mid_a_right - mid_b_dash.bounds.origin.x.0).abs() <= 0.5,
        "clustered sibling dashes must have 0px gap"
    );
    let mid_total_w = mid_a_dash.bounds.size.width.0 + mid_b_dash.bounds.size.width.0;
    let expected_mid: f32 = readwise::ui::reader::notes_margin::compute_normalized_dash_widths(
        &[
            "中段同行短注".chars().count(),
            "中段同一行第二条更长一些的批注内容，用于验证自动合并归一"
                .chars()
                .count(),
        ],
        46.0,
    )
    .iter()
    .sum();
    assert!(
        (mid_total_w - expected_mid).abs() <= 1.0 && mid_total_w <= 46.5,
        "clustered sibling dashes must match harmonized length ({expected_mid:.2}, <= 46px), got {mid_total_w:.2}"
    );
}

#[test]
fn note_review_flow_and_color_filter_with_markdown_export() {
    use nsh_core::element::Root;
    use nsh_core::prelude::*;
    use readwise::state::ReaderPopover;

    #[component]
    fn ReviewFlowHarness() -> impl IntoElement {
        let state = readwise::state::AppState::new();
        // Open sample chapter & seed 3 anchored notes across blocks with distinct ink colors
        // via the real production creation path.
        state.open_sample_chapter();
        state.create_anchored_note_from_composer(
            "first quote".into(),
            "第一条松绿笔记：核心架构原理".into(),
            "jade".into(),
            (1, 0, 1, 14),
        );
        state.create_anchored_note_from_composer(
            "second quote".into(),
            "第二条赭红笔记：待进一步核查边界条件".into(),
            "terracotta".into(),
            (1, 20, 1, 35),
        );
        state.create_anchored_note_from_composer(
            "third quote".into(),
            "第三条松绿笔记：总结性洞察".into(),
            "jade".into(),
            (2, 0, 2, 18),
        );

        view()
            .w(px(960.0))
            .h(px(640.0))
            .child(readwise::ui::reader::reader_page(state))
            .child(
                view()
                    .test_id("start-note-review-btn")
                    .absolute()
                    .top(px(4.0))
                    .right(px(34.0))
                    .w(px(24.0))
                    .h(px(24.0))
                    .on_press(move || {
                        state.step_active_note(1);
                    }),
            )
            .child(
                view()
                    .test_id("open-notes-panel-btn")
                    .absolute()
                    .top(px(4.0))
                    .right(px(4.0))
                    .w(px(24.0))
                    .h(px(24.0))
                    .on_press(move || state.reader_popover.set(ReaderPopover::Notes)),
            )
    }

    let mut cfg = EngineConfig::new(Root::of::<ReviewFlowHarness>());
    cfg.viewport = size(px(960.0), px(640.0));
    let mut app = Headless::start(cfg).expect("start review flow harness");

    // 1. Trigger sequential review flow -> inspector opens on 1/3
    app.wait_for("id:start-note-review-btn").expect("review trigger ready");
    app.press("id:start-note-review-btn").expect("start note review on note 1/3");
    app.wait_for("1/3").expect("inspector shows 1/3 chapter review progress");
    app.wait_for("第一条松绿笔记：核心架构原理").expect("rev-1 body shown");

    // 2. Step sequentially forward via Next button: 1/3 -> 2/3 -> 3/3, then back via Prev: 3/3 -> 2/3
    app.press("id:note-card-next-btn").expect("step to note 2/3");
    app.wait_for("2/3").expect("inspector advances to 2/3");
    app.wait_for("第二条赭红笔记：待进一步核查边界条件").expect("rev-2 body shown");

    app.press("id:note-card-next-btn").expect("step to note 3/3");
    app.wait_for("3/3").expect("inspector advances to 3/3");
    app.wait_for("第三条松绿笔记：总结性洞察").expect("rev-3 body shown");

    app.press("id:note-card-prev-btn").expect("step back to note 2/3");
    app.wait_for("2/3").expect("inspector steps back to 2/3");

    // 3. Open Notes panel -> filter by Jade color -> shows 2/3 count & hides Terracotta note
    app.press("id:note-card-close-btn").expect("close inspector");
    app.press("id:open-notes-panel-btn").expect("open notes panel");
    app.wait_for("id:notes-filter-jade").expect("jade filter pill visible");
    app.press("id:notes-filter-jade").expect("filter notes by jade");
    app.wait_for("彩色短线笔记 (2/3)")
        .expect("filtered header reflects 2 of 3 notes");
    assert!(
        app.screen()
            .layout("第二条赭红笔记：待进一步核查边界条件")
            .unwrap()
            .is_none(),
        "terracotta note must be hidden under jade filter"
    );

    // 4. Click Export Markdown button inside Notes panel
    app.press("id:export-notes-md-btn").expect("export filtered notes as Markdown");
}

#[test]
fn vocab_detail_modal_copies_word_and_aligns_wrapped_pos_gloss_rows() {
    use nsh_core::prelude::*;
    use readwise::state::AppState;
    use readwise_core::vocab::models::VocabBookEntry;

    #[component]
    fn VocabDetailHarness() -> impl IntoElement {
        let state = AppState::new();
        let nod_gloss = "v. 打盹，打瞌睡；上下晃动；（足球中）顶（球）；一时疏忽；点头，点头示意（常用于表示同意、打招呼或示意开始）;; n. 点头，点头同意；被选中，得到许可；打盹；摆动\nv. 点头；打瞌睡；摇动（nod 的过去式）\nadj. 点头的，低垂的；昏昏欲睡的； v. 点头；打盹；摆动（nod 的ing 形式）";
        state.vocab_entries.set(vec![VocabBookEntry {
            lemma: "nod".into(),
            word: "nod".into(),
            gloss: Some(nod_gloss.into()),
            level: Some(1),
            context_sentence: None,
            book_id: None,
            book_title: None,
            status: "learning".into(),
            review_count: 2,
            fsrs_state: 1,
            fsrs_stability: 1.0,
            fsrs_difficulty: 5.0,
            fsrs_due_at: 0,
            fsrs_last_review_at: None,
            fsrs_lapses: 0,
            created_at: 1_798_600_000_000,
            updated_at: 1_798_600_000_000,
        }]);
        state.vocab_menu_lemma.set(Some("nod".into()));

        view()
            .w(px(900.0))
            .h(px(640.0))
            .child(readwise::ui::vocab::vocab_page(state))
            .child(dynamic(move || {
                state.toast.get().map(|t| {
                    text(t.text)
                        .test_id("vocab-toast-msg")
                        .text_size(px(12.0))
                })
            }))
    }

    let mut cfg = EngineConfig::new(nsh_engine::Root::of::<VocabDetailHarness>());
    cfg.viewport = size(px(900.0), px(640.0));
    let mut app = Headless::start(cfg).expect("start vocab detail harness");

    // 1. Option A layout: inline Copy sits right beside the word on row 1 (never between
    //    audio buttons); row 2 holds IPA phonetic + both US (`美`) and UK (`英`) capsules.
    app.wait_for("id:vocab-detail-word")
        .expect("headword visible in vocab detail card");
    app.wait_for("id:vocab-detail-copy-btn")
        .expect("inline copy word button visible beside headword");
    app.wait_for("id:vocab-detail-phonetic")
        .expect("phonetic IPA rendered in vocab detail card");
    app.wait_for("/nɒd/")
        .expect("dictionary phonetic /nɒd/ displayed for nod");
    app.wait_for("id:vocab-detail-speak-us")
        .expect("US pronunciation capsule visible");
    app.wait_for("id:vocab-detail-speak-uk")
        .expect("UK pronunciation capsule visible");

    let word_b = app.screen().layout("id:vocab-detail-word").unwrap().unwrap().bounds;
    let copy_b = app.screen().layout("id:vocab-detail-copy-btn").unwrap().unwrap().bounds;
    let us_b = app.screen().layout("id:vocab-detail-speak-us").unwrap().unwrap().bounds;
    let uk_b = app.screen().layout("id:vocab-detail-speak-uk").unwrap().unwrap().bounds;
    assert!(
        copy_b.origin.x.0 >= word_b.right().0 && (copy_b.origin.y.0 - word_b.origin.y.0).abs() <= 10.0,
        "copy button must sit directly beside headword on row 1: word={word_b:?}, copy={copy_b:?}"
    );
    assert!(
        us_b.origin.y.0 > word_b.bottom().0
            && (us_b.origin.y.0 - uk_b.origin.y.0).abs() <= 2.0
            && uk_b.origin.x.0 > us_b.right().0,
        "US and UK pronunciation capsules must sit side-by-side on row 2 below headword: us={us_b:?}, uk={uk_b:?}"
    );

    app.press("id:vocab-detail-copy-btn")
        .expect("click copy word icon button");
    app.wait_for("id:vocab-toast-msg")
        .expect("copied toast shown after clicking copy icon");

    // 2. Every POS section renders on its own vertically stacked row (5 distinct rows for `nod`).
    let mut prev_bottom = 0.0_f32;
    let mut shared_meaning_x: Option<f32> = None;
    for i in 0..5 {
        let pos_id = format!("id:vocab-gloss-pos-{i}");
        let mean_id = format!("id:vocab-gloss-meaning-{i}");
        let row_id = format!("id:vocab-gloss-row-{i}");
        let pos_b = app
            .screen()
            .layout(&pos_id)
            .unwrap()
            .unwrap_or_else(|| panic!("missing POS label {pos_id}"))
            .bounds;
        let mean_b = app
            .screen()
            .layout(&mean_id)
            .unwrap()
            .unwrap_or_else(|| panic!("missing meaning text {mean_id}"))
            .bounds;
        let row_b = app
            .screen()
            .layout(&row_id)
            .unwrap()
            .unwrap_or_else(|| panic!("missing gloss row {row_id}"))
            .bounds;

        if i > 0 {
            assert!(
                row_b.origin.y.0 >= prev_bottom - 0.5,
                "POS row {i} must start on a new line below row {}: prev_bottom={prev_bottom:.1}, row_y={:.1}",
                i - 1,
                row_b.origin.y.0
            );
        }
        prev_bottom = row_b.bottom().0;

        // Meaning column starts strictly to the right of the POS column so wrapped lines
        // hang-indent aligned cleanly after `v.` / `n.` / `adj.`.
        assert!(
            mean_b.origin.x.0 >= pos_b.origin.x.0 + 42.0,
            "row {i} meaning x ({:.1}) must sit to the right of POS label x ({:.1})",
            mean_b.origin.x.0,
            pos_b.origin.x.0
        );
        if let Some(expected_x) = shared_meaning_x {
            assert!(
                (mean_b.origin.x.0 - expected_x).abs() <= 0.5,
                "all POS meaning columns must align on the same vertical spine: row {i} x={:.1}, expected={expected_x:.1}",
                mean_b.origin.x.0
            );
        } else {
            shared_meaning_x = Some(mean_b.origin.x.0);
        }
    }

    // Verify first row actually wrapped onto multiple lines while keeping its left edge aligned.
    let first_mean = app
        .screen()
        .layout("id:vocab-gloss-meaning-0")
        .unwrap()
        .unwrap()
        .bounds;
    assert!(
        first_mean.size.height.0 >= 38.0,
        "first verbose `v.` meaning should wrap cleanly onto >= 2 lines inside the hanging column: {first_mean:?}"
    );
}

#[test]
fn grid_book_cards_align_reading_status_baseline_across_varying_title_lengths() {
    use nsh_core::prelude::*;
    use readwise::state::AppState;
    use readwise_core::books::models::BookShelfItem;
    use readwise_core::settings::LibraryViewMode;

    #[component]
    fn GridAlignHarness() -> impl IntoElement {
        let state = AppState::new();
        state.settings.update(|s| {
            s.library_view_mode = LibraryViewMode::Grid;
        });
        let make_book = |id: &str, title: &str, author: &str, pct: i64| BookShelfItem {
            id: id.into(),
            title: title.into(),
            author: author.into(),
            cover_abs_path: None,
            file_abs_path: format!("{id}.epub"),
            status: "reading".into(),
            progress_current: pct,
            progress_total: 100,
            last_read_at: Some(1_798_600_000_000),
            want_to_read: false,
            tags: Vec::new(),
            created_at: 1_798_600_000_000,
        };
        state.shelf.set(vec![
            make_book(
                "b-long",
                "Designing Data-Intensive Applications: Big Ideas Behind Reliable Systems",
                "Martin Kleppmann",
                33,
            ),
            make_book("b-short", "Dune", "", 56),
        ]);

        view()
            .w(px(960.0))
            .h(px(520.0))
            .child(readwise::ui::library::library_page(state))
    }

    let mut cfg = EngineConfig::new(nsh_engine::Root::of::<GridAlignHarness>());
    cfg.viewport = size(px(960.0), px(520.0));
    let mut app = Headless::start(cfg).expect("start grid align harness");

    app.wait_for("id:grid-card-status-b-long").unwrap();
    app.wait_for("id:grid-card-status-b-short").unwrap();

    let long_status = app
        .screen()
        .layout("id:grid-card-status-b-long")
        .unwrap()
        .expect("long title card status row")
        .bounds;
    let short_status = app
        .screen()
        .layout("id:grid-card-status-b-short")
        .unwrap()
        .expect("short title card status row")
        .bounds;

    assert!(
        (long_status.origin.y.0 - short_status.origin.y.0).abs() <= 0.5,
        "grid card reading status rows in the same row must align on the exact same baseline: long={long_status:?}, short={short_status:?}"
    );
}

#[test]
fn custom_theme_studio_option_a_split_atelier_layout_and_interactions() {
    use nsh_core::prelude::*;
    use readwise::state::AppState;

    #[component]
    fn ThemeStudioHarness() -> impl IntoElement {
        let state = AppState::new();
        view()
            .w(px(1120.0))
            .h(px(760.0))
            .child(readwise::ui::themes::themes_page(state))
    }

    let mut cfg = EngineConfig::new(nsh_engine::Root::of::<ThemeStudioHarness>());
    cfg.viewport = size(px(1120.0), px(760.0));
    let mut app = Headless::start(cfg).expect("start theme studio harness");

    app.wait_for("自定义工坊").expect("themes filter tabs visible");
    app.press("自定义工坊").expect("open custom theme studio tab");
    app.wait_for("自定义主题工坊").expect("studio heading visible");
    app.wait_for("保存并收藏").expect("save button visible");
    app.wait_for("id:theme-studio-preview")
        .expect("interactive book specimen visible");
    app.wait_for("id:hsl-slider-h")
        .expect("HSL hue slider visible");
    app.wait_for("id:hsl-slider-s")
        .expect("HSL saturation slider visible");
    app.wait_for("id:hsl-slider-l")
        .expect("HSL lightness slider visible");

    // Verify all disliked legacy elements are gone
    assert!(
        app.screen().layout("整页试色").unwrap().is_none(),
        "removed live-preview button must not appear"
    );
    assert!(
        app.screen().layout("当前分组暂无主题").unwrap().is_none(),
        "empty custom-group banner must not appear above studio"
    );

    // Verify desktop Option A 2-column split: preview sits cleanly to the left of right-hand controls
    let preview_b = app
        .screen()
        .layout("id:theme-studio-preview")
        .unwrap()
        .expect("preview bounds")
        .bounds;
    let slot_b = app
        .screen()
        .layout("id:theme-slot-surface")
        .unwrap()
        .expect("slot pill bounds")
        .bounds;
    assert!(
        preview_b.origin.x.0 + preview_b.size.width.0 <= slot_b.origin.x.0 + 1.0,
        "left specimen preview ({preview_b:?}) must sit to the left of right controls ({slot_b:?}) on desktop"
    );

    // Verify clicking elements inside the book specimen directly switches the active slot
    app.press("id:preview-token-accent")
        .expect("press chapter eyebrow accent token");
    app.wait_for("当前：强调主色")
        .expect("accent slot selected via preview click");

    app.press("id:preview-token-gloss")
        .expect("press ruby gloss token");
    app.wait_for("当前：注音字色")
        .expect("gloss slot selected via preview click");

    // Verify optional slot reveals "恢复随正文默认" clear action and swatch click updates hex
    app.press("id:theme-slot-word-color")
        .expect("select word color slot");
    app.wait_for("当前：词字色").expect("word color slot active");
    app.wait_for("id:theme-slot-clear")
        .expect("optional slot clear action visible");

    app.press("id:trad-swatch-0")
        .expect("apply first traditional swatch");
    app.press("id:theme-slot-clear")
        .expect("clear optional word color back to default");
}
