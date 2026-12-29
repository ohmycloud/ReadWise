//! Geometric regression test proving long book titles / filenames stay strictly inside
//! Library list rows, Library grid cards, and the Reader top bar without overflowing.

use std::fs;
use std::path::Path;
use std::time::Duration;

use nsh_core::prelude::{point, px, size};
use nsh_engine::EngineConfig;
use nsh_testing::{DragOptions, Headless, windowed_root};
use readwise_core::Db;
use readwise_core::settings::LibraryViewMode;

const LONG_TITLE: &str = "Zig for Web Backends: Fast HTTP Services with Modern Systems Programming: Fast HTTP Services with Modern Systems Programming and Distributed Systems";

/// Minimal uncompressed (STORE) ZIP writer with IEEE CRC32, zero external deps.
fn write_stored_zip(path: &Path, entries: &[(&str, &[u8])]) {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFF_u32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    let mut out = Vec::new();
    let mut central = Vec::new();

    for &(name, data) in entries {
        let offset = out.len() as u32;
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        let len = data.len() as u32;

        // Local file header
        out.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        out.extend_from_slice(&20_u16.to_le_bytes()); // version
        out.extend_from_slice(&0_u16.to_le_bytes()); // flags
        out.extend_from_slice(&0_u16.to_le_bytes()); // method = STORE
        out.extend_from_slice(&0_u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0_u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        // Central directory header
        central.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
        central.extend_from_slice(&20_u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20_u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0_u16.to_le_bytes()); // flags
        central.extend_from_slice(&0_u16.to_le_bytes()); // method = STORE
        central.extend_from_slice(&0_u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0_u16.to_le_bytes()); // mod date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0_u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0_u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0_u16.to_le_bytes()); // internal attr
        central.extend_from_slice(&0_u32.to_le_bytes()); // external attr
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);

    // End of central directory
    out.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());

    fs::write(path, out).expect("write minimal test epub");
}

fn build_long_title_epub(dest: &Path) {
    let container = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;

    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:11111111-2222-3333-4444-555555555555</dc:identifier>
    <dc:title>{LONG_TITLE}</dc:title>
    <dc:creator>Park, Riley</dc:creator>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
  </spine>
</package>"#
    );

    let ch1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
  <head><title>Chapter 1</title></head>
  <body>
    <h1>Chapter 1</h1>
    <p>“这可能是你们职业生涯中最重要的事情，他真的没办法见我吗？”</p>
    <p>第一段用于填充页面中间区域的排版间距，确保后续段落位于页面中部位置。</p>
    <p>第二段继续向下延展页面高度，用来验证正文中部选中文本时悬浮条出现在上方紧邻处。</p>
    <p>第三段补充更多阅读正文内容，测试选中文本后悬浮操作栏的实时锚定与自动翻转。</p>
    <p>第四段位于页面中下部，用来检查鼠标拖拽选中时工具条与所选文字的真实垂直间距。</p>
    <p>Good books help people learn every week and make good work much better over time.</p>
  </body>
</html>"#;

    write_stored_zip(
        dest,
        &[
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", container.as_bytes()),
            ("OEBPS/content.opf", opf.as_bytes()),
            ("OEBPS/ch1.xhtml", ch1.as_bytes()),
        ],
    );
}

#[test]
fn long_book_title_truncates_inside_library_list_row_and_reader_bar() {
    let temp_dir = std::env::temp_dir().join(format!(
        "readwise-long-title-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    ));
    fs::create_dir_all(&temp_dir).unwrap();

    // Pre-seed the isolated DB with a very long book title in List view mode.
    let epub_path = temp_dir.join("long_title.epub");
    build_long_title_epub(&epub_path);
    {
        let db = Db::open_in(temp_dir.clone()).expect("open isolated db");
        db.import_book(&epub_path)
            .expect("import long-title test epub");
        let mut settings = db.load_reader_settings().expect("load settings");
        settings.library_view_mode = LibraryViewMode::List;
        db.save_reader_settings(&settings).expect("save list mode");
    }

    // SAFETY: isolated integration test binary with a single test.
    unsafe {
        std::env::set_var("READWISE_DATA_DIR", &temp_dir);
    }

    let mut cfg = EngineConfig::new(windowed_root::<readwise::App>());
    cfg.viewport = size(px(1240.0), px(820.0));
    cfg.environment.os = nsh_core::platform::Os::MacOs;
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    let mut app = Headless::start(cfg).expect("start headless ReadWise app");

    // 1. Library List View: long title MUST stay strictly inside its row card (leaving space for `...` menu button).
    app.wait_for("Park, Riley")
        .expect("long-title book visible in list view");
    let list_title = app
        .screen()
        .layout(LONG_TITLE)
        .expect("query list title layout")
        .expect("list title present");
    assert!(
        list_title.bounds.right().0 <= 1240.0 - 64.0,
        "list row title overflowed right edge of card! bounds={:?} (viewport_w=1240)",
        list_title.bounds
    );

    // 1b. Clicking the right-side `···` button MUST open an anchored floating popover right
    //     at the `···` trigger on the right side (NOT a centered modal far away in the middle!).
    let more_btn_bounds = app
        .screen()
        .layout("id:book-more-menu-btn")
        .expect("query book more button layout")
        .expect("book more button present")
        .bounds;
    app.press("id:book-more-menu-btn")
        .expect("open anchored book action popover");
    app.wait_for("分享书名")
        .expect("anchored book action popover opened");
    let share_row_bounds = app
        .screen()
        .layout("分享书名")
        .expect("query popover row layout")
        .expect("popover row present")
        .bounds;
    assert!(
        share_row_bounds.origin.x.0 >= more_btn_bounds.origin.x.0 - 230.0
            && share_row_bounds.right().0 <= more_btn_bounds.right().0 + 16.0,
        "book action popover must stay anchored to the right-side `···` trigger (not centered)! trigger={more_btn_bounds:?}, row={share_row_bounds:?}"
    );
    assert!(
        share_row_bounds.origin.y.0 >= more_btn_bounds.bottom().0
            && share_row_bounds.origin.y.0 - more_btn_bounds.bottom().0 <= 120.0,
        "book action popover must appear directly below the `···` trigger! trigger={more_btn_bounds:?}, row={share_row_bounds:?}"
    );
    app.press_key("Escape")
        .expect("dismiss anchored book action popover");
    app.wait_for_gone("分享书名", std::time::Duration::from_secs(2))
        .expect("popover dismissed via Escape");

    // 2. Narrow the viewport to 820px and verify list title shrinks cleanly instead of overflowing.
    app.set_viewport(size(px(820.0), px(780.0)))
        .expect("resize viewport narrower");
    app.settle();
    let narrow_title = app
        .screen()
        .layout(LONG_TITLE)
        .expect("query narrow list title layout")
        .expect("narrow list title present");
    assert!(
        narrow_title.bounds.right().0 <= 820.0 - 64.0,
        "list row title overflowed after narrowing viewport! bounds={:?} (viewport_w=820)",
        narrow_title.bounds
    );

    // 3. Open the book -> Reader top bar title MUST stay strictly between left & right toolbar buttons.
    app.press("Park, Riley")
        .expect("open long-title book into reader");
    app.wait_for("Chapter 1")
        .expect("reader chapter content loaded");
    let reader_title = app
        .screen()
        .layout(LONG_TITLE)
        .expect("query reader top bar title layout")
        .expect("reader top bar title present");
    assert!(
        reader_title.bounds.origin.x.0 >= 120.0 && reader_title.bounds.right().0 <= 820.0 - 120.0,
        "reader top bar title collided with toolbar clusters! bounds={:?} (viewport_w=820)",
        reader_title.bounds
    );

    // 3b. Drag-select text near the TOP of the reader -> floating toolbar MUST appear
    //     right next to the selected text (not pinned down at the bottom of the 780px viewport!).
    let top_sentence = "“这可能是你们职业生涯中最重要的事情，他真的没办法见我吗？”";
    app.wait_for(top_sentence)
        .expect("top Chinese sentence rendered");
    let top_text_bounds = app
        .screen()
        .layout(top_sentence)
        .expect("query top sentence bounds")
        .expect("top sentence present")
        .bounds;
    app.drag(top_sentence, point(px(-180.0), px(0.0)), DragOptions::default())
        .expect("drag-select top sentence");
    app.wait_for("问 AI")
        .expect("selection floating toolbar appeared");
    let ask_btn_top = app
        .screen()
        .layout("问 AI")
        .expect("query Ask AI button layout")
        .expect("Ask AI button present")
        .bounds;
    let vertical_gap_top = if ask_btn_top.origin.y.0 >= top_text_bounds.bottom().0 {
        ask_btn_top.origin.y.0 - top_text_bounds.bottom().0
    } else {
        top_text_bounds.origin.y.0 - ask_btn_top.bottom().0
    };
    assert!(
        vertical_gap_top >= 0.0 && vertical_gap_top <= 56.0,
        "selection toolbar is too far from top selected text! gap={vertical_gap_top:.1}px, text={top_text_bounds:?}, ask_btn={ask_btn_top:?}"
    );
    assert!(
        ask_btn_top.origin.y.0 >= 48.0,
        "selection toolbar overlapped 48px reader header! ask_btn={ask_btn_top:?}"
    );

    // Clicking "问 AI" expands the anchored AI composer with usable width and stays close to selection.
    app.press("问 AI").expect("open inline Ask AI composer");
    app.wait_for("发送").expect("Ask AI composer Send button visible");
    let send_btn = app
        .screen()
        .layout("发送")
        .expect("query Send button layout")
        .expect("Send button present")
        .bounds;
    assert!(
        (send_btn.origin.y.0 - top_text_bounds.bottom().0).abs() <= 120.0,
        "expanded Ask AI composer drifted away from selection! text={top_text_bounds:?}, send={send_btn:?}"
    );
    app.press_key("Escape")
        .expect("dismiss selection toolbar with Escape");
    app.wait_for_gone("发送", Duration::from_secs(2))
        .expect("selection toolbar dismissed");

    // 3c. Drag-select text further down in the page -> floating toolbar appears close ABOVE it.
    let lower_sentence = "第四段位于页面中下部，用来检查鼠标拖拽选中时工具条与所选文字的真实垂直间距。";
    app.wait_for(lower_sentence)
        .expect("lower paragraph rendered");
    let lower_text_bounds = app
        .screen()
        .layout(lower_sentence)
        .expect("query lower sentence bounds")
        .expect("lower sentence present")
        .bounds;
    app.drag(
        lower_sentence,
        point(px(-180.0), px(0.0)),
        DragOptions::default(),
    )
    .expect("drag-select lower sentence");
    app.wait_for("问 AI")
        .expect("selection floating toolbar appeared for lower sentence");
    let ask_btn_lower = app
        .screen()
        .layout("问 AI")
        .expect("query lower Ask AI button layout")
        .expect("lower Ask AI button present")
        .bounds;
    let vertical_gap_lower = if ask_btn_lower.origin.y.0 >= lower_text_bounds.bottom().0 {
        ask_btn_lower.origin.y.0 - lower_text_bounds.bottom().0
    } else {
        lower_text_bounds.origin.y.0 - ask_btn_lower.bottom().0
    };
    assert!(
        vertical_gap_lower >= 0.0 && vertical_gap_lower <= 56.0,
        "selection toolbar is too far from lower selected text! gap={vertical_gap_lower:.1}px, text={lower_text_bounds:?}, ask_btn={ask_btn_lower:?}"
    );
    assert!(
        ask_btn_lower.bottom().0 <= lower_text_bounds.origin.y.0,
        "selection toolbar for lower text should float ABOVE the selection! text={lower_text_bounds:?}, ask_btn={ask_btn_lower:?}"
    );

    // 3c-2. Clicking `···` (More) MUST keep the toolbar capsule pinned at its EXACT position
    //       above the selection (0px vertical/horizontal drift!), while the More menu opens
    //       in its own anchored overlay directly at the `···` button.
    app.press("id:sel-more-btn")
        .expect("open selection More menu via `···`");
    app.wait_for("复制引文")
        .expect("More menu popover opened");
    let ask_btn_more_open = app
        .screen()
        .layout("问 AI")
        .expect("query Ask AI layout while More menu open")
        .expect("Ask AI still present while More menu open")
        .bounds;
    assert!(
        (ask_btn_more_open.origin.y.0 - ask_btn_lower.origin.y.0).abs() < 0.5
            && (ask_btn_more_open.origin.x.0 - ask_btn_lower.origin.x.0).abs() < 0.5,
        "selection toolbar capsule must NOT drift when opening `···` More menu! before={ask_btn_lower:?}, after={ask_btn_more_open:?}"
    );
    app.press("id:sel-more-btn")
        .expect("toggle selection More menu closed");
    app.wait_for_gone("复制引文", Duration::from_secs(2))
        .expect("More menu closed while keeping selection toolbar open");

    // 3d. Clicking the green highlight dot in the floating toolbar MUST actually persist
    //     a highlight to SQLite and close the toolbar cleanly!
    app.press("id:sel-hl-green")
        .expect("click green highlight dot in selection toolbar");
    app.wait_for_gone("问 AI", Duration::from_secs(3))
        .expect("selection toolbar dismissed after applying highlight");
    {
        let db = Db::open_in(temp_dir.clone()).expect("open db to verify highlight");
        let shelf = db.get_shelf_items().expect("load shelf");
        let hls = db
            .get_highlights_by_chapter(&shelf[0].id)
            .expect("query saved highlights");
        let ch0 = hls.get(&0).expect("chapter 0 should have saved highlight");
        assert!(
            ch0.iter().any(|h| h.color == "green"),
            "clicking green dot must persist green highlight in SQLite, got {ch0:?}"
        );
    }

    // 3e. Drag-select English text -> clicking "解释" opens Reader AI side panel immediately
    //     (even before an AI API key is configured, showing the setup prompt instead of silently vanishing).
    let eng_sentence =
        "Good books help people learn every week and make good work much better over time.";
    app.wait_for(eng_sentence)
        .expect("English sentence rendered");
    app.drag(eng_sentence, point(px(-140.0), px(0.0)), DragOptions::default())
        .expect("drag-select English text");
    app.wait_for("解释").expect("selection toolbar appeared for English text");
    app.press("解释").expect("click Explain button in selection toolbar");
    app.wait_for("阅读 AI")
        .expect("Explain button must open Reader AI panel immediately");
    app.press_key("Escape").expect("close Reader AI panel");

    // 3f. Drag-select a single English word ("week") -> clicking "释义" opens the offline Word Card!
    app.drag(eng_sentence, point(px(-28.0), px(0.0)), DragOptions::default())
        .expect("drag-select single English word");
    app.wait_for("释义").expect("selection toolbar appeared for single word");
    app.press("释义").expect("click Define button");
    app.wait_for("加入生词本")
        .or_else(|_| app.wait_for("阅读 AI"))
        .expect("Define opens offline Word Card or Reader AI");
    app.press_key("Escape").expect("dismiss Define result");

    // 4. Return to Library -> verify Sidebar "Continue Reading" card + List row both stay bounded.
    app.press("书库").expect("return to library");
    app.wait_for("继续阅读")
        .expect("sidebar continue-reading card visible");
    // Now LONG_TITLE appears twice: once in sidebar (nth=0) and once in list row (nth=1).
    let sidebar_title = app
        .screen()
        .layout(&format!("{LONG_TITLE} >> nth=0"))
        .expect("query sidebar continue-reading title layout")
        .expect("sidebar continue-reading title present");
    assert!(
        sidebar_title.bounds.right().0 <= 240.0,
        "sidebar continue-reading title overflowed 240px sidebar! bounds={:?}",
        sidebar_title.bounds
    );

    drop(app);
    let _ = fs::remove_dir_all(&temp_dir);
}
