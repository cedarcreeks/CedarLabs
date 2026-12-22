const BIG: usize = 16384;

fn sizes(drawn: f32, canvas: f32, native: usize) -> ViewSizes {
    ViewSizes { drawn_long: drawn, canvas_long: canvas, native_long: native, texture_side: BIG, draft: None, windows: true }
}

fn auto() -> AppSettings {
    AppSettings::default()
}

// Given a fit view on a Retina Mac (about 2800 px), the preview is enough: no original decoded
#[test]
fn a_retina_fit_view_needs_no_window() {
    let p = plan(&auto(), sizes(2800.0, 2800.0, 6000));
    assert_eq!(p.main_edge, 2560, "the preview source level");
    assert_eq!(p.window_edge, None);
}

// Given a 4K display, the fit view is 1.5x the preview: the window makes it sharp
#[test]
fn a_large_fit_view_gets_a_window() {
    let p = plan(&auto(), sizes(3840.0, 3840.0, 6000));
    assert_eq!((p.main_edge, p.window_edge), (2560, Some(3840)));
}

// Given 1:1 on a 24 MP photo in a 2800 px canvas, the whole frame stays canvas-sized and the
// window is cut from the photo's own pixels
#[test]
fn one_to_one_renders_the_canvas_and_a_native_window() {
    let p = plan(&auto(), sizes(6000.0, 2800.0, 6000));
    assert_eq!((p.main_edge, p.window_edge), (2560, Some(6000)));
}

// Given 800 %, the window is still at 100 % (the GPU magnifies it): the cost does not grow
#[test]
fn beyond_one_to_one_the_window_stays_at_native_resolution() {
    let p = plan(&auto(), sizes(48000.0, 2800.0, 6000));
    assert_eq!((p.main_edge, p.window_edge), (2560, Some(6000)));
    let q = plan(&auto(), sizes(480.0 * 100.0, 2800.0, 6000));
    assert_eq!(q.window_edge, Some(6000));
}

// Given a small photo zoomed in, the whole-frame render already holds all its pixels
#[test]
fn a_small_photo_needs_no_window() {
    let p = plan(&auto(), sizes(8000.0, 1400.0, 1000));
    assert_eq!((p.main_edge, p.window_edge), (1000, None));
}

// Given a slider drag at 400 % (drafts at 0.6 scale), the window plan does not change: it is
// the whole-frame draft that gets cheaper
#[test]
fn a_drag_shrinks_the_whole_frame_draft_not_the_window() {
    let still = plan(&auto(), sizes(24000.0, 2800.0, 6000));
    let drag = plan(&auto(), ViewSizes { draft: Some(0.6), ..sizes(24000.0, 2800.0, 6000) });
    assert!(drag.main_edge < still.main_edge, "{drag:?} vs {still:?}");
    assert_eq!(drag.window_edge, still.window_edge);
}

// Given no window (a whole-frame diagnostic), the view at rest renders the
// whole frame at the size it is drawn, but a slider drag drafts at the canvas size like the
// windowed path
#[test]
fn without_a_window_a_drag_drafts_at_the_canvas_size() {
    let no_window = |draft: Option<f32>| ViewSizes { windows: false, draft, ..sizes(24000.0, 2800.0, 6000) };
    let still = plan(&auto(), no_window(None));
    let drag = plan(&auto(), no_window(Some(0.6)));
    assert_eq!(still.window_edge, None);
    assert!(still.main_edge > 2800, "at rest the zoomed frame: {still:?}");
    assert!(drag.main_edge <= 2800, "a drag drafts at most the canvas: {drag:?}");
}



// Given a full-size drag zoomed in (a window covers the view), the hidden whole-frame draft is
// the small one: at 1:1 on a Retina display it cost 7–9 ms a step for pixels nobody sees
#[test]
fn a_full_size_drag_under_a_window_drafts_the_whole_frame_small() {
    let zoomed = sizes(24000.0, 2800.0, 6000);
    let small = plan(&auto(), ViewSizes { draft: Some(CPU_DRAFT_SCALE), ..zoomed });
    let full = plan(&auto(), ViewSizes { draft: Some(1.0), ..zoomed });
    assert!(full.window_edge.is_some(), "{full:?}");
    assert_eq!(full, small);
    // at fit without a window, full size stays full size
    let fit = sizes(2800.0, 2800.0, 6000);
    assert_eq!(plan(&auto(), ViewSizes { draft: Some(1.0), ..fit }), plan(&auto(), fit));
}

// Given a drag at fit at full size, the draft is as sharp as the render at rest
#[test]
fn a_full_size_drag_at_fit_keeps_the_resolution() {
    for drawn in [1400.0, 2800.0] {
        let still = plan(&auto(), sizes(drawn, drawn, 6000));
        let drag = plan(&auto(), ViewSizes { draft: Some(1.0), ..sizes(drawn, drawn, 6000) });
        assert_eq!(drag, still, "{drawn}");
    }
}

// Given no window and a full-size drag, the draft is still at most the canvas: a drag at 1:1
// must not render the photo's every pixel each frame
#[test]
fn a_full_size_drag_without_a_window_drafts_at_the_canvas_size() {
    let drag = plan(&auto(), ViewSizes { windows: false, draft: Some(1.0), ..sizes(24000.0, 2800.0, 6000) });
    assert!(drag.main_edge <= 2816, "{drag:?}");
}

// Given the user capped the preview size, the whole-frame render obeys it, and a fit view
// stays on it (no original decoded); a zoomed view still gets its sharp window
#[test]
fn a_preview_limit_caps_the_whole_frame_render_and_spares_the_fit_view() {
    let s = AppSettings { preview_limit: 1600, ..Default::default() };
    let fit = plan(&s, sizes(2800.0, 2800.0, 6000));
    assert_eq!((fit.main_edge, fit.window_edge), (1600, None));
    let zoomed = plan(&s, sizes(6000.0, 2800.0, 6000));
    assert_eq!((zoomed.main_edge, zoomed.window_edge), (1600, Some(6000)));
}

// Given a GPU with 2048 px textures, the whole-frame render obeys it, the window frame need not
// (a window is cut to the texture side separately)
#[test]
fn the_texture_side_caps_the_whole_frame_render_only() {
    let p = plan(&auto(), ViewSizes { texture_side: 2048, ..sizes(6000.0, 2800.0, 6000) });
    assert_eq!((p.main_edge, p.window_edge), (2048, Some(6000)));
}

// Given a drag at fit on a 4K or 5K display (where the fit view has a window), the window stays:
// it is only the whole-frame draft that gets smaller
#[test]
fn a_drag_at_fit_on_a_large_display_keeps_the_window() {
    for drawn in [3300.0, 3840.0, 4096.0, 5120.0] {
        let still = plan(&auto(), sizes(drawn, drawn, 6000));
        let drag = plan(&auto(), ViewSizes { draft: Some(0.6), ..sizes(drawn, drawn, 6000) });
        assert!(still.window_edge.is_some(), "{drawn}: {still:?}");
        assert_eq!(drag.window_edge, still.window_edge, "{drawn}");
    }
}

// Given a mode whose picture can't be a window (a whole-frame diagnostic, or a
// spot read too far for one render), the whole-frame render is as big as the view
#[test]
fn without_windows_the_whole_frame_is_rendered_at_the_drawn_size() {
    let p = plan(&auto(), ViewSizes { windows: false, ..sizes(6000.0, 2800.0, 6000) });
    assert_eq!((p.main_edge, p.window_edge), (6000, None));
    let fit = plan(&auto(), ViewSizes { windows: false, ..sizes(2800.0, 2800.0, 6000) });
    assert_eq!((fit.main_edge, fit.window_edge), (2816, None));
    let deep = plan(&auto(), ViewSizes { windows: false, ..sizes(48000.0, 2800.0, 6000) });
    assert_eq!(deep.main_edge, 6000, "never above the photo's own pixels");
    let small = plan(&auto(), ViewSizes { windows: false, texture_side: 2048, ..sizes(6000.0, 2800.0, 6000) });
    assert_eq!(small.main_edge, 2048);
}

// Given a user who chose a preview size above the preview source level (3840 or 5120 on a big
// display), the whole-frame render is that big
#[test]
fn a_large_preview_limit_is_honoured() {
    for limit in [3840u32, 5120] {
        let s = AppSettings { preview_limit: limit, ..Default::default() };
        let p = plan(&s, sizes(5120.0, 5120.0, 6000));
        assert_eq!(p.main_edge, limit as usize, "{limit}");
        assert_eq!(p.window_edge, None, "a fit view at the limit needs no window");
    }
    let s = AppSettings { preview_limit: 2560, ..Default::default() };
    assert_eq!(plan(&s, sizes(5120.0, 5120.0, 6000)).main_edge, 2560);
}

// Given a medium format photo wider than 8192 px, 1:1 is its own pixels
#[test]
fn a_window_frame_can_be_as_big_as_the_photo() {
    let p = plan(&auto(), sizes(40000.0, 2800.0, 11648));
    assert_eq!(p.window_edge, Some(11648));
}

// Given a drag at fit on a Retina Mac, the window does not switch on (it would flicker with the drag)
#[test]
fn a_drag_at_fit_does_not_switch_the_window_on() {
    let p = plan(&auto(), ViewSizes { draft: Some(0.6), ..sizes(2800.0, 2800.0, 6000) });
    assert_eq!(p.window_edge, None);
}


// Hostile numbers give a plan, never a panic
#[test]
fn hostile_sizes_give_a_usable_plan() {
    for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -3.0, 0.0] {
        let p = plan(&auto(), ViewSizes { drawn_long: v, canvas_long: v, draft: Some(v), ..sizes(1.0, 1.0, 6000) });
        assert!((8..=2560).contains(&p.main_edge), "{v}: {p:?}");
    }
    let p = plan(&auto(), sizes(1000.0, 1000.0, 0));
    assert!(p.main_edge >= 8);
}

