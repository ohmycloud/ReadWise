//! End-to-end headless Android Material Design 3 (Option A: Warm Editorial M3) regression test.
//! Verifies full-width M3 Navigation Bar geometry, M3 Search Bar + Filter Chips + Extended FAB,
//! M3 Reader Top App Bar, M3 `aA` & Tools & Word Card Modal Bottom Sheets, Statistics, and Profile.

use std::time::Duration;

use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::{px, size};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};

#[test]
fn android_m3_warm_editorial_navigation_fab_and_bottom_sheets() {
    let temp_dir = std::env::temp_dir().join(format!(
        "readwise-android-m3-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    ));
    std::fs::create_dir_all(&temp_dir).unwrap();
    // SAFETY: isolated integration test binary with a single test.
    unsafe {
        std::env::set_var("READWISE_DATA_DIR", &temp_dir);
    }

    let mut cfg = EngineConfig::new(windowed_root::<readwise::App>());
    cfg.viewport = size(px(412.0), px(915.0));
    cfg.environment.os = Os::Android;
    cfg.environment.idiom = Idiom::Phone;
    let mut app = Headless::start(cfg).expect("start headless Android M3 ReadWise app");

    // 1. Verify standard full-width M3 Navigation Bar at bottom of 412x915 phone screen
    app.wait_for("id:m3-nav-bar")
        .expect("M3 full-width navigation bar rendered");
    let nav_bounds = app
        .screen()
        .layout("id:m3-nav-bar")
        .expect("query M3 nav bar")
        .expect("M3 nav bar present")
        .bounds;
    assert!(
        nav_bounds.size.width.0 >= 410.0 && nav_bounds.bottom().0 >= 910.0,
        "M3 navigation bar must span full phone width at bottom: {nav_bounds:?}"
    );
    for tab_id in [
        "id:m3-nav-reader",
        "id:m3-nav-library",
        "id:m3-nav-vocab",
        "id:m3-nav-stats",
        "id:m3-nav-profile",
    ] {
        let b = app
            .screen()
            .layout(tab_id)
            .expect("query M3 nav tab")
            .unwrap_or_else(|| panic!("missing M3 nav tab {tab_id}"))
            .bounds;
        assert!(
            b.origin.y.0 >= nav_bounds.origin.y.0 - 1.0 && b.size.width.0 >= 70.0,
            "M3 nav tab {tab_id} must sit cleanly inside full-width bottom bar: {b:?}"
        );
    }

    // 2. Verify M3 Filter Chips + Extended FAB (`+ 导入`) floating cleanly ABOVE nav bar
    app.wait_for("欲读").expect("M3 filter chip 欲读 visible");
    app.wait_for("已读完").expect("M3 filter chip 已读完 visible");
    let fab_bounds = app
        .screen()
        .layout("id:m3-library-fab")
        .expect("query M3 Extended FAB")
        .expect("M3 Extended FAB present")
        .bounds;
    assert!(
        fab_bounds.bottom().0 <= nav_bounds.origin.y.0 - 8.0
            && fab_bounds.right().0 <= 412.0 - 8.0,
        "M3 Extended FAB must float cleanly above bottom nav bar: fab={fab_bounds:?}, nav={nav_bounds:?}"
    );

    // 3. Open Import M3 Bottom Sheet from Extended FAB and dismiss cleanly
    app.press("id:m3-library-fab")
        .expect("tap M3 Extended FAB");
    app.wait_for("局域网传书")
        .expect("M3 import bottom sheet opened");
    app.press_key("Escape").expect("dismiss import bottom sheet");
    app.wait_for_gone("局域网传书", Duration::from_secs(2))
        .expect("import bottom sheet dismissed");

    // 4. Switch to Statistics directly from M3 bottom nav bar
    app.press("id:m3-nav-stats").expect("tap M3 Statistics tab");
    app.wait_for("阅读统计").expect("Statistics page opened");
    app.wait_for("词汇学习分布")
        .expect("Vocabulary distribution histogram visible on mobile");

    // 5. Switch to Profile -> Settings -> Open Sample Chapter
    app.press("id:m3-nav-profile").expect("tap M3 Profile tab");
    app.wait_for("设置").expect("Profile shows Settings row");
    app.press("设置").expect("open Settings from Profile");
    app.wait_for("打开示例章节")
        .expect("Sample chapter button visible in Settings");
    app.press("打开示例章节")
        .expect("open sample chapter in M3 Reader");

    // 6. Verify clean M3 Reader Top App Bar & bottom-docked M3 Word Card Sheet
    app.wait_for("id:m3-reader-top-bar")
        .expect("M3 Reader top app bar visible");
    app.wait_for("taciturn").expect("ruby word visible in Reader");
    app.press("taciturn").expect("tap ruby word taciturn");
    app.wait_for("标为已认识")
        .expect("M3 word card bottom sheet opened");
    let known_btn = app
        .screen()
        .layout("标为已认识")
        .expect("query word card primary button")
        .expect("word card primary button present")
        .bounds;
    assert!(
        known_btn.origin.y.0 >= 420.0,
        "M3 word card should present as a bottom sheet in the lower viewport half: {known_btn:?}"
    );
    app.press_key("Escape")
        .expect("dismiss M3 word card bottom sheet");
    app.wait_for_gone("标为已认识", Duration::from_secs(2))
        .expect("word card bottom sheet closed");

    // 7. Open M3 `aA` Reading Settings Bottom Sheet
    app.press("id:m3-reader-aa-btn")
        .expect("tap M3 aA toolbar button");
    app.wait_for("阅读设置")
        .expect("M3 aA bottom sheet opened");
    let sheet_title = app
        .screen()
        .layout("阅读设置")
        .expect("query aA bottom sheet title")
        .expect("aA bottom sheet title present")
        .bounds;
    assert!(
        sheet_title.origin.y.0 >= 200.0,
        "M3 aA settings should dock from bottom rather than desktop top-right: {sheet_title:?}"
    );
    app.press_key("Escape").expect("dismiss aA bottom sheet");
    app.wait_for_gone("阅读设置", Duration::from_secs(2))
        .expect("aA bottom sheet closed");

    // 8. Open M3 `⋮` Reader Tools Bottom Sheet
    app.press("id:m3-reader-tools-btn")
        .expect("tap M3 reader tools overflow button");
    app.wait_for("阅读工具")
        .expect("M3 Reader Tools bottom sheet opened");
    app.wait_for("目录").expect("TOC tile visible in Tools sheet");
    app.wait_for("阅读 AI")
        .expect("Reader AI tile visible in Tools sheet");
    app.press("目录")
        .expect("transition directly from Tools sheet to TOC sheet");
    app.wait_for("第一章 山月大记 · Sample Chapter")
        .expect("TOC sheet rendered chapters");
    app.press_key("Escape").expect("dismiss TOC sheet");

    // 9. Back arrow returns cleanly to M3 Library with bottom nav restored
    app.press("id:m3-reader-back-btn")
        .expect("tap M3 back arrow");
    app.wait_for("id:m3-nav-bar")
        .expect("M3 bottom navigation bar restored after leaving Reader");

    drop(app);
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn android_m3_selection_toolbar_stays_near_text_and_fits_phone_width() {
    use nsh_core::prelude::*;
    use readwise::state::{AppState, ReaderSelectionState};

    #[component]
    fn MobileSelectionHarness() -> impl IntoElement {
        let state = AppState::new();
        let selection_key = computed(move || {
            state
                .selection
                .get()
                .map(|s| (s.block_index, s.start_char, s.end_char, s.page_bounds.is_some()))
        });

        view()
            .w(px(360.0))
            .h(px(800.0))
            .p(px(12.0))
            .gap(px(8.0))
            .child(
                view()
                    .test_id("sim-select-upper")
                    .h(px(32.0))
                    .on_press(move || {
                        state.selection.set(Some(ReaderSelectionState {
                            text: "autonomous".into(),
                            block_index: 0,
                            start_char: 108,
                            end_char: 118,
                            context: "reduced toil, and autonomous execution.".into(),
                            page_bounds: Some(Bounds {
                                origin: point(px(140.0), px(160.0)),
                                size: size(px(95.0), px(28.0)),
                            }),
                            ai_mode: false,
                            more_open: false,
                            ai_input: String::new(),
                        }));
                    })
                    .child(text("select-upper")),
            )
            .child(
                view()
                    .test_id("sim-select-bottom")
                    .h(px(32.0))
                    .on_press(move || {
                        state.selection.set(Some(ReaderSelectionState {
                            text: "architecture".into(),
                            block_index: 3,
                            start_char: 10,
                            end_char: 22,
                            context: "the system architecture stays reliable.".into(),
                            page_bounds: Some(Bounds {
                                origin: point(px(120.0), px(690.0)),
                                size: size(px(110.0), px(28.0)),
                            }),
                            ai_mode: false,
                            more_open: false,
                            ai_input: String::new(),
                        }));
                    })
                    .child(text("select-bottom")),
            )
            .child(dynamic(move || {
                selection_key
                    .get()
                    .map(|_| readwise::ui::reader::popovers::selection_toolbar_overlay(state))
            }))
    }

    let mut cfg = EngineConfig::new(nsh_engine::Root::of::<MobileSelectionHarness>());
    cfg.viewport = size(px(360.0), px(800.0));
    cfg.environment.os = Os::Android;
    cfg.environment.idiom = Idiom::Phone;
    let mut app = Headless::start(cfg).expect("start mobile selection harness");

    // 1. Trigger selection near upper-third (like "autonomous" in real Android screenshot)
    app.wait_for("id:sim-select-upper").unwrap();
    app.press("id:sim-select-upper").unwrap();
    app.wait_for("id:sel-toolbar-card")
        .expect("mobile selection toolbar mounted");

    let card = app
        .screen()
        .layout("id:sel-toolbar-card")
        .unwrap()
        .expect("toolbar card bounds")
        .bounds;

    // Must float right below the selection handles (y ≈ 188 + 30 = 218), NOT pinned at bottom (y > 600)!
    assert!(
        card.origin.y.0 >= 208.0 && card.origin.y.0 <= 250.0,
        "mobile selection toolbar must sit directly below 'autonomous' handles (~218dp), got {card:?}"
    );
    // Card width must fit strictly inside the 360dp phone screen with side margins.
    assert!(
        card.origin.x.0 >= 8.0 && card.right().0 <= 352.0,
        "mobile selection toolbar card must not overflow 360dp screen: {card:?}"
    );

    // Every single action button & highlight swatch must be 100% visible inside [0, 360].
    let all_buttons = [
        "id:sel-ask-ai-btn",
        "id:sel-explain-btn",
        "id:sel-define-btn",
        "id:sel-more-btn",
        "id:sel-highlight-toggle-btn",
        "id:sel-hl-yellow",
        "id:sel-hl-green",
        "id:sel-hl-blue",
        "id:sel-hl-pink",
        "id:sel-note-btn",
    ];
    for tid in all_buttons {
        let b = app
            .screen()
            .layout(tid)
            .unwrap()
            .unwrap_or_else(|| panic!("missing toolbar button {tid}"))
            .bounds;
        assert!(
            b.origin.x.0 >= 0.0 && b.right().0 <= 360.0 && b.size.width.0 >= 24.0,
            "toolbar button {tid} overflowed or collapsed on 360dp screen: {b:?}"
        );
    }

    // Verify compact 2-row layout: Row 1 (Ask AI) sits cleanly above Row 2 (Highlight swatches & Note).
    let ask_b = app.screen().layout("id:sel-ask-ai-btn").unwrap().unwrap().bounds;
    let note_b = app.screen().layout("id:sel-note-btn").unwrap().unwrap().bounds;
    assert!(
        note_b.origin.y.0 > ask_b.origin.y.0 + 28.0,
        "mobile toolbar should stack into 2 rows (ask={ask_b:?}, note={note_b:?})"
    );

    // 2. Ask AI composer mode must also fit cleanly inside 360dp screen.
    app.press("id:sel-ask-ai-btn").unwrap();
    app.wait_for("返回").expect("Ask AI mode opened");
    let ai_card = app
        .screen()
        .layout("id:sel-toolbar-card")
        .unwrap()
        .expect("Ask AI card bounds")
        .bounds;
    assert!(
        ai_card.origin.x.0 >= 4.0 && ai_card.right().0 <= 356.0,
        "Ask AI composer must not overflow 360dp screen: {ai_card:?}"
    );
    app.press("返回").unwrap();
    app.wait_for("id:sel-more-btn").unwrap();

    // 3. Expanding `···` More menu must stay inside 360dp screen without shifting the toolbar.
    app.press("id:sel-more-btn").unwrap();
    app.wait_for("复制").expect("More menu opened");
    let card_after_more = app
        .screen()
        .layout("id:sel-toolbar-card")
        .unwrap()
        .unwrap()
        .bounds;
    assert!(
        (card_after_more.origin.y.0 - card.origin.y.0).abs() <= 1.0,
        "opening More menu must not shift mobile toolbar position: before={card:?}, after={card_after_more:?}"
    );
    let copy_item = app.screen().layout("复制").unwrap().unwrap().bounds;
    assert!(
        copy_item.origin.x.0 >= 0.0 && copy_item.right().0 <= 360.0,
        "More menu item must fit inside 360dp screen: {copy_item:?}"
    );
    app.press_key("Escape").unwrap();

    // 4. Selecting text near the bottom of the phone screen must flip ABOVE the selection
    //    with extra vertical clearance for Android's native Copy / Share bar.
    app.press("id:sim-select-bottom").unwrap();
    app.wait_for("id:sel-toolbar-card").unwrap();
    let bottom_card = app
        .screen()
        .layout("id:sel-toolbar-card")
        .unwrap()
        .unwrap()
        .bounds;
    assert!(
        bottom_card.bottom().0 <= 690.0 - 50.0 && bottom_card.origin.y.0 >= 420.0,
        "bottom-of-screen selection must flip above selection & native ActionMode bar: {bottom_card:?}"
    );
    assert!(
        bottom_card.origin.x.0 >= 8.0 && bottom_card.right().0 <= 352.0,
        "flipped mobile toolbar must still fit inside 360dp screen: {bottom_card:?}"
    );
}
