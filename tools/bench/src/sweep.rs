//! `--sweep <plugin.wasm>`: every setting at its slider's top and at its limit, every option and
//! checkbox, in every style, against EffectCraft's limits for a plug-in: the instruction budget
//! and 1 GiB of memory. Past either the host drops the render and the effect does nothing.
//! Rendered as an eighth-size view of a 1920 × 1080 layer, so distances and cost per pixel are
//! those of the full frame.

use serde_json::Value;
use wasmi::{Config, Engine, Linker, Module, Store};

const W: usize = 240;
const H: usize = 135;
const FRAME: usize = W * H * 16;

/// What a render took: share of the budget, and frame-sized buffers of memory it needed.
fn render(engine: &Engine, module: &Module, flat: &[f64], px: &[u8]) -> Result<(f64, f64), String> {
    let budget = crate::FUEL_BASE + crate::FUEL_PER_PIXEL * (W * H) as u64;
    let mut store = Store::new(engine, ());
    store.set_fuel(budget).map_err(|e| e.to_string())?;
    let inst = Linker::<()>::new(engine).instantiate_and_start(&mut store, module).map_err(|e| e.to_string())?;
    let mem = inst.get_memory(&store, "memory").ok_or("no memory")?;
    let alloc = inst.get_typed_func::<i32, i32>(&store, "ec_alloc").map_err(|e| e.to_string())?;
    let before = mem.data_size(&store);
    let base = alloc.call(&mut store, (flat.len() * 8 + px.len()) as i32).map_err(|e| e.to_string())? as u32 as usize;
    let params: Vec<u8> = flat.iter().flat_map(|v| v.to_le_bytes()).collect();
    mem.write(&mut store, base, &params).map_err(|e| e.to_string())?;
    mem.write(&mut store, base + params.len(), px).map_err(|e| e.to_string())?;
    let f = inst.get_typed_func::<(i32, i32, i32, i32, i32, f64, f64), i32>(&store, "ec_render").map_err(|e| e.to_string())?;
    let r = f
        .call(&mut store, ((base + params.len()) as i32, W as i32, H as i32, base as i32, flat.len() as i32, 0.5, 0.125))
        .map_err(|e| format!("stopped: {}", e.to_string().lines().next().unwrap_or("")))?;
    if r != 0 {
        return Err(format!("result {r}"));
    }
    let left = store.get_fuel().map_err(|e| e.to_string())?;
    Ok(((budget - left) as f64 / budget as f64, (mem.data_size(&store) - before) as f64 / FRAME as f64))
}

pub fn sweep(path: &str) -> Result<(), String> {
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
    let mut style: Option<(usize, usize)> = None;
    for p in manifest["params"].as_array().ok_or("no params")? {
        let id = p["id"].as_str().unwrap_or("").to_string();
        let d = &p["default"];
        let num = |k: &str| p[k].as_f64().unwrap_or(0.0);
        let at = flat.len();
        match p["type"].as_str().unwrap_or("") {
            "point" => flat.extend([d[0].as_f64().unwrap_or(0.5) * W as f64, d[1].as_f64().unwrap_or(0.5) * H as f64]),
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
    let px: Vec<u8> = (0..W * H)
        .flat_map(|i| {
            let (x, y) = ((i % W) as f32, (i / W) as f32);
            let v = 0.5 + 0.5 * (x * 0.21).sin() * (y * 0.13).cos();
            [v, 1.0 - v, v * v, 1.0]
        })
        .flat_map(f32::to_le_bytes)
        .collect();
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
