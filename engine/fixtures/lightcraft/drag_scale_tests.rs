// Given a slider drag, the GPU renders it at full size and the CPU a smaller draft (#330)
#[test]
fn a_drag_shrinks_the_draft_only_on_the_cpu() {
    use lightcraft_catalog::PhotoId;
    let mut gpu = DragScale::default();
    assert_eq!(gpu.scale(None, true, None, 0.0), None, "no drag, no draft");
    assert_eq!(gpu.scale(Some((PhotoId(1), "Exposure")), true, None, 0.0), Some(1.0));
    let mut cpu = DragScale::default();
    assert_eq!(cpu.scale(Some((PhotoId(1), "Exposure")), false, None, 0.0), Some(CPU_DRAFT_SCALE));
}

// Given a drag that started before the GPU was ready, it keeps its size until it ends: the
// resolution never jumps in the middle of a drag
#[test]
fn a_drag_keeps_its_draft_size_until_it_ends() {
    use lightcraft_catalog::PhotoId;
    let mut d = DragScale::default();
    let drag = Some((PhotoId(1), "Exposure"));
    assert_eq!(d.scale(drag, false, None, 0.0), Some(CPU_DRAFT_SCALE));
    assert_eq!(d.scale(drag, true, None, 0.0), Some(CPU_DRAFT_SCALE), "the GPU came up mid-drag");
    assert_eq!(d.scale(None, true, None, 0.0), None);
    assert_eq!(d.scale(drag, true, None, 0.0), Some(1.0), "the next drag gets full size");
    // and the other way: the GPU lost mid-drag keeps the drag at full size until it ends
    assert_eq!(d.scale(drag, false, None, 0.0), Some(1.0));
}

/// One whole drag of `drag` at full size whose drafts all take `ms` to show, ending at `now`.
fn timed_drag(d: &mut DragScale, drag: Option<(lightcraft_catalog::PhotoId, &str)>, ms: f64, now: f64) -> Option<f32> {
    let scale = d.scale(drag, true, None, now);
    for key in 1..=6 {
        d.observe(key, ms, None);
    }
    d.scale(None, true, None, now);
    scale
}

// Given full-size drafts over the slider budget twice in a row (a LUT profile or refined mask
// the CPU renders, a photo past a GPU limit, a slow GPU), the next drag of that control on
// that photo drafts small; once could be a busy moment. Other controls and photos keep full size
#[test]
fn a_drag_over_budget_twice_drafts_small_the_next_time() {
    use lightcraft_catalog::PhotoId;
    let mut d = DragScale::default();
    let exposure = Some((PhotoId(1), "Exposure"));
    assert_eq!(d.scale(exposure, true, Some(7), 0.0), Some(1.0));
    d.observe(7, 400.0, None); // the render from before the drag: not a draft of it
    for (key, ms) in [(8, 300.0), (9, 30.0), (10, 25.0), (11, 9.0)] {
        d.observe(key, ms, None);
        d.observe(key, ms, None); // a render is timed once, however many frames show it
    }
    assert_eq!(d.scale(exposure, true, None, 0.0), Some(1.0), "over budget, but not far enough to give up mid-drag");
    assert_eq!(d.scale(None, true, None, 0.0), None);
    assert_eq!(timed_drag(&mut d, exposure, 25.0, 1.0), Some(1.0), "one slow drag: maybe the machine was busy");
    assert_eq!(d.scale(exposure, true, None, 2.0), Some(CPU_DRAFT_SCALE));
    d.scale(None, true, None, 2.0);
    assert_eq!(d.scale(Some((PhotoId(1), "Contrast")), true, None, 2.0), Some(1.0));
    assert_eq!(d.scale(Some((PhotoId(2), "Exposure")), true, None, 2.0), Some(1.0));
}

// Given a pair found slow, it drafts small only for a while: then a drag tries full size
// again; a slow retry doubles the wait (up to its cap), a fast one forgets the verdict
#[test]
fn a_slow_verdict_expires_and_is_retried() {
    use lightcraft_catalog::PhotoId;
    let mut d = DragScale::default();
    let drag = Some((PhotoId(1), "Exposure"));
    timed_drag(&mut d, drag, 25.0, 0.0);
    timed_drag(&mut d, drag, 25.0, 0.0);
    assert_eq!(timed_drag(&mut d, drag, 25.0, RETRY_AFTER_S - 1.0), Some(CPU_DRAFT_SCALE), "slow until the wait is over");
    assert_eq!(timed_drag(&mut d, drag, 25.0, RETRY_AFTER_S), Some(1.0), "then a drag tries full size: still slow");
    let mut at = RETRY_AFTER_S;
    let mut wait = RETRY_AFTER_S * 2.0;
    for _ in 0..6 {
        assert_eq!(timed_drag(&mut d, drag, 25.0, at + wait - 1.0), Some(CPU_DRAFT_SCALE), "the wait doubled to {wait} s");
        assert_eq!(timed_drag(&mut d, drag, 25.0, at + wait), Some(1.0), "a retry after {wait} s, slow again");
        at += wait;
        wait = (wait * 2.0).min(RETRY_MAX_S);
    }
    assert_eq!(wait, RETRY_MAX_S, "the wait stops growing");
    assert_eq!(timed_drag(&mut d, drag, 8.0, at + wait), Some(1.0), "a retry, fast this time");
    assert_eq!(timed_drag(&mut d, drag, 25.0, at + wait + 1.0), Some(1.0), "forgotten: one slow drag is a suspicion again");
    assert_eq!(timed_drag(&mut d, drag, 25.0, at + wait + 2.0), Some(1.0), "suspect: still full size");
    assert_eq!(d.scale(drag, true, None, at + wait + 3.0), Some(CPU_DRAFT_SCALE), "slow from the start again: wait 30 s");
}

// Given a drag only just over budget, it doesn't count against the pair (it would flip between
// the two sizes); one clearly over does
#[test]
fn only_a_drag_clearly_over_budget_counts() {
    use lightcraft_catalog::PhotoId;
    let mut d = DragScale::default();
    let drag = Some((PhotoId(1), "Exposure"));
    for t in 0..4 {
        timed_drag(&mut d, drag, 18.0, f64::from(t));
    }
    assert_eq!(d.scale(drag, true, None, 4.0), Some(1.0), "18 ms drafts: just over the 16 ms budget");
    d.scale(None, true, None, 4.0);
    timed_drag(&mut d, drag, VERDICT_MS + 5.0, 5.0);
    timed_drag(&mut d, drag, VERDICT_MS + 5.0, 6.0);
    assert_eq!(d.scale(drag, true, None, 7.0), Some(CPU_DRAFT_SCALE));
}

// Given one slow drag while the machine was busy, then fast ones, the slider keeps full size
#[test]
fn a_busy_moment_doesnt_make_a_slider_draft_small() {
    use lightcraft_catalog::PhotoId;
    let mut d = DragScale::default();
    let drag = Some((PhotoId(1), "Exposure"));
    timed_drag(&mut d, drag, 40.0, 0.0);
    for t in 1..=3 {
        assert_eq!(timed_drag(&mut d, drag, 8.0, f64::from(t)), Some(1.0));
    }
    timed_drag(&mut d, drag, 40.0, 4.0);
    assert_eq!(d.scale(drag, true, None, 5.0), Some(1.0), "the fast drags forgot the first slow one");
}

// Given a hostile host clock (NaN, infinite, going backwards), a drag never panics; a clock it
// can't read tries full size
#[test]
fn a_hostile_clock_never_panics() {
    use lightcraft_catalog::PhotoId;
    let mut d = DragScale::default();
    let drag = Some((PhotoId(1), "Exposure"));
    timed_drag(&mut d, drag, 25.0, 100.0);
    timed_drag(&mut d, drag, 25.0, 100.0);
    assert_eq!(d.scale(drag, true, None, 50.0), Some(CPU_DRAFT_SCALE), "the clock went backwards: still slow");
    d.scale(None, true, None, 50.0);
    assert_eq!(d.scale(drag, true, None, f64::NAN), Some(1.0));
    d.scale(None, true, None, f64::NAN);
    for now in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -1.0] {
        timed_drag(&mut d, drag, 25.0, now);
    }
}

// Given full-size drafts within budget (the first one, rebuilding the stage caches, may be
// slow), the next drag stays at full size
#[test]
fn a_drag_within_budget_stays_full_size() {
    use lightcraft_catalog::PhotoId;
    let mut d = DragScale::default();
    let drag = Some((PhotoId(1), "Exposure"));
    d.scale(drag, true, None, 0.0);
    for (key, ms) in [(1, 120.0), (2, 4.0), (3, 6.0), (4, 30.0), (5, 5.0)] {
        d.observe(key, ms, None);
    }
    d.scale(None, true, None, 0.0);
    assert_eq!(d.scale(drag, true, None, 0.0), Some(1.0));
    // hostile times are ignored, never a panic
    for (key, ms) in [(6, f64::NAN), (7, f64::INFINITY), (8, -1.0)] {
        d.observe(key, ms, None);
    }
    d.scale(None, true, None, 0.0);
    assert_eq!(d.scale(drag, true, None, 0.0), Some(1.0));
}

// Given renders within budget whose frames (the texture upload) take it over, the drag counts
// as over budget: a render time alone said 231 of 234 drafts fit while none showed in 16 ms
#[test]
fn a_drafts_time_includes_the_frame_that_shows_it() {
    use lightcraft_catalog::PhotoId;
    let mut d = DragScale::default();
    let drag = Some((PhotoId(1), "Exposure"));
    for _ in 0..2 {
        d.scale(drag, true, None, 0.0);
        for key in 1..=5 {
            d.observe(key, 8.0, Some(14.0)); // the previous frame, which uploaded the last draft
        }
        d.observe(5, 8.0, Some(14.0));
        d.scale(None, true, None, 0.0);
    }
    assert_eq!(d.scale(drag, true, None, 0.0), Some(CPU_DRAFT_SCALE), "8 ms renders + 14 ms frames: over budget");
    // the same renders without the host's frame times (headless) stay within budget
    let mut headless = DragScale::default();
    headless.scale(drag, true, None, 0.0);
    for _ in 0..2 {
        timed_drag(&mut headless, drag, 8.0, 0.0);
    }
    assert_eq!(headless.scale(drag, true, None, 0.0), Some(1.0));
    // a hostile frame time counts as nothing, never a panic
    let mut hostile = DragScale::default();
    hostile.scale(drag, true, None, 0.0);
    for (key, frame) in [(1, f64::NAN), (2, f64::INFINITY), (3, -1.0), (4, f64::NAN)] {
        hostile.observe(key, 8.0, Some(frame));
    }
    hostile.scale(None, true, None, 0.0);
    assert_eq!(hostile.scale(drag, true, None, 0.0), Some(1.0));
}

// Given more slow drags than are remembered, only the one remembered longest ago is forgotten:
// clearing them all would bring back a slow full-size drag for every pair
#[test]
fn a_full_slow_set_forgets_only_the_oldest_drag() {
    use lightcraft_catalog::PhotoId;
    let mut d = DragScale::default();
    for photo in 0..=VERDICTS_KEPT as u64 {
        d.remember_slow(PhotoId(photo), "Exposure");
    }
    assert_eq!(d.scale(Some((PhotoId(0), "Exposure")), true, None, 0.0), Some(1.0), "the oldest is forgotten");
    d.scale(None, true, None, 0.0);
    for photo in [1, VERDICTS_KEPT as u64] {
        assert_eq!(d.scale(Some((PhotoId(photo), "Exposure")), true, None, 0.0), Some(CPU_DRAFT_SCALE), "photo {photo}");
        d.scale(None, true, None, 0.0);
    }
    d.remember_slow(PhotoId(1), "Exposure"); // already remembered: nothing is forgotten
    assert_eq!(d.scale(Some((PhotoId(2), "Exposure")), true, None, 0.0), Some(CPU_DRAFT_SCALE));
}

// Given draft frames that took seconds (the window hidden or occluded mid-drag), they count as
// unknown: fast renders don't mark the drag slow because the window wasn't drawing. Two such
// drags, since one slow drag only makes the pair suspect
#[test]
fn a_hidden_windows_frame_times_dont_mark_a_drag_slow() {
    use lightcraft_catalog::PhotoId;
    let mut d = DragScale::default();
    let drag = Some((PhotoId(1), "Exposure"));
    for t in 0..2u32 {
        assert_eq!(d.scale(drag, true, None, f64::from(t)), Some(1.0), "drag {}", t + 1);
        for key in 1..=6 {
            d.observe(u64::from(t) * 10 + key, 6.0, Some(4000.0));
        }
        d.scale(None, true, None, f64::from(t));
    }
    assert_eq!(d.scale(drag, true, None, 2.0), Some(1.0), "after two hidden-window drags: still full size");
}

// Given full-size drafts far over budget (a refined mask the CPU renders at 190 ms a step),
// the drag drops to the small draft after a few of them instead of at its end; after a second
// such drag, the next starts small
#[test]
fn a_drag_far_over_budget_drafts_small_before_it_ends() {
    use lightcraft_catalog::PhotoId;
    let mut d = DragScale::default();
    let drag = Some((PhotoId(1), "Exposure"));
    assert_eq!(d.scale(drag, true, None, 0.0), Some(1.0));
    let mut scales = Vec::new();
    for key in 1..=8 {
        d.observe(key, 190.0, None);
        scales.push(d.scale(drag, true, None, 0.0));
    }
    // drafts 1–4 are timed one frame late; the median of 2–4 decides on the fifth frame
    assert_eq!(scales[..4], [Some(1.0); 4], "{scales:?}");
    assert_eq!(scales[4..], [Some(CPU_DRAFT_SCALE); 4], "{scales:?}");
    d.scale(None, true, None, 0.0);
    assert_eq!(timed_drag(&mut d, drag, 190.0, 1.0), Some(1.0), "one such drag: maybe a busy moment");
    assert_eq!(d.scale(drag, true, None, 2.0), Some(CPU_DRAFT_SCALE));
}

// Given a mask edit on the photo (a gradient's handle or pin dragged), its drafts are full size
// even on the CPU, after slow drags, and when they are far over budget: the photo stays sharp (#1679)
#[test]
fn a_mask_edit_always_drafts_at_full_size() {
    use lightcraft_catalog::PhotoId;
    let mut d = DragScale::default();
    let mask = Some((PhotoId(1), SHARP_DRAG));
    assert_eq!(d.scale(mask, false, None, 0.0), Some(1.0), "on the CPU too");
    d.scale(None, false, None, 0.0);
    for i in 0..3 {
        assert_eq!(timed_drag(&mut d, mask, 400.0, f64::from(i)), Some(1.0), "drag {i}: slow drags don't shrink the next");
    }
    // far over budget within one drag: it doesn't give up on full size
    assert_eq!(d.scale(mask, true, None, 10.0), Some(1.0));
    for key in 100..110 {
        d.observe(key, 400.0, None);
    }
    assert_eq!(d.scale(mask, true, None, 10.0), Some(1.0));
    // and it is not timed: no sample, and no verdict left in the list shared with sliders
    assert!(d.samples.is_empty());
    d.scale(None, true, None, 10.0);
    assert!(d.verdicts.is_empty());
    // a slider drag on the same photo still drafts small on the CPU
    assert_eq!(d.scale(Some((PhotoId(1), "Exposure")), false, None, 10.0), Some(CPU_DRAFT_SCALE));
}
