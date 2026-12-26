//! Protocol tests: a scripted EffectCraft on the other end of the pipe.

use super::*;
use std::io::Cursor;

/// A fresh exchange file holding `images` one after another; returns its path and the
/// offsets.
fn exchange(name: &str, images: &[&[Px]]) -> (std::path::PathBuf, Vec<u64>) {
    let path = std::env::temp_dir().join(format!(
        "majestic-helper-test-{}-{name}.bin",
        std::process::id()
    ));
    let mut bytes = vec![];
    let mut offsets = vec![];
    for img in images {
        offsets.push(bytes.len() as u64);
        for p in *img {
            for v in p {
                bytes.extend_from_slice(&v.to_ne_bytes());
            }
        }
    }
    std::fs::write(&path, &bytes).unwrap();
    (path, offsets)
}

fn read_back(path: &std::path::Path, offset: u64, n: usize) -> Vec<Px> {
    let mut f = File::open(path).unwrap();
    read_image(
        &mut f,
        &ImageRef {
            offset,
            width: n,
            height: 1,
            origin: [0.0, 0.0],
            scale: 1.0,
        },
    )
    .unwrap()
}

/// Run the helper on `lines`; returns the replies (without the prefix), parsed.
fn converse(lines: &[Value]) -> Vec<Value> {
    let input: String = lines.iter().map(|l| format!("{l}\n")).collect();
    let mut out = vec![];
    let fx = effects();
    Session::new(Cursor::new(input), &mut out, &fx)
        .run()
        .unwrap();
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l.strip_prefix("@ec-helper ").unwrap()).unwrap())
        .collect()
}

fn flat_for(def: &EffectDef, set: &[(&str, &[f64])]) -> Vec<f64> {
    with(def.params, [4.0, 2.0], set)
}

fn img_ref(offset: u64) -> Value {
    json!({"offset": offset, "width": 4, "height": 2, "origin": [0, 0], "scale": 1})
}

#[test]
fn every_effect_is_described() {
    let replies = converse(&[json!({"op": "describe"})]);
    let list = replies[0]["effects"].as_array().unwrap();
    assert_eq!(list.len(), 78);
    let names: Vec<&str> = list
        .iter()
        .map(|e| e["manifest"]["name"].as_str().unwrap())
        .collect();
    for n in ["M_FlowMotionBlur", "M_GlitchJitter", "M_FlowRetime", "M_Looks"] {
        assert!(names.contains(&n), "{n} missing");
    }
    assert!(replies[0]["errors"].as_array().unwrap().is_empty());
}

#[test]
fn a_time_effect_asks_for_another_frame_and_serves_nested_requests() {
    let cur = vec![[0.2f32, 0.2, 0.2, 1.0]; 8];
    let later = vec![[0.9f32, 0.1, 0.4, 1.0]; 8];
    let (path, off) = exchange("timejump", &[&cur, &later]);
    let def = &majestic_glitch_jitter::DEF;
    let set: &[(&str, &[f64])] = &[
        ("chance", &[100.0]),
        ("blur", &[0.0]),
        ("color", &[0.0]),
        ("light", &[0.0]),
        ("scale", &[0.0]),
        ("slide", &[0.0]),
        ("time", &[1.0]),
        ("timeFrames", &[2.0]),
        ("timeMax", &[4.0]),
        ("length", &[6.0]),
    ];
    let flat = flat_for(def, set);
    // A moment when the Time operator's twitch is up.
    let p = Params::new(def.params, &flat);
    let time = (0..300)
        .map(|i| i as f64 / 30.0)
        .find(|t| {
            majestic_glitch_jitter::twitch(&p, majestic_glitch_jitter::Op::Time, *t, 30.0).is_some_and(|tw| tw.envelope > 0.9)
        })
        .unwrap();
    let replies = converse(&[
        json!({"op": "hello", "version": 1, "frames": path.to_str().unwrap()}),
        json!({"op": "render", "effect": def.id, "instance": 1, "time": time, "frame": img_ref(off[0]),
               "layer_size": [4, 2], "flat": flat, "texts": [], "frame_rate": 30, "frame_range": [0, 10]}),
        // While the helper waits for the other frame, EffectCraft needs it for something else.
        json!({"op": "padding", "effect": "com.majestic.bloomglow", "instance": 2, "time": 0.0, "scale": 1.0,
               "layer_size": [4, 2], "flat": [], "texts": []}),
        json!({"op": "image", "image": img_ref(off[1])}),
        json!({"op": "shutdown"}),
    ]);
    let ops: Vec<&str> = replies.iter().map(|r| r["op"].as_str().unwrap()).collect();
    assert_eq!(ops, ["hello", "input_at", "padding", "done"]);
    // Forward (Direction: Forward), one to four frames.
    let frames = (replies[1]["time"].as_f64().unwrap() - time) * 30.0;
    assert!((0.99..=4.01).contains(&frames), "{frames} frames");
    // The jump shows that frame.
    assert_eq!(read_back(&path, off[0], 8), later);
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_nested_render_is_served_inside_a_callback() {
    let outer = vec![[0.5f32, 0.5, 0.5, 1.0]; 8];
    let inner = vec![[0.1f32, 0.2, 0.3, 1.0]; 8];
    let (path, off) = exchange("nested", &[&outer, &inner]);
    let retime = &majestic_flow_retime::DEF;
    let vignette = &majestic_lens_vignette::DEF;
    let replies = converse(&[
        json!({"op": "hello", "version": 1, "frames": path.to_str().unwrap()}),
        // Retime at layer time 0: source frame 0, no speed integral, one input_at.
        json!({"op": "render", "effect": retime.id, "instance": 1, "time": 0.0, "frame": img_ref(off[0]),
               "layer_size": [4, 2], "flat": flat_for(retime, &[]), "texts": [], "frame_rate": 30, "frame_range": [0, 10]}),
        // Producing that frame needs another render by this helper.
        json!({"op": "render", "effect": vignette.id, "instance": 2, "time": 0.0, "frame": img_ref(off[1]),
               "layer_size": [4, 2], "flat": flat_for(vignette, &[]), "texts": [], "frame_rate": 30, "frame_range": null}),
        json!({"op": "image", "image": img_ref(off[1])}),
        json!({"op": "shutdown"}),
    ]);
    let ops: Vec<&str> = replies.iter().map(|r| r["op"].as_str().unwrap()).collect();
    assert_eq!(ops, ["hello", "input_at", "done", "done"], "{replies:?}");
    assert_eq!(replies[1]["time"], 0.0);
    // The retimed frame is the (vignetted) source frame.
    assert_eq!(read_back(&path, off[0], 8), read_back(&path, off[1], 8));
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_retime_between_frames_reads_two_source_frames() {
    let a = vec![[0.0f32, 0.0, 0.0, 1.0]; 8];
    let b = vec![[1.0f32, 1.0, 1.0, 1.0]; 8];
    let (path, off) = exchange("retime", &[&a, &a, &b]);
    let def = &majestic_flow_retime::DEF;
    // Frame Blend at half speed, layer time 1/30: source frame 0.5; the speed integral asks
    // for the parameters at the start.
    let flat = flat_for(def, &[("method", &[1.0])]);
    let replies = converse(&[
        json!({"op": "hello", "version": 1, "frames": path.to_str().unwrap()}),
        json!({"op": "render", "effect": def.id, "instance": 1, "time": 1.0 / 30.0, "frame": img_ref(off[0]),
               "layer_size": [4, 2], "flat": flat.clone(), "texts": [], "frame_rate": 30, "frame_range": [0, 10]}),
        json!({"op": "params", "values": [flat, []]}),
        json!({"op": "image", "image": img_ref(off[1])}),
        json!({"op": "image", "image": img_ref(off[2])}),
        json!({"op": "shutdown"}),
    ]);
    let ops: Vec<&str> = replies.iter().map(|r| r["op"].as_str().unwrap()).collect();
    assert_eq!(
        ops,
        ["hello", "params_at", "input_at", "input_at", "done"],
        "{replies:?}"
    );
    assert_eq!(replies[2]["time"], 0.0);
    assert!((replies[3]["time"].as_f64().unwrap() - 1.0 / 30.0).abs() < 1e-12);
    for p in read_back(&path, off[0], 8) {
        assert!((p[0] - 0.5).abs() < 1e-6, "{p:?}");
    }
    std::fs::remove_file(&path).ok();
}

#[test]
fn stdin_closing_during_a_callback_ends_the_session_with_an_error() {
    let cur = vec![[0.2f32; 4]; 8];
    let (path, off) = exchange("closed", &[&cur]);
    let def = &majestic_flow_motion_blur::DEF;
    let input = format!(
        "{}\n{}\n",
        json!({"op": "hello", "version": 1, "frames": path.to_str().unwrap()}),
        json!({"op": "render", "effect": def.id, "instance": 1, "time": 1.0, "frame": img_ref(off[0]),
               "layer_size": [4, 2], "flat": flat_for(def, &[]), "texts": [], "frame_rate": 30})
    );
    let fx = effects();
    let mut out = vec![];
    assert!(
        Session::new(Cursor::new(input), &mut out, &fx)
            .run()
            .is_err()
    );
    std::fs::remove_file(&path).ok();
}

#[test]
fn neighbours_are_resampled_onto_the_frame_grid_like_effectcraft() {
    // A 2 × 1 image with origin (−1, 0), at the same scale, read on a 4 × 1 grid with origin
    // (0, 0): grid pixel x reads source pixel x − 1.
    let src = [[1.0f32, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0]];
    let r = ImageRef {
        offset: 0,
        width: 2,
        height: 1,
        origin: [-1.0, 0.0],
        scale: 1.0,
    };
    let grid = ImageRef {
        offset: 0,
        width: 4,
        height: 1,
        origin: [0.0, 0.0],
        scale: 1.0,
    };
    let got = on_grid(src.to_vec(), &r, &grid);
    assert_eq!(got[0], [0.0; 4]);
    assert_eq!(got[1], src[0]);
    assert_eq!(got[2], src[1]);
    assert_eq!(got[3], [0.0; 4]);
    // The same placement gives the pixels unchanged.
    assert_eq!(on_grid(src.to_vec(), &r, &r), src.to_vec());
}

#[test]
fn the_time_only_copy_serves_just_the_time_effects() {
    let names = |stem| {
        served_as(stem)
            .iter()
            .map(|e| e.def.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(Some("effectcraft-helper-majestic-time")),
        ["M_FlowMotionBlur", "M_GlitchJitter", "M_FlowRetime", "M_TimeTools", "M_Deflicker", "M_Feedback", "M_EditTools", "M_LayerMix",
         "M_MoCurves", "M_CleanPlate", "M_TrackedWhip", "M_DepthFX", "M_LutStack", "M_Looks"]
    );
    assert_eq!(names(Some("EFFECTCRAFT-HELPER-MAJESTIC-TIME")).len(), 14);
    assert_eq!(names(Some("effectcraft-helper-majestic")).len(), 78);
    assert_eq!(names(None).len(), 78);
}

#[test]
fn motion_blur_on_an_adjustment_layer_says_to_pick_a_motion_source() {
    let cur = vec![[0.2f32, 0.2, 0.2, 1.0]; 8];
    let (path, off) = exchange("adjustment", &[&cur]);
    let def = &majestic_flow_motion_blur::DEF;
    let replies = converse(&[
        json!({"op": "hello", "version": 1, "frames": path.to_str().unwrap()}),
        json!({"op": "render", "effect": def.id, "instance": 1, "time": 1.0, "frame": img_ref(off[0]),
               "layer_size": [4, 2], "flat": flat_for(def, &[]), "texts": [], "frame_rate": 30, "frame_range": [0, 10]}),
        // An adjustment layer: EffectCraft has no input at other times.
        json!({"op": "image", "image": null}),
        json!({"op": "image", "image": null}),
        json!({"op": "shutdown"}),
    ]);
    let ops: Vec<&str> = replies.iter().map(|r| r["op"].as_str().unwrap()).collect();
    assert_eq!(ops, ["hello", "input_at", "input_at", "error"]);
    let message = replies[3]["message"].as_str().unwrap();
    assert!(message.contains("Motion Source"), "{message}");
    assert_eq!(
        read_back(&path, off[0], 8),
        cur,
        "the picture is left as it was"
    );
    std::fs::remove_file(&path).ok();
}

#[test]
fn motion_blur_with_a_motion_source_reads_that_layer() {
    let cur = vec![[0.2f32, 0.2, 0.2, 1.0]; 8];
    let (path, off) = exchange("source", &[&cur, &cur, &cur, &cur]);
    let def = &majestic_flow_motion_blur::DEF;
    let replies = converse(&[
        json!({"op": "hello", "version": 1, "frames": path.to_str().unwrap()}),
        json!({"op": "render", "effect": def.id, "instance": 1, "time": 1.0, "frame": img_ref(off[0]),
               "layer_size": [4, 2], "flat": flat_for(def, &[("source", &[4.0])]), "texts": [],
               "frame_rate": 30, "frame_range": [0, 10]}),
        json!({"op": "image", "image": img_ref(off[1])}),
        json!({"op": "image", "image": img_ref(off[2])}),
        json!({"op": "image", "image": img_ref(off[3])}),
        json!({"op": "shutdown"}),
    ]);
    let ops: Vec<&str> = replies.iter().map(|r| r["op"].as_str().unwrap()).collect();
    assert_eq!(
        ops,
        ["hello", "layer_input", "layer_input", "layer_input", "done"],
        "{replies:?}"
    );
    for r in &replies[1..4] {
        assert_eq!(r["param"], "source");
    }
    // The current frame, the previous one, then the next one of the chosen layer.
    let times: Vec<f64> = replies[1..4]
        .iter()
        .map(|r| r["time"].as_f64().unwrap())
        .collect();
    assert!((times[0] - 1.0).abs() < 1e-12);
    assert!((times[1] - (1.0 - 1.0 / 30.0)).abs() < 1e-12);
    assert!((times[2] - (1.0 + 1.0 / 30.0)).abs() < 1e-12);
    // A still source: nothing moves, so the picture is unchanged.
    assert_eq!(read_back(&path, off[0], 8), cur);
    std::fs::remove_file(&path).ok();
}

#[test]
fn m_looks_gets_its_lut_path_from_the_texts() {
    let px = vec![[0.2f32, 0.6, 0.9, 1.0]; 8];
    let (path, off) = exchange("looks", &[&px, &px]);
    // An inverting 2³ cube.
    let cube = std::env::temp_dir().join(format!("majestic-helper-test-{}-inv.cube", std::process::id()));
    let mut text = String::from("LUT_3D_SIZE 2\n");
    for b in 0..2 {
        for g in 0..2 {
            for r in 0..2 {
                text.push_str(&format!("{} {} {}\n", 1 - r, 1 - g, 1 - b));
            }
        }
    }
    std::fs::write(&cube, text).unwrap();
    let def = &majestic_looks::DEF;
    let flat = flat_for(def, &[("lutOn", &[1.0])]);
    let replies = converse(&[
        json!({"op": "hello", "version": 1, "frames": path.to_str().unwrap()}),
        json!({"op": "render", "effect": def.id, "instance": 1, "time": 0.0, "frame": img_ref(off[0]),
               "layer_size": [4, 2], "flat": flat, "texts": [cube.to_str().unwrap()], "frame_rate": 30, "frame_range": null}),
        json!({"op": "render", "effect": def.id, "instance": 1, "time": 0.0, "frame": img_ref(off[1]),
               "layer_size": [4, 2], "flat": flat, "texts": ["C:/no/such/file.cube"], "frame_rate": 30, "frame_range": null}),
        json!({"op": "shutdown"}),
    ]);
    assert_eq!(replies[1]["op"], "done");
    let got = read_back(&path, off[0], 8)[0];
    assert!((got[0] - 0.8).abs() < 1e-4 && (got[1] - 0.4).abs() < 1e-4 && (got[2] - 0.1).abs() < 1e-4, "{got:?}");
    // A missing file: an error EffectCraft shows on the effect, and the frame untouched.
    assert_eq!(replies[2]["op"], "error");
    assert!(replies[2]["message"].as_str().unwrap().contains("LUT"));
    assert_eq!(read_back(&path, off[1], 8), px);
    std::fs::remove_file(&path).ok();
    std::fs::remove_file(&cube).ok();
}

#[test]
fn frames_read_while_the_next_is_made_arrive_in_order_and_stop_with_the_effect() {
    // Three echoes: one missing, one with a nested request before its answer.
    let grey = |v: f32| vec![[v, v, v, 1.0]; 8];
    let (cur, a, b) = (grey(0.1), grey(0.2), grey(0.4));
    let (path, off) = exchange("frames", &[&cur, &a, &b]);
    let def = &majestic_time_tools::DEF;
    let set: &[(&str, &[f64])] = &[("echoes", &[3.0]), ("step", &[1.0]), ("echoBlend", &[0.0]), ("decay", &[50.0])];
    let replies = converse(&[
        json!({"op": "hello", "version": 1, "frames": path.to_str().unwrap()}),
        json!({"op": "render", "effect": def.id, "instance": 1, "time": 1.0, "frame": img_ref(off[0]),
               "layer_size": [4, 2], "flat": flat_for(def, set), "texts": [], "frame_rate": 10, "frame_range": [0, 10]}),
        json!({"op": "image", "image": img_ref(off[1])}),
        json!({"op": "image", "image": null}),
        json!({"op": "ping"}),
        json!({"op": "image", "image": img_ref(off[2])}),
        json!({"op": "shutdown"}),
    ]);
    let ops: Vec<&str> = replies.iter().map(|r| r["op"].as_str().unwrap()).collect();
    assert_eq!(ops, ["hello", "input_at", "input_at", "input_at", "pong", "done"], "{replies:?}");
    for (r, t) in replies[1..4].iter().zip([0.9, 0.8, 0.7]) {
        assert!((r["time"].as_f64().unwrap() - t).abs() < 1e-9);
    }
    // Added at a half, a quarter (missing) and an eighth.
    let want = 0.1 + 0.2 * 0.5 + 0.4 * 0.125;
    assert!(read_back(&path, off[0], 8).iter().all(|p| (p[0] - want).abs() < 1e-5));
    std::fs::remove_file(&path).ok();
}
