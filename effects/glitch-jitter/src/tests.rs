use super::*;
use majestic_core::params::{flat_len, manifest_json, validate, with};

const W: usize = 64;
const H: usize = 40;

/// A textured picture, moved `shift` px to the right (frame `k` of a clip moves 4 px a frame).
fn picture(shift: f32) -> Image {
    let mut img = Image::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let (u, v) = (x as f32 + 0.5 - shift, y as f32 + 0.5);
            let s = 0.5 + 0.2 * (0.31 * u).sin() * (0.23 * v).cos() + 0.1 * (0.11 * u + 0.17 * v).sin();
            img.data[y * W + x] = [s, s * 0.8, 1.0 - s, 1.0];
        }
    }
    img
}

/// A 30 fps clip whose frame at time `t` is `picture(t · 120)`; records the times asked for.
struct Clip {
    asked: Vec<f64>,
}

impl TimeHost for Clip {
    fn frame_at(&mut self, t: f64) -> Option<Vec<Px>> {
        self.asked.push(t);
        Some(picture((t * 120.0) as f32).data)
    }
    fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
        None
    }
    fn frame_rate(&self) -> f64 {
        30.0
    }
    fn frame_range(&self) -> Option<(f64, f64)> {
        None
    }
}

/// The timed mode (twitches at random moments, eased): these tests are about its timing, so
/// Twitch Every Frame is off unless a test sets it.
fn params(set: &[(&str, &[f64])]) -> Vec<f64> {
    let mut all: Vec<(&str, &[f64])> = vec![("everyFrame", &[0.0])];
    all.extend_from_slice(set);
    with(PARAMS, [W as f64, H as f64], &all)
}

fn run_at(t: f64, set: &[(&str, &[f64])]) -> (Image, Vec<f64>) {
    let flat = params(set);
    let mut out = picture((t * 120.0) as f32);
    let mut host = Clip { asked: vec![] };
    let mut frame = Frame { width: W, height: H, pixels: &mut out.data, scale: 1.0 };
    render(&mut frame, &Params::new(PARAMS, &flat), t, &mut host).unwrap();
    (out, host.asked)
}

/// Only `op` on, every twitch at full chance.
fn only(op: &str) -> Vec<(&'static str, Vec<f64>)> {
    let mut v: Vec<(&'static str, Vec<f64>)> = ["blur", "color", "light", "scale", "slide", "time"]
        .into_iter()
        .map(|o| (o, vec![if o == op { 1.0 } else { 0.0 }]))
        .collect();
    v.push(("chance", vec![100.0]));
    v
}

fn refs<'a>(v: &'a [(&'static str, Vec<f64>)]) -> Vec<(&'static str, &'a [f64])> {
    v.iter().map(|(k, x)| (*k, x.as_slice())).collect()
}

/// The envelope of `op`'s twitch at each frame of `secs` seconds.
fn envelopes(set: &[(&str, &[f64])], op: Op, secs: f64) -> Vec<f32> {
    let flat = params(set);
    let p = Params::new(PARAMS, &flat);
    (0..(secs * 30.0) as usize)
        .map(|i| twitch(&p, op, i as f64 / 30.0, 30.0).map_or(0.0, |t| t.envelope))
        .collect()
}

#[test]
fn manifest_is_what_effectcraft_accepts() {
    validate(&DEF).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest_json(&DEF)).unwrap();
    assert_eq!(v["name"], "M_GlitchJitter");
    assert_eq!(v["category"], "Majestic VFX");
    assert_eq!(PARAMS.len(), N_PARAMS);
    assert!(flat_len(PARAMS) > 40);
    // Ids saved projects already use keep their meaning.
    for id in ["amount", "rate", "chance", "seed", "together", "blur", "blurSize", "blurAspect", "color", "hue", "light", "exposure", "lightMode", "scale", "scaleAmount", "slide", "distance", "direction", "split", "time", "timeFrames", "edges"] {
        assert!(PARAMS.iter().any(|p| p.id == id), "{id}");
    }
}

#[test]
fn the_pulse_snaps_in_and_eases_out() {
    assert_eq!(pulse(-0.1), 0.0);
    assert_eq!(pulse(1.0), 0.0);
    assert!((pulse(0.25) - 1.0).abs() < 1e-6);
    assert!(pulse(0.1) > 0.2 && pulse(0.1) < 1.0);
    // Faster up than down: half way up at an eighth, half way down at five eighths.
    assert!((pulse(0.125) - 0.5).abs() < 1e-6 && (pulse(0.625) - 0.5).abs() < 1e-6);
}

#[test]
fn twitches_come_at_random_moments_and_never_stop() {
    // Starts of twitches over 20 s at 4 a second (7.5 frames apart on average): the gaps vary,
    // but never grow past one and a half twitches' worth, so it keeps twitching.
    let e = envelopes(&[("rate", &[4.0]), ("chance", &[100.0]), ("length", &[2.0])], Op::Slide, 20.0);
    let starts: Vec<usize> = (1..e.len()).filter(|&i| e[i] > 0.0 && e[i - 1] == 0.0).collect();
    assert!(starts.len() > 50, "about 4 a second: {}", starts.len());
    let gaps: Vec<usize> = starts.windows(2).map(|w| w[1] - w[0]).collect();
    let (lo, hi) = (gaps.iter().min().unwrap(), gaps.iter().max().unwrap());
    assert!(hi - lo >= 4, "irregular gaps: {lo}..{hi} frames");
    assert!(*hi <= 12, "no long pauses: {hi} frames");
    // Between twitches the picture is untouched.
    assert!(e.iter().filter(|v| **v == 0.0).count() > e.len() / 3);
}

#[test]
fn chance_and_speed_set_how_many_twitches() {
    let count = |rate: f64, chance: f64| {
        envelopes(&[("rate", &[rate]), ("chance", &[chance]), ("length", &[1.0])], Op::Light, 30.0)
            .windows(2)
            .filter(|w| w[1] > 0.0 && w[0] == 0.0)
            .count() as f64
    };
    let (a, b, c) = (count(2.0, 100.0), count(6.0, 100.0), count(6.0, 30.0));
    assert!(b > a * 2.0, "more speed, more twitches: {a} vs {b}");
    assert!(c < b * 0.5, "less chance, fewer: {b} vs {c}");
}

#[test]
fn a_twitch_rises_and_falls_over_its_length() {
    let e = envelopes(&[("rate", &[1.0]), ("chance", &[100.0]), ("length", &[8.0])], Op::Scale, 10.0);
    let start = (1..e.len()).find(|&i| e[i] > 0.0 && e[i - 1] == 0.0).unwrap();
    let run: Vec<f32> = e[start..].iter().copied().take_while(|v| *v > 0.0).collect();
    assert!((6..=9).contains(&run.len()), "about 8 frames: {run:?}");
    let peak = run.iter().copied().fold(0.0, f32::max);
    let at = run.iter().position(|v| *v == peak).unwrap();
    assert!(at <= 3, "it snaps in: {run:?}");
    assert!(run.windows(2).skip(at).all(|w| w[1] <= w[0] + 1e-6), "then eases out: {run:?}");
}

#[test]
fn operators_twitch_on_their_own_or_together() {
    let base = [("rate", &[3.0][..]), ("chance", &[100.0][..]), ("length", &[3.0][..])];
    let apart = |op| envelopes(&base, op, 10.0);
    assert_ne!(apart(Op::Slide), apart(Op::Light), "each has its own moments");
    let mut tog = base.to_vec();
    tog.push(("together", &[1.0]));
    assert_eq!(envelopes(&tog, Op::Slide, 10.0), envelopes(&tog, Op::Light, 10.0));
    // An operator's Speed % scales its rate (1-frame twitches, so they don't run together).
    let short = [("rate", &[3.0][..]), ("chance", &[100.0][..]), ("length", &[1.0][..])];
    let mut fast = short.to_vec();
    fast.push(("slideSpeed", &[300.0]));
    let n = |e: Vec<f32>| e.windows(2).filter(|w| w[1] > 0.0 && w[0] == 0.0).count();
    assert!(n(envelopes(&fast, Op::Slide, 20.0)) > n(envelopes(&short, Op::Slide, 20.0)) * 2);
}

#[test]
fn nothing_happens_without_amount_or_operators() {
    for t in [0.1, 0.5, 1.3] {
        let (out, _) = run_at(t, &[("amount", &[0.0]), ("chance", &[100.0])]);
        assert_eq!(out, picture((t * 120.0) as f32));
        let none = only("none");
        assert_eq!(run_at(t, &refs(&none)).0, picture((t * 120.0) as f32));
    }
}

#[test]
fn renders_repeat_for_the_same_time() {
    let set: Vec<(&str, &[f64])> = vec![("chance", &[100.0]), ("time", &[1.0])];
    for i in 0..30 {
        let t = i as f64 / 30.0;
        assert_eq!(run_at(t, &set), run_at(t, &set));
    }
}

/// The first frame time (on 30 fps) in `secs` where operator `op`'s twitch is near its peak.
fn peak_time(set: &[(&str, &[f64])], op: Op, secs: f64) -> f64 {
    let e = envelopes(set, op, secs);
    let i = e.iter().position(|v| *v > 0.9).unwrap();
    i as f64 / 30.0
}

#[test]
fn slide_moves_along_direction_with_tendency_and_streaks() {
    let mut set = only("slide");
    set.extend([("tendency", vec![100.0]), ("distance", vec![20.0]), ("split", vec![0.0]), ("motionBlur", vec![0.0]), ("length", vec![6.0]), ("slideAxes", vec![1.0])]);
    let long_slide = {
        let mut v = set.clone();
        v.retain(|(k, _)| *k != "distance");
        v.push(("distance", vec![60.0]));
        v
    };
    let r = refs(&set);
    let t = peak_time(&r, Op::Slide, 5.0);
    let (out, _) = run_at(t, &r);
    let src = picture((t * 120.0) as f32);
    // Direction 90° = right, Tendency +100 %: the picture moves right by some pixels.
    let shift_err = |s: usize| -> f32 {
        let mut e = 0.0;
        for y in 5..H - 5 {
            for x in 25..W - 25 {
                e += (out.data[y * W + x][0] - src.data[y * W + x - s][0]).abs();
            }
        }
        e
    };
    let best = (0..20).min_by(|a, b| shift_err(*a).total_cmp(&shift_err(*b))).unwrap();
    assert!(best >= 4, "slid right by about {best} px");
    // With motion blur the same frame is smeared: less detail than the sharp slide.
    // Motion blur shows while the twitch moves: as it snaps in.
    let e = envelopes(&r, Op::Slide, 5.0);
    let rising = (1..e.len()).find(|&i| e[i] > 0.2 && e[i] < 0.85 && e[i] > e[i - 1]).unwrap() as f64 / 30.0;
    let (out, _) = run_at(rising, &refs(&long_slide));
    let mut mb = long_slide.clone();
    mb.retain(|(k, _)| *k != "motionBlur");
    let (blurred, _) = run_at(rising, &refs(&mb));
    let detail = |img: &Image| -> f32 {
        (1..W).map(|x| (img.data[20 * W + x][0] - img.data[20 * W + x - 1][0]).abs()).sum()
    };
    assert!(detail(&blurred) < detail(&out) * 0.9, "motion blur streaks it: {} vs {}", detail(&blurred), detail(&out));
}

#[test]
fn rgb_split_separates_the_channels() {
    let mut set = only("slide");
    set.extend([("split", vec![100.0]), ("distance", vec![30.0]), ("motionBlur", vec![0.0])]);
    let r = refs(&set);
    let t = peak_time(&r, Op::Slide, 5.0);
    let (out, _) = run_at(t, &r);
    let src = picture((t * 120.0) as f32);
    // Without a split, red and green would move together (green = 0.8 · red here).
    let off: f32 = out.data.iter().map(|p| (p[1] - 0.8 * p[0]).abs()).sum::<f32>()
        - src.data.iter().map(|p| (p[1] - 0.8 * p[0]).abs()).sum::<f32>();
    assert!(off > 1.0, "{off}");
}

#[test]
fn time_jumps_up_to_max_frames_in_the_chosen_direction() {
    for (dir, sign) in [(1.0, -1.0), (2.0, 1.0)] {
        let mut set = only("time");
        set.extend([("timeFrames", vec![dir]), ("timeMax", vec![6.0]), ("length", vec![6.0])]);
        let r = refs(&set);
        let t = peak_time(&r, Op::Time, 5.0);
        let (_, asked) = run_at(t, &r);
        assert_eq!(asked.len(), 1);
        let frames = (asked[0] - t) * 30.0;
        assert!(frames * sign >= 0.99 && frames.abs() <= 6.01, "dir {dir}: {frames} frames");
    }
}

#[test]
fn light_and_color_change_the_picture_only_while_twitching() {
    let mut set = only("light");
    // A fixed Twitch Length leaves gaps between twitches (Auto runs them back to back).
    set.extend([("lightMode", vec![1.0]), ("length", vec![3.0])]);
    let r = refs(&set);
    let t = peak_time(&r, Op::Light, 5.0);
    let (out, _) = run_at(t, &r);
    let src = picture((t * 120.0) as f32);
    assert!(out.data[100][0] > src.data[100][0] * 1.2, "brighter at the peak");
    let e = envelopes(&r, Op::Light, 5.0);
    let quiet = e.iter().position(|v| *v == 0.0).unwrap() as f64 / 30.0;
    assert_eq!(run_at(quiet, &r).0, picture((quiet * 120.0) as f32), "untouched between twitches");
    let mut set = only("color");
    set.extend([("colorize", vec![100.0]), ("hue", vec![0.0])]);
    let r = refs(&set);
    let t = peak_time(&r, Op::Color, 5.0);
    let (out, _) = run_at(t, &r);
    let p = out.data[100];
    assert!(p[0] > p[1] && p[2] > p[1], "towards the pink colorize colour: {p:?}");
}

#[test]
fn blur_modes_blur_or_glow() {
    let mut set = only("blur");
    set.extend([("blurSize", vec![25.0])]);
    let r = refs(&set);
    let t = peak_time(&r, Op::Blur, 5.0);
    let (normal, _) = run_at(t, &r);
    let src = picture((t * 120.0) as f32);
    let detail = |img: &Image| -> f32 { (1..W).map(|x| (img.data[20 * W + x][0] - img.data[20 * W + x - 1][0]).abs()).sum() };
    assert!(detail(&normal) < detail(&src) * 0.6);
    set.push(("blurMode", vec![1.0]));
    set.push(("blurThreshold", vec![0.0]));
    let (add, _) = run_at(t, &refs(&set));
    let sum = |img: &Image| -> f32 { img.data.iter().map(|p| p[0] + p[1] + p[2]).sum() };
    assert!(sum(&add) > sum(&src) * 1.1, "Add lays light on top");
}


#[test]
fn slides_go_left_right_and_up_down() {
    // By default each twitch picks left/right or up/down: over a few seconds both show, both
    // ways, and each moves the picture by many pixels (Distance 150 at full strength).
    let mut set = only("slide");
    set.extend([("split", vec![0.0]), ("motionBlur", vec![0.0]), ("distance", vec![12.0])]);
    let r = refs(&set);
    let flat = params(&r);
    let p = Params::new(PARAMS, &flat);
    let (mut seen, mut big) = ([false; 4], 0);
    for i in 0..(8 * 30) {
        let t = i as f64 / 30.0;
        let (_, _, o, _) = transform(&p, t, 30.0, W as f32, H as f32, 1.0);
        assert!(o[0] == 0.0 || o[1] == 0.0, "one axis at a time: {o:?}");
        for (k, hit) in [o[0] > 0.0, o[0] < 0.0, o[1] > 0.0, o[1] < 0.0].into_iter().enumerate() {
            seen[k] |= hit;
        }
        big += usize::from(o[0].abs().max(o[1].abs()) > 6.0);
    }
    assert_eq!(seen, [true; 4], "right, left, down, up");
    assert!(big > 10, "{big} frames slid more than half the distance");
}

#[test]
fn an_up_down_slide_moves_the_rows_and_streaks_them() {
    let mut set = only("slide");
    set.extend([("tendency", vec![100.0]), ("distance", vec![10.0]), ("split", vec![0.0]), ("motionBlur", vec![0.0]), ("length", vec![6.0]), ("slideAxes", vec![2.0])]);
    let r = refs(&set);
    let t = peak_time(&r, Op::Slide, 5.0);
    let (out, _) = run_at(t, &r);
    let src = picture((t * 120.0) as f32);
    let shift_err = |s: usize| -> f32 {
        let mut e = 0.0;
        for y in 12..H - 2 {
            for x in 0..W {
                e += (out.data[y * W + x][0] - src.data[(y - s) * W + x][0]).abs();
            }
        }
        e
    };
    let best = (0..10).min_by(|a, b| shift_err(*a).total_cmp(&shift_err(*b))).unwrap();
    assert!(best >= 4, "slid down by about {best} px");
    // With motion blur, as it snaps in, the columns lose detail.
    let e = envelopes(&r, Op::Slide, 5.0);
    let rising = (1..e.len()).find(|&i| e[i] > 0.2 && e[i] < 0.85 && e[i] > e[i - 1]).unwrap() as f64 / 30.0;
    let mut mb = set.clone();
    mb.retain(|(k, _)| *k != "motionBlur");
    mb.retain(|(k, _)| *k != "distance");
    mb.push(("distance", vec![30.0]));
    let mut sh = mb.clone();
    sh.push(("motionBlur", vec![0.0]));
    let (blurred, _) = run_at(rising, &refs(&mb));
    let (sharp30, _) = run_at(rising, &refs(&sh));
    let detail = |img: &Image| -> f32 { (1..H).map(|y| (img.data[y * W + 30][0] - img.data[(y - 1) * W + 30][0]).abs()).sum() };
    assert!(detail(&blurred) < detail(&sharp30) * 0.9, "{} vs {}", detail(&blurred), detail(&sharp30));
}

#[test]
fn a_quiet_frame_is_left_untouched() {
    // Chance 0: no twitches at all, and the frame is not even rewritten (bit for bit).
    let mut set = only("slide");
    set.retain(|(k, _)| *k != "chance");
    set.push(("chance", vec![0.0]));
    for k in ["blur", "color", "light", "scale"] {
        set.retain(|(x, _)| x != &k);
        set.push((k, vec![1.0]));
    }
    let (out, asked) = run_at(1.0, &refs(&set));
    assert_eq!(out.data, picture(120.0).data);
    assert!(asked.is_empty());
}

#[test]
fn the_running_sum_streak_matches_many_samples() {
    // The one-pass streak (left/right, up/down) is the average of the picture slid to every
    // offset in the span: compare with 400 resampled pictures, with and without an RGB split.
    let src = picture(0.0);
    for (vertical, edge) in [(false, Edge::Repeat), (true, Edge::Repeat), (false, Edge::Transparent)] {
        for split in [0.0f32, 0.5] {
            let (lo, hi) = (2.0f32, 17.0f32);
            let k = [1.0 + split, 1.0, 1.0 - split];
            let mut fast = src.data.clone();
            streak(&mut fast, W, H, vertical, k.map(|k| (lo * k, hi * k)), edge);
            let n = 400;
            let xf: Vec<Xf> = (0..n)
                .map(|i| {
                    let d = lo + (hi - lo) * (i as f32 + 0.5) / n as f32;
                    (1.0, [0.0, 0.0], if vertical { [0.0, d] } else { [d, 0.0] }, split)
                })
                .collect();
            let slow = scale_slide(&src.data, W, H, &xf, edge);
            let worst = |chans: std::ops::Range<usize>| {
                fast.iter().zip(&slow).flat_map(|(a, b)| chans.clone().map(move |c| (a[c] - b[c]).abs())).fold(0.0f32, f32::max)
            };
            assert!(worst(0..3) < 0.01, "vertical {vertical}, {edge:?}, split {split}: off by {}", worst(0..3));
            // Alpha: the largest of the channels' averages here, the average of the largest
            // there; they differ a little where a split crosses a transparent edge.
            assert!(worst(3..4) < 0.03, "alpha off by {}", worst(3..4));
        }
    }
}

#[test]
fn slide_amount_sets_how_far_it_goes() {
    // Chance 100 % by default and every slide its full Distance: at each twitch's peak the
    // offset is Distance x Slide Amount (100 % = all of it, 50 % = half, 0 % = none).
    let peak = |amount: f64| -> f32 {
        let set = [("slideAmount", &[amount][..]), ("slideAxes", &[1.0][..]), ("distance", &[100.0][..])];
        let flat = params(&set);
        let p = Params::new(PARAMS, &flat);
        (0..(4 * 30)).map(|i| transform(&p, i as f64 / 30.0, 30.0, W as f32, H as f32, 1.0).2[0].abs()).fold(0.0, f32::max)
    };
    let (full, half, none) = (peak(100.0), peak(50.0), peak(0.0));
    assert!(full > 90.0, "100 %: {full}");
    assert!((half - full / 2.0).abs() < 1.0, "50 %: {half} vs {full}");
    assert_eq!(none, 0.0);
    // Amount % can't go past 100.
    assert!(peak(400.0) <= full + 1e-3);
    // Every twitch moves it: no twitch in 4 s stays small.
    let flat = params(&[("slideAxes", &[1.0][..]), ("distance", &[100.0][..]), ("length", &[3.0][..])]);
    let p = Params::new(PARAMS, &flat);
    let e = envelopes(&[("length", &[3.0][..])], Op::Slide, 4.0);
    let mut i = 1;
    let mut twitches = 0;
    while i < e.len() {
        if e[i] > 0.0 && e[i - 1] == 0.0 {
            let end = (i..e.len()).find(|&j| e[j] == 0.0).unwrap_or(e.len());
            let most = (i..end).map(|j| transform(&p, j as f64 / 30.0, 30.0, W as f32, H as f32, 1.0).2[0].abs()).fold(0.0, f32::max);
            assert!(most > 40.0, "twitch at frame {i} only moved {most} px");
            twitches += 1;
            i = end;
        }
        i += 1;
    }
    assert!(twitches >= 12, "about 4 a second: {twitches}");
}

#[test]
fn slide_comes_first() {
    assert_eq!(PARAMS[0].id, "slide");
    assert!(PARAMS[..10].iter().all(|d| d.id == "slide" || d.id.starts_with("slide") || ["distance", "direction", "tendency", "spread", "split"].contains(&d.id)));
    assert_eq!(PARAMS[10].id, "amount");
}

#[test]
fn by_default_it_twitches_all_the_time() {
    // Defaults (Twitch Length Auto, Chance 100 %): over 20 s at 30 fps the slide is never
    // still, and most frames are well off-centre; the twitches keep coming about 4 a second.
    let flat = params(&[("slideAxes", &[1.0][..]), ("distance", &[100.0][..])]);
    let p = Params::new(PARAMS, &flat);
    let offs: Vec<f32> = (0..600).map(|i| transform(&p, i as f64 / 30.0, 30.0, W as f32, H as f32, 1.0).2[0].abs()).collect();
    let still = offs.iter().filter(|o| **o < 1.0).count();
    let strong = offs.iter().filter(|o| **o > 30.0).count();
    assert!(still <= 6, "{still} of 600 frames barely move");
    assert!(strong > 400, "only {strong} of 600 frames move more than 30 px");
    let e = envelopes(&[], Op::Slide, 20.0);
    let ids: std::collections::HashSet<u32> = (0..600)
        .filter_map(|i| twitch(&p, Op::Slide, i as f64 / 30.0, 30.0).map(|t| t.id))
        .collect();
    assert!(ids.len() > 70, "{} twitches in 20 s", ids.len());
    assert!(e.iter().all(|v| *v > 0.0) || e.iter().filter(|v| **v == 0.0).count() <= 6);
}

#[test]
fn every_frame_twitches_on_every_frame() {
    let flat = with(PARAMS, [W as f64, H as f64], &[]);
    let p = Params::new(PARAMS, &flat);
    assert!(p.b("everyFrame"), "on by default");
    // 25 fps: every frame has a slide twitch of at least 20 % of Distance, and they differ.
    let vals: Vec<f32> = (0..50).map(|k| twitch(&p, Op::Slide, k as f64 / 25.0, 25.0).unwrap().value).collect();
    assert!(vals.iter().all(|v| v.abs() >= 0.2 - 1e-6 && v.abs() <= 1.0), "{vals:?}");
    // Light: mostly small jolts.
    let light: Vec<f32> = (0..200).map(|k| twitch(&p, Op::Light, k as f64 / 25.0, 25.0).unwrap().value.abs()).collect();
    let small = light.iter().filter(|v| **v < 0.3).count();
    assert!(small > 100, "{small} of 200 small");
    assert!(vals.windows(2).any(|w| w[0] != w[1]));
    // Within one frame the value holds; the next frame has its own.
    let a = twitch(&p, Op::Slide, 2.0 / 25.0, 25.0).unwrap();
    let b = twitch(&p, Op::Slide, 2.0 / 25.0 + 0.3 / 25.0, 25.0).unwrap();
    assert_eq!(a, b);
    // Chance still skips frames.
    let flat = with(PARAMS, [W as f64, H as f64], &[("chance", &[50.0])]);
    let p = Params::new(PARAMS, &flat);
    let hits = (0..200).filter(|k| twitch(&p, Op::Slide, *k as f64 / 25.0, 25.0).is_some()).count();
    assert!((60..140).contains(&hits), "{hits}");
}

/// `MAJESTIC_DUMP=<folder>`: six consecutive frames (30 fps) of the default effect, side by side.
#[test]
fn dump_every_frame_strip() {
    let Ok(dir) = std::env::var("MAJESTIC_DUMP") else { return };
    let (w, h) = (960usize, 540usize);
    let mut strip = vec![0u8; w * 6 * h * 3];
    for k in 0..6 {
        let t = 1.0 + k as f64 / 30.0;
        let mut img = Image::new(w, h);
        for (i, p) in img.data.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            let bar = (x / 120 + y / 90) % 2 == 0;
            let v = if bar { 0.85 } else { 0.15 };
            *p = [v, v * 0.9, 1.0 - v * 0.7, 1.0];
        }
        let flat = with(PARAMS, [w as f64, h as f64], &[]);
        struct Still(Image);
        impl TimeHost for Still {
            fn frame_at(&mut self, _: f64) -> Option<Vec<Px>> {
                Some(self.0.data.clone())
            }
            fn params_at(&mut self, _: f64) -> Option<Vec<f64>> {
                None
            }
            fn frame_rate(&self) -> f64 {
                30.0
            }
            fn frame_range(&self) -> Option<(f64, f64)> {
                None
            }
        }
        let mut host = Still(img.clone());
        let mut frame = Frame { width: w, height: h, pixels: &mut img.data, scale: 1.0 };
        render(&mut frame, &Params::new(PARAMS, &flat), t, &mut host).unwrap();
        for y in 0..h {
            for x in 0..w {
                let p = img.data[y * w + x];
                for c in 0..3 {
                    strip[(y * w * 6 + k * w + x) * 3 + c] = (p[c].clamp(0.0, 1.0) * 255.0) as u8;
                }
            }
        }
    }
    let mut out = format!("P6 {} {h} 255\n", w * 6).into_bytes();
    out.extend_from_slice(&strip);
    std::fs::write(format!("{dir}/glitch_strip.ppm"), out).unwrap();
}

#[test]
fn slices_knock_strips_sideways_on_every_frame() {
    let off: Vec<(&str, &[f64])> = vec![("slide", &[0.0]), ("scale", &[0.0]), ("blur", &[0.0]), ("color", &[0.0]), ("light", &[0.0])];
    let mut set = off.clone();
    set.extend_from_slice(&[("everyFrame", &[1.0]), ("slices", &[1.0]), ("sliceHeight", &[4.0]), ("sliceShare", &[60.0]), ("sliceShift", &[20.0]), ("sliceSplit", &[0.0])]);
    let mut last = None;
    for i in 0..8 {
        let t = i as f64 / 30.0;
        let (out, _) = run_at(t, &set);
        let still = picture((t * 120.0) as f32);
        // Some rows move, whole rows at a time, and some stay.
        let moved: Vec<bool> = (0..H).map(|y| out.data[y * W..(y + 1) * W] != still.data[y * W..(y + 1) * W]).collect();
        assert!(moved.iter().any(|m| *m) && moved.iter().any(|m| !*m), "{i}: {moved:?}");
        assert_ne!(last, Some(moved.clone()), "{i}");
        last = Some(moved);
    }
}
