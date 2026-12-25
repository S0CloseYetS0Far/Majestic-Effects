//! Cost of one frame of a Majestic plug-in in EffectCraft's interpreter (see Cargo.toml).

mod sweep;

use std::time::Instant;
use wasmi::{Config, Engine, Linker, Module, Store};

/// EffectCraft 0.24's budget: 50 M + 20 000 per pixel.
const FUEL_BASE: u64 = 50_000_000;
const FUEL_PER_PIXEL: u64 = 20_000;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--sweep") {
        return args[1..].iter().try_for_each(|p| sweep::sweep(p, 0));
    }
    if let [mix, count, plugins @ ..] = args.as_slice()
        && mix == "--mix"
    {
        let count = count.parse().map_err(|e| format!("{e}"))?;
        return plugins.iter().try_for_each(|p| sweep::sweep(p, count));
    }
    let path = args.first().ok_or("usage: bench <plugin.wasm> [W H] [id=v,…]… | --sweep <plugin.wasm>… | --mix <count> <plugin.wasm>…")?;
    let (mut w, mut h) = (1920usize, 1080usize);
    let mut rest = &args[1..];
    if rest.len() >= 2 && rest[0].parse::<usize>().is_ok() {
        w = rest[0].parse().map_err(|e| format!("{e}"))?;
        h = rest[1].parse().map_err(|e| format!("{e}"))?;
        rest = &rest[2..];
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, &bytes[..]).map_err(|e| e.to_string())?;
    let mut store = Store::new(&engine, ());
    store.set_fuel(u64::MAX / 2).map_err(|e| e.to_string())?;
    let inst = Linker::<()>::new(&engine).instantiate_and_start(&mut store, &module).map_err(|e| e.to_string())?;
    let mem = inst.get_memory(&store, "memory").ok_or("no memory")?;
    let mp_f = inst.get_typed_func::<(), i32>(&store, "ec_manifest_ptr").map_err(|e| e.to_string())?;
    let ml_f = inst.get_typed_func::<(), i32>(&store, "ec_manifest_len").map_err(|e| e.to_string())?;
    let mp = mp_f.call(&mut store, ()).map_err(|e| e.to_string())?;
    let ml = ml_f.call(&mut store, ()).map_err(|e| e.to_string())?;
    let mut text = vec![0u8; ml as usize];
    mem.read(&store, mp as usize, &mut text).map_err(|e| e.to_string())?;
    let manifest: serde_json::Value = serde_json::from_slice(&text).map_err(|e| e.to_string())?;

    // Default parameters, flattened like EffectCraft does, then the overrides.
    let mut flat = Vec::new();
    for p in manifest["params"].as_array().ok_or("no params")? {
        let id = p["id"].as_str().unwrap_or("");
        let over: Option<Vec<f64>> = rest.iter().find_map(|a| a.strip_prefix(&format!("{id}=")).map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()));
        let d = &p["default"];
        let vals: Vec<f64> = match p["type"].as_str().unwrap_or("") {
            "point" => vec![d[0].as_f64().unwrap_or(0.5) * w as f64, d[1].as_f64().unwrap_or(0.5) * h as f64],
            "color" => (0..4).map(|i| d[i].as_f64().unwrap_or(1.0)).collect(),
            "checkbox" => vec![if d.as_bool().unwrap_or(false) { 1.0 } else { 0.0 }],
            _ => vec![d.as_f64().unwrap_or(0.0)],
        };
        flat.extend(over.unwrap_or(vals));
    }

    // A test picture: black, with a few white bars and a soft disc (like bright text).
    let mut px = vec![0f32; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f64 / w as f64, y as f64 / h as f64);
            let bars = (0.3..0.7).contains(&v) && ((u * 14.0) as usize % 2 == 0) && (0.15..0.85).contains(&u);
            let d = ((u - 0.5).powi(2) * 3.0 + (v - 0.5).powi(2)).sqrt();
            let val = if bars { 1.0 } else { (0.2 - d).max(0.0) as f32 * 2.0 };
            let i = (y * w + x) * 4;
            px[i..i + 4].copy_from_slice(&[val, val, val, 1.0]);
        }
    }
    // ABI 2 modules also get the previous and next frames: the picture moved 6 px left and right.
    let abi = inst
        .get_typed_func::<(), i32>(&store, "ec_api_version")
        .and_then(|f| f.call(&mut store, ()))
        .unwrap_or(1);
    let shift = |dx: isize| -> Vec<f32> {
        let mut o = vec![0f32; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let sx = x as isize - dx;
                if (0..w as isize).contains(&sx) {
                    let (i, j) = ((y * w + x) * 4, (y * w + sx as usize) * 4);
                    o[i..i + 4].copy_from_slice(&px[j..j + 4]);
                }
            }
        }
        o
    };
    let frames = if abi == 2 { vec![px.clone(), shift(-6), shift(6)] } else { vec![px.clone()] };
    let total = flat.len() * 8 + frames.len() * px.len() * 4;
    let alloc = inst.get_typed_func::<i32, i32>(&store, "ec_alloc").map_err(|e| e.to_string())?;
    let base = alloc.call(&mut store, total as i32).map_err(|e| e.to_string())? as u32 as usize;
    let mut buf = Vec::with_capacity(total);
    flat.iter().for_each(|v| buf.extend_from_slice(&v.to_le_bytes()));
    frames.iter().flatten().for_each(|v| buf.extend_from_slice(&v.to_le_bytes()));
    mem.write(&mut store, base, &buf).map_err(|e| e.to_string())?;
    let px_ptr = (base + flat.len() * 8) as i32;
    let frame_bytes = (px.len() * 4) as i32;
    let before = store.get_fuel().map_err(|e| e.to_string())?;
    let t = Instant::now();
    // SCALE=0.125 renders as a preview an eighth the size of the layer; TIME is in seconds.
    let env = |name: &str, or: f64| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (scale, time) = (env("SCALE", 1.0), env("TIME", 0.0));
    let r = if abi == 2 {
        let render = inst
            .get_typed_func::<(i32, i32, i32, i32, i32, f64, f64, i32, f64, i32, f64, i32), i32>(&store, "ec_render2")
            .map_err(|e| e.to_string())?;
        let args = (px_ptr, w as i32, h as i32, base as i32, flat.len() as i32, 1.0, scale, px_ptr + frame_bytes, 1.0 - 1.0 / 30.0, px_ptr + 2 * frame_bytes, 1.0 + 1.0 / 30.0, 3);
        render.call(&mut store, args).map_err(|e| e.to_string())?
    } else {
        let render = inst.get_typed_func::<(i32, i32, i32, i32, i32, f64, f64), i32>(&store, "ec_render").map_err(|e| e.to_string())?;
        render.call(&mut store, (px_ptr, w as i32, h as i32, base as i32, flat.len() as i32, time, scale)).map_err(|e| e.to_string())?
    };
    let secs = t.elapsed().as_secs_f64();
    let used = before - store.get_fuel().map_err(|e| e.to_string())?;
    // EffectCraft gives ABI 2 modules the budget of all three frames.
    let budget = FUEL_BASE + FUEL_PER_PIXEL * (w * h * frames.len()) as u64;
    println!(
        "{} {}x{} {:?}: result {r}, {:.2} s, fuel {:.2} G = {:.0}/px ({:.0} % of EffectCraft's budget), {} MB",
        manifest["name"].as_str().unwrap_or("?"),
        w,
        h,
        rest,
        secs,
        used as f64 / 1e9,
        used as f64 / (w * h) as f64,
        used as f64 / budget as f64 * 100.0,
        mem.data_size(&store) >> 20
    );
    Ok(())
}
