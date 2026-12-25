//! `--sweep <plugin.wasm>`: every setting at its slider's top and at its limit, every option and
//! checkbox, in every style, against EffectCraft's limits for a plug-in: the instruction budget
//! and 1 GiB of memory. Past either the host drops the render and the effect does nothing.
//! Rendered as an eighth-size view of a 1920 × 1080 layer, so distances and cost per pixel are
//! those of the full frame.
//!
//! `--mix <count> <plugin.wasm>`: that many random combinations of settings within the sliders,
//! each one that fails cut down to the settings that matter.

use serde_json::Value;
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};

const W: usize = 240;
const H: usize = 135;

/// What a render took: share of the budget, and frame-sized buffers of memory it needed.
fn render(engine: &Engine, module: &Module, flat: &[f64], px: &[u8]) -> Result<(f64, f64), String> {
    render_at(engine, module, flat, px, W, H)
}

/// [`render`] of a `w` × `h` view of the 1920 × 1080 layer, with 1 GiB of memory at most.
fn render_at(engine: &Engine, module: &Module, flat: &[f64], px: &[u8], w: usize, h: usize) -> Result<(f64, f64), String> {
    let budget = crate::FUEL_BASE + crate::FUEL_PER_PIXEL * (w * h) as u64;
    let mut store = Store::new(engine, StoreLimitsBuilder::new().memory_size(1 << 30).build());
    store.limiter(|l| l);
    // (Ten times the budget, to say by how much it was missed.)
    store.set_fuel(budget * 10).map_err(|e| e.to_string())?;
    let inst = Linker::<StoreLimits>::new(engine).instantiate_and_start(&mut store, module).map_err(|e| e.to_string())?;
    let mem = inst.get_memory(&store, "memory").ok_or("no memory")?;
    let alloc = inst.get_typed_func::<i32, i32>(&store, "ec_alloc").map_err(|e| e.to_string())?;
    let before = mem.data_size(&store);
    let base = alloc.call(&mut store, (flat.len() * 8 + px.len()) as i32).map_err(|e| e.to_string())? as u32 as usize;
    let params: Vec<u8> = flat.iter().flat_map(|v| v.to_le_bytes()).collect();
    mem.write(&mut store, base, &params).map_err(|e| e.to_string())?;
    mem.write(&mut store, base + params.len(), px).map_err(|e| e.to_string())?;
    let f = inst.get_typed_func::<(i32, i32, i32, i32, i32, f64, f64), i32>(&store, "ec_render").map_err(|e| e.to_string())?;
    let r = f
        .call(&mut store, ((base + params.len()) as i32, w as i32, h as i32, base as i32, flat.len() as i32, 0.5, w as f64 / 1920.0))
        .map_err(|e| format!("stopped: {}", e.to_string().lines().next().unwrap_or("")))?;
    if r != 0 {
        return Err(format!("result {r}"));
    }
    let left = store.get_fuel().map_err(|e| e.to_string())?;
    Ok(((budget * 10 - left) as f64 / budget as f64, (mem.data_size(&store) - before) as f64 / (w * h * 16) as f64))
}

fn picture(w: usize, h: usize) -> Vec<u8> {
    (0..w * h)
        .flat_map(|i| {
            let (x, y) = ((i % w) as f32, (i / w) as f32);
            let v = 0.5 + 0.5 * (x * 0.21).sin() * (y * 0.13).cos();
            [v, 1.0 - v, v * v, 1.0]
        })
        .flat_map(f32::to_le_bytes)
        .collect()
}

/// Frames of memory a plug-in may take: 1 GiB at 4K.
const MEMORY: f64 = 7.7;

pub fn sweep(path: &str, mix: usize) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, &bytes[..]).map_err(|e| e.to_string())?;
    let manifest = manifest(&engine, &module)?;
    let name = manifest["name"].as_str().unwrap_or("?").to_string();
    // Each parameter's id, place in the flat list, and the values to try.
    let mut flat: Vec<f64> = vec![];
    let mut tries: Vec<(String, usize, Vec<f64>)> = vec![];
    let mut points: Vec<usize> = vec![];
    let mut style: Option<(usize, usize)> = None;
    for p in manifest["params"].as_array().ok_or("no params")? {
        let id = p["id"].as_str().unwrap_or("").to_string();
        let d = &p["default"];
        let num = |k: &str| p[k].as_f64().unwrap_or(0.0);
        let at = flat.len();
        match p["type"].as_str().unwrap_or("") {
            "point" => {
                points.extend([at, at + 1]);
                flat.extend([d[0].as_f64().unwrap_or(0.5) * W as f64, d[1].as_f64().unwrap_or(0.5) * H as f64]);
            }
            "color" => flat.extend((0..4).map(|i| d[i].as_f64().unwrap_or(1.0))),
            "checkbox" => {
                let on = d.as_bool().unwrap_or(false);
                flat.push(f64::from(u8::from(on)));
                tries.push((id, at, vec![f64::from(u8::from(!on))]));
            }
            "popup" => {
                flat.push(d.as_f64().unwrap_or(0.0));
                let n = p["options"].as_array().map_or(0, Vec::len);
                if style.is_none() {
                    style = Some((at, n));
                } else {
                    tries.push((id, at, (0..n).map(|v| v as f64).collect()));
                }
            }
            _ if id == "progress" => flat.push(50.0),
            _ => {
                flat.push(d.as_f64().unwrap_or(0.0));
                if p["type"] == "slider" {
                    tries.push((id, at, vec![num("sliderMax"), num("max")]));
                } else {
                    tries.push((id, at, vec![37.0]));
                }
            }
        }
    }
    let px = picture(W, H);
    if mix > 0 {
        return mixes(&engine, &module, &name, mix, &flat, &tries, style, &px, &points);
    }
    let (mut n, mut most, mut buffers) = (0, (0.0, String::new()), (0.0, String::new()));
    let mut bad = vec![];
    for s in 0..style.map_or(1, |s| s.1) {
        let mut base = flat.clone();
        if let Some((at, _)) = style {
            base[at] = s as f64;
        }
        let mut cases = vec![(format!("style {s}"), base.clone())];
        for (id, at, values) in &tries {
            for v in values {
                let mut f = base.clone();
                f[*at] = *v;
                cases.push((format!("style {s}, {id}={v}"), f));
            }
        }
        for (what, f) in cases {
            n += 1;
            match render(&engine, &module, &f, &px) {
                Ok((fuel, _)) if fuel > 1.0 => bad.push(format!("{what}: {:.0} % of the budget", fuel * 100.0)),
                Ok((fuel, mem)) => {
                    if fuel > most.0 {
                        most = (fuel, what.clone());
                    }
                    if mem > buffers.0 {
                        buffers = (mem, what.clone());
                    }
                }
                Err(e) => bad.push(format!("{what}: {e}")),
            }
        }
    }
    println!(
        "{name:<18} {n} renders, {} stopped; most budget {:.0} % ({}); most memory {:.1} frames ({})",
        bad.len(),
        most.0 * 100.0,
        most.1,
        buffers.0,
        buffers.1
    );
    for b in bad.iter().take(12) {
        println!("  STOPPED {b}");
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn mixes(
    engine: &Engine,
    module: &Module,
    name: &str,
    count: usize,
    flat: &[f64],
    tries: &[(String, usize, Vec<f64>)],
    style: Option<(usize, usize)>,
    px: &[u8],
    points: &[usize],
) -> Result<(), String> {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut unit = move || {
        seed ^= seed >> 12;
        seed ^= seed << 25;
        seed ^= seed >> 27;
        (seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f64 / (1u64 << 24) as f64
    };
    let fails = |f: &[f64]| match render(engine, module, f, px) {
        Ok((fuel, _)) if fuel > 1.0 => Some(format!("{:.0} % of the budget", fuel * 100.0)),
        Ok((_, mem)) if mem > MEMORY => Some(format!("{mem:.1} frames of memory")),
        Ok(_) => None,
        Err(e) => Some(e),
    };
    let mut bad: Vec<String> = vec![];
    let mut big = None;
    for _ in 0..count {
        let mut f = flat.to_vec();
        if let Some((at, n)) = style {
            f[at] = (unit() * n as f64).floor();
        }
        for (_, at, values) in tries {
            if unit() < 0.4 {
                // Sliders: anything up to the top of the slider, often the top itself.
                f[*at] = match values.as_slice() {
                    [top, max] if *top != 0.0 && max >= top => if unit() < 0.5 { *top } else { f[*at] + (top - f[*at]) * unit() },
                    v => v[(unit() * v.len() as f64) as usize],
                };
            }
        }
        let Some(mut why) = fails(&f) else { continue };
        for (_, at, _) in tries {
            let was = std::mem::replace(&mut f[*at], flat[*at]);
            // (Only what fails the same way counts.)
            if was != flat[*at] && !fails(&f).is_some_and(|w| w.ends_with("memory") == why.ends_with("memory")) {
                f[*at] = was;
            }
        }
        // Too much memory only counts if it is on a real 4K frame.
        if why.ends_with("memory") {
            let big = big.get_or_insert_with(|| picture(3840, 2160));
            let mut at_4k = f.clone();
            points.iter().for_each(|at| at_4k[*at] *= 16.0);
            match render_at(engine, module, &at_4k, big, 3840, 2160) {
                Ok((_, mem)) if mem * 3840.0 * 2160.0 * 16.0 <= 1e9 => continue,
                Ok(_) => why += ", at 4K just under 1 GiB",
                Err(e) => why += &format!(", at 4K {e}"),
            }
        }
        let set: Vec<String> = tries.iter().filter(|t| f[t.1] != flat[t.1]).map(|t| format!("{}={:.4}", t.0, f[t.1])).collect();
        if std::env::var_os("MIX_DEBUG").is_some() {
            eprintln!("{f:?}");
        }
        let line = format!("style {}: {} | {why}", style.map_or(0.0, |s| f[s.0]), set.join(" "));
        if !bad.contains(&line) {
            bad.push(line);
        }
    }
    println!("{name:<18} {count} mixes, {} kinds stopped", bad.len());
    for b in bad.iter().take(20) {
        println!("  STOPPED {b}");
    }
    Ok(())
}

/// The plug-in's manifest.
fn manifest(engine: &Engine, module: &Module) -> Result<Value, String> {
    let mut store = Store::new(engine, ());
    store.set_fuel(u64::MAX / 2).map_err(|e| e.to_string())?;
    let inst = Linker::<()>::new(engine).instantiate_and_start(&mut store, module).map_err(|e| e.to_string())?;
    let mem = inst.get_memory(&store, "memory").ok_or("no memory")?;
    let mut call = |f: &str| -> Result<usize, String> {
        let f = inst.get_typed_func::<(), i32>(&store, f).map_err(|e| e.to_string())?;
        f.call(&mut store, ()).map(|v| v as u32 as usize).map_err(|e| e.to_string())
    };
    let (at, len) = (call("ec_manifest_ptr")?, call("ec_manifest_len")?);
    let mut text = vec![0u8; len];
    mem.read(&store, at, &mut text).map_err(|e| e.to_string())?;
    serde_json::from_slice(&text).map_err(|e| e.to_string())
}
