// M_EaseGraph: a curve editor for keyframe easing, as a dockable panel (Majestic VFX).
//
// Window > Majestic VFX > M_EaseGraph.jsx docks it; File > Scripts > Majestic VFX > M_EaseGraph.jsx (the
// same file, installed twice) opens it floating and takes a keyboard shortcut. Opened, it shows
// the curve of the selected keyframes. Drag the two handles of the curve, then Apply it to the
// selected keyframes; type or paste a cubic-bezier; keep the curves you like in My curves (click
// one to load it, double-click to apply it), which holds only the curves you saved.
// Original work for the Majestic VFX pack; it uses only After Effects' documented scripting API
// (comp.selectedProperties, Property.selectedKeys, keyIn/OutTemporalEase, setTemporalEaseAtKey
// with KeyframeEase, setInterpolationTypeAtKey, app.settings, app.scheduleTask, ScriptUI with
// onDraw and mouse events) as implemented by EffectCraft, and EffectCraft's documented
// app.run("scriptui.list") to see whether it is open already.
//
// ## The maths
//
// A keyframe's temporal ease is one cubic Bezier per segment. Take the segment from key A
// (time tA, value vA) to key B (tB, vB), its duration T = tB - tA, its change D = vB - vA and its
// average speed S = D / T. A's outgoing side has an influence iA (a fraction of T) and a speed
// sA, B's incoming side iB and sB, and the value graph is the Bezier
//
//     P0 = (tA, vA)   P1 = (tA + iA T, vA + sA iA T)   P2 = (tB - iB T, vB - sB iB T)   P3 = (tB, vB)
//
// Divided by T and D it becomes the normalised graph this panel draws, keys at (0, 0) and
// (1, 1) and handles at
//
//     (x1, y1) = (iA, (sA / S) iA)          (x2, y2) = (1 - iB, 1 - (sB / S) iB)
//
// which is a CSS-style cubic-bezier(x1, y1, x2, y2). So one curve fits any segment: applied, it
// sets  iA = x1,  sA = S y1 / x1,  iB = 1 - x2,  sB = S (1 - y2) / (1 - x2)  (influences in
// percent for KeyframeEase), and read back from keys the same equations run the other way.
// S is per dimension for values with several (Scale, colours), the length of the motion path
// over T for spatial ones (Position; their ease is one speed along the path), and 1 / T for
// shapes, which ease their overall progress. A key's influence must be 0.1-100 %, so x1 is kept
// in [0.001, 1] and x2 in [0, 0.999]; y may leave [0, 1] (overshoot: a negative speed). Linear
// is the curve whose two speeds are S (y1 = x1, y2 = x2); it is applied as Linear interpolation.
//
// Progress at a fraction x of the segment solves x(t) = x for t by bisection (x(t) increases
// when x1, x2 are in [0, 1]) and returns y(t); speed relative to S is y'(t) / x'(t).
//
// Applying, Ease picks the sides: In eases each selected key's incoming side with the curve's
// (x2, y2) half, Out its outgoing side with the (x1, y1) half, In-Out both. A side is eased when
// it has a neighbouring key (selected or not; the neighbour isn't changed), so a selected pair
// gets the whole curve and a single key works too. The other side of each key keeps playing as
// it did. Roving keys are skipped (they pass speed straight through, so an ease wouldn't play).
// All of it is one undo step.
//
// User curves are kept with app.settings, section "Majestic EaseGraph", key "presets":
// {"version": 1, "presets": [{"name": ..., "bezier": [x1, y1, x2, y2]}]}; the panel's options
// under key "options".

(function monEaseGraph(thisObj) {
  var SECTION = "Majestic EaseGraph";
  var TITLE = "M_EaseGraph";
  var MAX_NAME = 48;
  var MAX_SPEED = 1000; // a side's speed, relative to the segment's average speed
  var MIN_X = 0.001; // 0.1 % influence
  var LINEAR_BEZIER = [1 / 3, 1 / 3, 2 / 3, 2 / 3];

  // ------------------------------------------------------------------ curves

  function finite(v) {
    return typeof v === "number" && isFinite(v);
  }

  function clamp(v, lo, hi) {
    return Math.min(hi, Math.max(lo, v));
  }

  // The curve with its handles where a keyframe can put them; null when a number is missing.
  function sanitized(b) {
    if (!(b instanceof Array) || b.length !== 4) return null;
    for (var i = 0; i < 4; i++) if (!finite(b[i])) return null;
    var x1 = clamp(b[0], MIN_X, 1), x2 = clamp(b[2], 0, 1 - MIN_X);
    // Speeds within ±MAX_SPEED: |y1| <= MAX_SPEED x1, |1 - y2| <= MAX_SPEED (1 - x2).
    var y1 = clamp(b[1], -MAX_SPEED * x1, MAX_SPEED * x1);
    var y2 = 1 - clamp(1 - b[3], -MAX_SPEED * (1 - x2), MAX_SPEED * (1 - x2));
    return [x1, y1, x2, y2];
  }

  // cubic-bezier -> the Keyframe Velocity terms (influence in percent, speed relative to S).
  function toEase(b) {
    var x1 = b[0], y1 = b[1], i2 = 1 - b[2];
    return { outInfluence: 100 * x1, outSpeed: y1 / x1, inInfluence: 100 * i2, inSpeed: (1 - b[3]) / i2 };
  }

  function fromEase(e) {
    var i1 = e.outInfluence / 100, i2 = e.inInfluence / 100;
    return sanitized([i1, e.outSpeed * i1, 1 - i2, 1 - e.inSpeed * i2]);
  }

  function isLinear(b) {
    var e = toEase(b);
    return Math.abs(e.outSpeed - 1) < 1e-3 && Math.abs(e.inSpeed - 1) < 1e-3;
  }

  function bez(a, b, t) {
    var u = 1 - t;
    return 3 * u * u * t * a + 3 * u * t * t * b + t * t * t;
  }

  function bezSlope(a, b, t) {
    var u = 1 - t;
    return 3 * u * u * a + 6 * u * t * (b - a) + 3 * t * t * (1 - b);
  }

  // The Bezier parameter t where x(t) = x.
  function solve(b, x) {
    var lo = 0, hi = 1;
    for (var i = 0; i < 40; i++) {
      var t = (lo + hi) / 2;
      if (bez(b[0], b[2], t) < x) lo = t;
      else hi = t;
    }
    return (lo + hi) / 2;
  }

  // Progress (0 at the first key, 1 at the second) at fraction x of the segment.
  function progress(b, x) {
    if (x <= 0) return 0;
    if (x >= 1) return 1;
    return bez(b[1], b[3], solve(b, x));
  }

  // Speed at fraction x, relative to the segment's average speed.
  function speed(b, x) {
    var t = solve(b, clamp(x, 0, 1));
    var dx = bezSlope(b[0], b[2], t), dy = bezSlope(b[1], b[3], t);
    if (Math.abs(dx) < 1e-9) {
      // At a handle with zero influence-side length (x1 = 0 or x2 = 1) the slope is the handle's.
      return t < 0.5 ? b[1] / Math.max(b[0], MIN_X) : (1 - b[3]) / Math.max(1 - b[2], MIN_X);
    }
    return dy / dx;
  }

  // The same motion played backwards: the handles swap and mirror through (0.5, 0.5).
  function reversed(b) {
    return [1 - b[2], 1 - b[3], 1 - b[0], 1 - b[1]];
  }

  function round(v, places) {
    var f = Math.pow(10, places);
    var r = Math.round(v * f) / f;
    return String(r === 0 ? 0 : r);
  }

  function formatBezier(b) {
    return round(b[0], 3) + ", " + round(b[1], 3) + ", " + round(b[2], 3) + ", " + round(b[3], 3);
  }

  // "0.42, 0, 0.58, 1", "cubic-bezier(.42,0,.58,1)", "[0.42 0 0.58 1]"...: the first four
  // numbers; null without four.
  function parseBezier(text) {
    var m = String(text === undefined || text === null ? "" : text).match(/[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?/gi);
    if (!m || m.length < 4) return null;
    return sanitized([parseFloat(m[0]), parseFloat(m[1]), parseFloat(m[2]), parseFloat(m[3])]);
  }

  // Shift while dragging flattens a handle (speed 0 at its key) onto the nearer of the keys'
  // levels: y = 0, the level of the first key, or y = 1, the second's. The first handle on 0
  // eases out of the first key; on 1 it reaches the full change at once (a hold-like jump that
  // then rests); the second handle the same at the other end.
  function nearestLevel(y) {
    return y < 0.5 ? 0 : 1;
  }

  function preset(name, b) {
    return { name: name, bezier: b };
  }

  // The curve the panel starts on: After Effects' Easy Ease (33.3 % influence, speed 0).
  var START_BEZIER = [0.333, 0, 0.667, 1];

  function cleanName(name) {
    var n = String(name === undefined || name === null ? "" : name).replace(/^\s+|\s+$/g, "");
    return n.length > 0 && n.length <= MAX_NAME ? n : null;
  }

  function find(list, name) {
    for (var i = 0; i < list.length; i++) if (list[i].name.toLowerCase() === name.toLowerCase()) return i;
    return -1;
  }

  function readSetting(key) {
    try {
      if (!app.settings.haveSetting(SECTION, key)) return null;
      return JSON.parse(app.settings.getSetting(SECTION, key));
    } catch (e) {
      return null;
    }
  }

  function writeSetting(key, value) {
    try {
      app.settings.saveSetting(SECTION, key, JSON.stringify(value));
      return true;
    } catch (e) {
      return false;
    }
  }

  // The user's curves; entries that don't parse, have no usable name or repeat one are skipped.
  function loadUser() {
    var doc = readSetting("presets"), out = [];
    var list = doc && doc.presets instanceof Array ? doc.presets : [];
    for (var i = 0; i < list.length; i++) {
      var name = cleanName(list[i] && list[i].name), b = sanitized(list[i] && list[i].bezier);
      if (name && b && find(out, name) < 0) out.push(preset(name, b));
    }
    return out;
  }

  function saveUser(list) {
    var out = [];
    for (var i = 0; i < list.length; i++) out.push({ name: list[i].name, bezier: list[i].bezier });
    return writeSetting("presets", { version: 1, presets: out });
  }

  // ------------------------------------------------------------------ keyframes

  var BEZIER = KeyframeInterpolationType.BEZIER;
  var LINEAR = KeyframeInterpolationType.LINEAR;
  var HOLD = KeyframeInterpolationType.HOLD;

  // The selected properties of the active comp with selected keys that can ease: {prop, keys}.
  function selectedKeyed() {
    var comp = app.project.activeItem, out = [];
    if (!(comp instanceof CompItem)) return out;
    var props = comp.selectedProperties;
    for (var i = 0; i < props.length; i++) {
      var p = props[i];
      if (p.propertyType !== PropertyType.PROPERTY || p.numKeys < 2 || !p.isInterpolationTypeValid(BEZIER)) continue;
      var keys = p.selectedKeys;
      if (keys.length) out.push({ prop: p, keys: keys });
    }
    return out;
  }

  // Length of the motion path from a to b with the keys' spatial tangents (128 chords).
  function pathLength(a, outTangent, inTangent, b) {
    var n = Math.max(a.length, b.length), len = 0, prev = null, c = [];
    for (var d = 0; d < n; d++) {
      var a0 = a[d] || 0, b0 = b[d] || 0;
      c.push([a0, a0 + (outTangent[d] || 0), b0 + (inTangent[d] || 0), b0]);
    }
    for (var s = 0; s <= 128; s++) {
      var t = s / 128, u = 1 - t, pt = [];
      for (var e = 0; e < n; e++) pt.push(u * u * u * c[e][0] + 3 * u * u * t * c[e][1] + 3 * u * t * t * c[e][2] + t * t * t * c[e][3]);
      if (prev) {
        var sq = 0;
        for (var f = 0; f < n; f++) sq += (pt[f] - prev[f]) * (pt[f] - prev[f]);
        len += Math.sqrt(sq);
      }
      prev = pt;
    }
    return len;
  }

  // S, the average speed of segment a -> a + 1, for each entry of its eases, in the eases' units
  // (keyframe times move with the layer's stretch). Null for a segment without duration.
  function slopes(p, a) {
    var layer = p.propertyGroup(p.propertyDepth);
    var stretch = (layer && layer.stretch) || 100;
    var dur = (p.keyTime(a + 1) - p.keyTime(a)) * 100 / stretch;
    if (!(dur > 0) || !isFinite(dur)) return null;
    var n = Math.max(1, p.keyOutTemporalEase(a).length);
    var v0 = p.keyValue(a), v1 = p.keyValue(a + 1), out = [];
    var vt = p.propertyValueType;
    if (vt === PropertyValueType.TwoD_SPATIAL || vt === PropertyValueType.ThreeD_SPATIAL) {
      var s = pathLength(v0, p.keyOutSpatialTangent(a), p.keyInSpatialTangent(a + 1), v1) / dur;
      for (var i = 0; i < n; i++) out.push(s);
    } else if (typeof v0 === "number" && typeof v1 === "number") {
      out.push((v1 - v0) / dur);
    } else if (v0 instanceof Array && v1 instanceof Array && v0.length === v1.length) {
      for (var d = 0; d < n; d++) out.push(((v1[d] || 0) - (v0[d] || 0)) / dur);
    } else {
      for (var j = 0; j < n; j++) out.push(1 / dur);
    }
    return out;
  }

  function eases(s, rel, influence) {
    var out = [];
    for (var d = 0; d < s.length; d++) out.push(new KeyframeEase(rel * s[d], influence));
    return out;
  }

  // Ease one side of key k, leaving the other side as it plays.
  function easeSide(p, k, out, list, interpolation) {
    var inType = p.keyInInterpolationType(k), outType = p.keyOutInterpolationType(k);
    var inEase = p.keyInTemporalEase(k), outEase = p.keyOutTemporalEase(k);
    if (p.keyTemporalContinuous(k)) p.setTemporalContinuousAtKey(k, false);
    if (out) {
      p.setTemporalEaseAtKey(k, inEase, list);
      p.setInterpolationTypeAtKey(k, inType, interpolation);
    } else {
      p.setTemporalEaseAtKey(k, list, outEase);
      p.setInterpolationTypeAtKey(k, interpolation, outType);
    }
  }

  // Ease the sides `mode` ("In", "Out", "In-Out") of every selected key with curve b, in one undo
  // step. Returns {keys, sides, props, roving}.
  function applyCurve(b, mode) {
    var keyed = selectedKeyed(), sides = [], keys = 0, roving = 0, props = 0;
    var doIn = mode !== "Out", doOut = mode !== "In";
    var e = toEase(b), interpolation = isLinear(b) ? LINEAR : BEZIER;
    // Measure every segment before any key changes.
    for (var i = 0; i < keyed.length; i++) {
      var p = keyed[i].prop, before = sides.length;
      for (var j = 0; j < keyed[i].keys.length; j++) {
        var k = keyed[i].keys[j], had = sides.length;
        if (p.keyRoving(k)) {
          roving++;
          continue;
        }
        var s = doIn && k > 1 ? slopes(p, k - 1) : null;
        if (s) sides.push({ prop: p, key: k, out: false, eases: eases(s, e.inSpeed, e.inInfluence) });
        s = doOut && k < p.numKeys ? slopes(p, k) : null;
        if (s) sides.push({ prop: p, key: k, out: true, eases: eases(s, e.outSpeed, e.outInfluence) });
        if (sides.length > had) keys++;
      }
      if (sides.length > before) props++;
    }
    if (sides.length) {
      app.beginUndoGroup(TITLE + ": Apply Curve");
      try {
        for (var x = 0; x < sides.length; x++) easeSide(sides[x].prop, sides[x].key, sides[x].out, sides[x].eases, interpolation);
      } finally {
        app.endUndoGroup();
      }
    }
    return { keys: keys, sides: sides.length, props: props, roving: roving };
  }

  // The curve between the first selected key and its neighbour (the next one, or the previous
  // one for a last key), on the dimension that changes most. A string says why there is none.
  function readCurve() {
    var keyed = selectedKeyed();
    if (!keyed.length) return "Select a keyframe that has a neighbour";
    var p = keyed[0].prop, ks = keyed[0].keys;
    var a = ks[0] < p.numKeys ? ks[0] : ks[0] - 1;
    if (p.keyOutInterpolationType(a) === HOLD) return "That segment is a Hold: nothing to read";
    var s = slopes(p, a);
    if (!s) return "That segment has no duration";
    var d = 0;
    for (var i = 1; i < s.length; i++) if (Math.abs(s[i]) > Math.abs(s[d])) d = i;
    if (Math.abs(s[d]) < 1e-12) return "The value doesn't change between those keys";
    var o = p.keyOutTemporalEase(a), n = p.keyInTemporalEase(a + 1);
    var oe = o[d] || o[0], ne = n[d] || n[0];
    if (!oe || !ne) return "Those keys have no ease to read";
    return fromEase({ outInfluence: oe.influence, outSpeed: oe.speed / s[d], inInfluence: ne.influence, inSpeed: ne.speed / s[d] });
  }

  var api = {
    sanitized: sanitized,
    toEase: toEase,
    fromEase: fromEase,
    isLinear: isLinear,
    progress: progress,
    speed: speed,
    reversed: reversed,
    formatBezier: formatBezier,
    parseBezier: parseBezier,
    applyCurve: applyCurve,
    readCurve: readCurve,
    nearestLevel: nearestLevel,
    loadUser: loadUser,
    saveUser: saveUser
  };
  // Tests define MAJESTIC_EASE_GRAPH_API, include this file and get the functions, no panel.
  if (typeof MAJESTIC_EASE_GRAPH_API === "object" && MAJESTIC_EASE_GRAPH_API !== null) {
    for (var name in api) MAJESTIC_EASE_GRAPH_API[name] = api[name];
    return;
  }

  // ------------------------------------------------------------------ panel

  var REQUEST = "request"; // {n}: bumped by each "read the selected keys" request

  function requestCount() {
    var r = readSetting(REQUEST);
    return r && finite(r.n) ? r.n : 0;
  }

  // Whether an M_EaseGraph window (docked or floating) is open now (EffectCraft's app.run).
  function openAlready() {
    try {
      var list = typeof app.run === "function" ? app.run("scriptui.list", {}) : [];
      for (var i = 0; list && i < list.length; i++) if (list[i].title === TITLE) return true;
    } catch (e) {
      // Can't tell: open one.
    }
    return false;
  }

  // Run from File > Scripts > Majestic VFX (or its keyboard shortcut) rather than docked from the
  // Window menu, it opens as a floating window, unless an M_EaseGraph is open already: then it
  // only asks that one to read the selected keys (a script can't drive another's window, so the
  // request goes through app.settings, which each open M_EaseGraph checks 5 times a second).
  var docked = thisObj instanceof Panel;
  if (!docked && openAlready()) {
    writeSetting(REQUEST, { n: requestCount() + 1 });
    return;
  }

  var ui = docked ? thisObj : new Window("palette", TITLE, undefined, { resizeable: true });
  ui.orientation = "column";
  ui.alignChildren = ["fill", "top"];
  ui.spacing = 6;
  ui.margins = 8;

  var opts = readSetting("options") || {};
  var user = loadUser();
  var working = START_BEZIER.slice();
  var current = ""; // the saved curve the working curve came from ("" once edited)
  var drag = null; // {handle: 1 | 2, lo, hi} while a handle is dragged
  var hot = 0; // the handle under the pointer
  var hoverCell = -1;
  var shown = []; // the curves the library shows, in order

  var COL = {
    back: [0.11, 0.11, 0.12, 1],
    frame: [0.45, 0.45, 0.48, 1],
    grid: [0.3, 0.3, 0.33, 0.7],
    faint: [0.4, 0.4, 0.43, 0.5],
    curve: [0.36, 0.62, 1, 1],
    speed: [0.45, 0.8, 0.45, 0.85],
    arm: [0.75, 0.75, 0.78, 1],
    knob: [1, 0.6, 0.2, 1],
    knobHot: [1, 0.8, 0.45, 1],
    apply: [0.88, 0.74, 0.25, 1],
    applyHot: [0.96, 0.83, 0.36, 1],
    applyDown: [0.74, 0.6, 0.16, 1],
    applyEdge: [0.55, 0.43, 0.1, 1],
    applyText: [0.12, 0.1, 0.04, 1],
    cell: [0.16, 0.16, 0.17, 1],
    cellHot: [0.24, 0.24, 0.26, 1],
    pick: [0.36, 0.62, 1, 1],
    text: [0.85, 0.85, 0.87, 1]
  };

  // ---- the graph

  var graph = ui.add("group", undefined, undefined, { name: "graph" });
  graph.preferredSize = [260, 220];
  graph.alignment = ["fill", "top"];
  graph.helpTip = "Drag a handle. Shift: flat, on the nearer line (bottom or top). Ctrl/Cmd: both handles mirrored. Alt: snap to 0.05";

  var M = 16; // margin, px
  function range() {
    var lo = Math.min(-0.15, working[1] - 0.1, working[3] - 0.1);
    var hi = Math.max(1.15, working[1] + 0.1, working[3] + 0.1);
    return { lo: lo, hi: hi };
  }
  function mapping(w, h) {
    var r = drag ? drag : range();
    return {
      x: function (v) { return M + (w - 2 * M) * v; },
      y: function (v) { return h - M - (h - 2 * M) * (v - r.lo) / (r.hi - r.lo); },
      fromX: function (px) { return (px - M) / Math.max(1, w - 2 * M); },
      fromY: function (py) { return r.lo + (h - M - py) * (r.hi - r.lo) / Math.max(1, h - 2 * M); }
    };
  }

  graph.onDraw = function () {
    var g = this.graphics, w = this.size.width, h = this.size.height, m = mapping(w, h), i;
    var pen = function (c, width) { return g.newPen(g.PenType.SOLID_COLOR, c, width || 1); };
    g.newPath();
    g.rectPath(0, 0, w, h);
    g.fillPath(g.newBrush(g.BrushType.SOLID_COLOR, COL.back));
    g.strokePath(pen(COL.frame));
    // Quarter lines; the keys' levels (0 and 1) stronger; the straight line from key to key.
    g.newPath();
    for (i = 0; i <= 4; i++) {
      g.moveTo(m.x(i / 4), m.y(0));
      g.lineTo(m.x(i / 4), m.y(1));
      g.moveTo(m.x(0), m.y(i / 4));
      g.lineTo(m.x(1), m.y(i / 4));
    }
    g.strokePath(pen(COL.faint));
    g.newPath();
    g.moveTo(m.x(0), m.y(0));
    g.lineTo(m.x(1), m.y(0));
    g.moveTo(m.x(0), m.y(1));
    g.lineTo(m.x(1), m.y(1));
    g.strokePath(pen(COL.grid, 1));
    var b = working;
    if (opts.speed) {
      // Speed, scaled so its highest point is at the top line.
      var peak = 0, vals = [];
      for (i = 0; i <= 48; i++) {
        vals.push(Math.abs(speed(b, i / 48)));
        peak = Math.max(peak, vals[i]);
      }
      g.newPath();
      for (i = 0; i <= 48; i++) {
        var sy = m.y(peak > 0 ? vals[i] / peak : 0);
        if (i === 0) g.moveTo(m.x(0), sy);
        else g.lineTo(m.x(i / 48), sy);
      }
      g.strokePath(pen(COL.speed, 1.5));
    }
    // Arms from each key to its handle.
    g.newPath();
    g.moveTo(m.x(0), m.y(0));
    g.lineTo(m.x(b[0]), m.y(b[1]));
    g.moveTo(m.x(1), m.y(1));
    g.lineTo(m.x(b[2]), m.y(b[3]));
    g.strokePath(pen(COL.arm, 1));
    // The curve.
    g.newPath();
    for (i = 0; i <= 64; i++) {
      var t = i / 64, px = m.x(bez(b[0], b[2], t)), py = m.y(bez(b[1], b[3], t));
      if (i === 0) g.moveTo(px, py);
      else g.lineTo(px, py);
    }
    g.strokePath(pen(COL.curve, 2.5));
    // Keys and handles.
    var dot = function (x, y, r, c) {
      g.newPath();
      g.ellipsePath(x - r, y - r, 2 * r, 2 * r);
      g.fillPath(g.newBrush(g.BrushType.SOLID_COLOR, c));
    };
    dot(m.x(0), m.y(0), 3, COL.arm);
    dot(m.x(1), m.y(1), 3, COL.arm);
    for (var k = 1; k <= 2; k++) {
      var on = (drag && drag.handle === k) || (!drag && hot === k);
      dot(m.x(b[k * 2 - 2]), m.y(b[k * 2 - 1]), on ? 7 : 5.5, on ? COL.knobHot : COL.knob);
    }
  };

  // The handle nearest to (px, py) within reach, or 0.
  function handleAt(px, py) {
    var m = mapping(graph.size.width, graph.size.height), best = 0, dist = 26;
    for (var k = 1; k <= 2; k++) {
      var dx = m.x(working[k * 2 - 2]) - px, dy = m.y(working[k * 2 - 1]) - py, d = Math.sqrt(dx * dx + dy * dy);
      if (d < dist) {
        dist = d;
        best = k;
      }
    }
    return best;
  }

  function moveHandle(e) {
    var m = mapping(graph.size.width, graph.size.height);
    var x = m.fromX(e.clientX), y = m.fromY(e.clientY);
    if (e.altKey) {
      x = Math.round(x * 20) / 20;
      y = Math.round(y * 20) / 20;
    }
    var b = working.slice(), k = drag.handle;
    if (e.shiftKey) y = nearestLevel(y);
    if (k === 1) {
      b[0] = x;
      b[1] = y;
    } else {
      b[2] = x;
      b[3] = y;
    }
    if (e.ctrlKey || e.metaKey) {
      // Mirrored through the centre: the other handle at (1 - x, 1 - y).
      if (k === 1) {
        b[2] = 1 - b[0];
        b[3] = 1 - b[1];
      } else {
        b[0] = 1 - b[2];
        b[1] = 1 - b[3];
      }
    }
    // Keep the dragged handle in the graph's box (overshoot up to its range).
    b[1] = clamp(b[1], drag.lo - 0.5, drag.hi + 0.5);
    b[3] = clamp(b[3], drag.lo - 0.5, drag.hi + 0.5);
    setWorking(sanitized(b), "");
  }

  graph.addEventListener("mousedown", function (e) {
    if (e.button !== 0) return;
    var k = handleAt(e.clientX, e.clientY);
    if (!k) return;
    var r = range();
    drag = { handle: k, lo: r.lo, hi: r.hi };
  });
  graph.addEventListener("mousemove", function (e) {
    if (drag) {
      if (e.buttons !== undefined && !(e.buttons & 1)) {
        endDrag();
        return;
      }
      moveHandle(e);
    } else {
      hot = handleAt(e.clientX, e.clientY);
    }
  });
  graph.addEventListener("mouseup", function (e) {
    if (drag) {
      moveHandle(e);
      endDrag();
    }
  });
  graph.addEventListener("mouseout", function () {
    if (!drag) hot = 0;
  });

  function endDrag() {
    drag = null;
    if (live.value) apply("the curve");
  }

  // ---- numbers

  var bezRow = ui.add("group");
  bezRow.alignChildren = ["fill", "center"];
  bezRow.add("statictext", undefined, "Bezier");
  var bezField = bezRow.add("edittext", undefined, "", { name: "bezier" });
  bezField.characters = 22;
  bezField.alignment = ["fill", "center"];
  bezField.helpTip = "x1, y1, x2, y2 as in CSS cubic-bezier(): type or paste a curve, or copy this one";
  var readout = ui.add("statictext", undefined, "", { name: "readout" });
  readout.alignment = ["fill", "top"];

  var editRow = ui.add("group");
  var reverseButton = editRow.add("button", undefined, "Reverse", { name: "reverse" });
  reverseButton.helpTip = "The same motion backwards: swaps the in and out sides";
  var resetButton = editRow.add("button", undefined, "Linear", { name: "linear" });
  var speedBox = editRow.add("checkbox", undefined, "Speed", { name: "speed" });
  speedBox.helpTip = "Also draw the speed (green), highest at the top line";
  speedBox.value = !!opts.speed;

  // ---- keys

  var keyRow = ui.add("group");
  keyRow.add("statictext", undefined, "Ease");
  var MODES = ["In-Out", "In", "Out"];
  var mode = keyRow.add("dropdownlist", undefined, MODES, { name: "mode" });
  mode.selection = Math.max(0, (function () {
    for (var i = 0; i < MODES.length; i++) if (MODES[i] === opts.mode) return i;
    return 0;
  })());
  mode.helpTip = "The sides of each selected keyframe to ease: both, incoming or outgoing";
  var live = keyRow.add("checkbox", undefined, "Live", { name: "live" });
  live.helpTip = "Apply to the selected keyframes after every change (each is one undo step)";
  live.value = !!opts.live;

  var actRow = ui.add("group");
  var applyButton = actRow.add("button", undefined, "Apply", { name: "apply" });
  applyButton.helpTip = "Ease the selected keyframes with this curve";
  applyButton.preferredSize = [84, 26];
  // Apply drawn yellow (lighter under the pointer, darker while pressed); it still clicks as a
  // button does.
  var applyLook = "";
  applyButton.onDraw = function () {
    var g = this.graphics, w = this.size.width, h = this.size.height;
    g.newPath();
    g.rectPath(0, 0, w, h);
    g.fillPath(g.newBrush(g.BrushType.SOLID_COLOR, applyLook === "down" ? COL.applyDown : applyLook === "hot" ? COL.applyHot : COL.apply));
    g.strokePath(g.newPen(g.PenType.SOLID_COLOR, COL.applyEdge, 1));
    var font = ScriptUI.newFont("dialog", "BOLD", 12), size = g.measureString(this.text, font);
    g.drawString(this.text, g.newPen(g.PenType.SOLID_COLOR, COL.applyText, 1), (w - size[0]) / 2, (h - size[1]) / 2, font);
  };
  applyButton.addEventListener("mouseover", function () { applyLook = "hot"; });
  applyButton.addEventListener("mouseout", function () { applyLook = ""; });
  applyButton.addEventListener("mousedown", function () { applyLook = "down"; });
  applyButton.addEventListener("mouseup", function () { applyLook = "hot"; });
  var readButton = actRow.add("button", undefined, "Read Keys", { name: "read" });
  readButton.helpTip = "Take the curve of the first selected keyframe and its neighbour";
  var status = ui.add("statictext", undefined, "", { name: "status", multiline: true });
  status.alignment = ["fill", "top"];
  status.preferredSize = [200, 34];

  // ---- library

  var libRow = ui.add("group");
  libRow.alignChildren = ["fill", "center"];
  libRow.add("statictext", undefined, "My curves");
  var hoverName = libRow.add("statictext", undefined, "", { name: "hover" });
  hoverName.characters = 16;
  var emptyHint = ui.add("statictext", undefined, "", { name: "empty" });
  emptyHint.alignment = ["fill", "top"];

  var CELL = 44, GAP = 4;
  var grid = ui.add("group", undefined, undefined, { name: "library" });
  grid.alignment = ["fill", "top"];
  grid.helpTip = "Your saved curves: click one to load it, double-click to apply it";

  function columns(width) {
    return Math.max(1, Math.floor((width + GAP) / (CELL + GAP)));
  }

  // Height for the curves shown at the panel's width.
  function sizeGrid() {
    // The panel's width less its margins (the graph's own width may not be laid out yet).
    var width = ui.size && ui.size.width > 16 ? ui.size.width - 16 : graph.size && graph.size.width > 0 ? graph.size.width : 260;
    var rows = Math.ceil(shown.length / columns(width));
    // Empty: a sliver, under the hint that says how to fill it.
    grid.preferredSize = [width, rows ? rows * (CELL + GAP) : 2];
  }

  grid.onDraw = function () {
    var g = this.graphics, w = this.size.width, cols = columns(w);
    var pen = function (c, width) { return g.newPen(g.PenType.SOLID_COLOR, c, width || 1); };
    for (var i = 0; i < shown.length; i++) {
      var x0 = (i % cols) * (CELL + GAP), y0 = Math.floor(i / cols) * (CELL + GAP), b = shown[i].bezier;
      g.newPath();
      g.rectPath(x0, y0, CELL, CELL);
      g.fillPath(g.newBrush(g.BrushType.SOLID_COLOR, i === hoverCell ? COL.cellHot : COL.cell));
      if (shown[i].name === current) g.strokePath(pen(COL.pick, 2));
      // The curve in the cell, its own overshoot included: y from lo to hi.
      var lo = Math.min(0, b[1], b[3]) - 0.02, hi = Math.max(1, b[1], b[3]) + 0.02;
      var px = function (v) { return x0 + 6 + (CELL - 12) * v; };
      var py = function (v) { return y0 + CELL - 6 - (CELL - 12) * (v - lo) / (hi - lo); };
      g.newPath();
      g.moveTo(px(0), py(0));
      g.lineTo(px(1), py(0));
      g.moveTo(px(0), py(1));
      g.lineTo(px(1), py(1));
      g.strokePath(pen(COL.grid));
      g.newPath();
      for (var s = 0; s <= 20; s++) {
        var t = s / 20, cx = px(bez(b[0], b[2], t)), cy = py(bez(b[1], b[3], t));
        if (s === 0) g.moveTo(cx, cy);
        else g.lineTo(cx, cy);
      }
      g.strokePath(pen(COL.curve, 1.5));
    }
  };

  function cellAt(px, py) {
    var cols = columns(grid.size.width);
    var c = Math.floor(px / (CELL + GAP)), r = Math.floor(py / (CELL + GAP));
    if (c < 0 || c >= cols || r < 0 || px - c * (CELL + GAP) > CELL || py - r * (CELL + GAP) > CELL) return -1;
    var i = r * cols + c;
    return i < shown.length ? i : -1;
  }

  grid.addEventListener("mousemove", function (e) {
    hoverCell = cellAt(e.clientX, e.clientY);
    hoverName.text = hoverCell >= 0 ? shown[hoverCell].name : "";
  });
  grid.addEventListener("mouseout", function () {
    hoverCell = -1;
    hoverName.text = "";
  });
  grid.addEventListener("click", function (e) {
    var i = cellAt(e.clientX, e.clientY);
    if (i < 0) return;
    var p = shown[i];
    setWorking(p.bezier.slice(), p.name);
    nameField.text = p.name;
    if (e.detail >= 2 || clickApplies.value) apply("“" + p.name + "”");
    else status.text = "Loaded “" + p.name + "”: Apply, or double-click it";
  });

  var clickApplies = ui.add("checkbox", undefined, "Apply with one click", { name: "clickApplies" });
  clickApplies.value = !!opts.clickApplies;

  var saveRow = ui.add("group");
  saveRow.alignChildren = ["fill", "center"];
  var nameField = saveRow.add("edittext", undefined, "", { name: "name" });
  nameField.characters = 12;
  nameField.helpTip = "A name for your curve";
  var saveButton = saveRow.add("button", undefined, "Save", { name: "save" });
  saveButton.helpTip = "Keep this curve in My curves under this name";
  var mineRow = ui.add("group");
  var renameButton = mineRow.add("button", undefined, "Rename", { name: "rename" });
  renameButton.helpTip = "Give the curve you clicked in My curves the typed name";
  var deleteButton = mineRow.add("button", undefined, "Delete", { name: "delete" });
  deleteButton.helpTip = "Remove the curve you clicked from My curves";


  // ---- state

  function saveOptions() {
    opts.mode = mode.selection ? mode.selection.text : "In-Out";
    opts.live = live.value;
    opts.clickApplies = clickApplies.value;
    opts.speed = speedBox.value;
    delete opts.filter; // 1.7.0's library filter
    writeSetting("options", opts);
  }

  function setWorking(b, from) {
    if (!b) return;
    working = b;
    current = from;
    bezField.text = formatBezier(b);
    var e = toEase(b);
    readout.text = "Out " + round(e.outInfluence, 1) + "% × " + round(e.outSpeed, 2) + "    In " + round(e.inInfluence, 1) + "% × " + round(e.inSpeed, 2) + (isLinear(b) ? "  (linear)" : "");
  }

  function refreshLibrary() {
    shown = user.slice();
    emptyHint.text = shown.length ? "" : "None saved yet: type a name below and click Save.";
    hoverCell = -1;
    sizeGrid();
    ui.layout.layout(true);
  }

  function apply(what) {
    var m = mode.selection ? mode.selection.text : "In-Out";
    var r;
    try {
      r = applyCurve(working, m);
    } catch (err) {
      status.text = "Couldn't ease: " + (err && err.message ? err.message : err);
      return 0;
    }
    var skipped = r.roving ? " Skipped " + r.roving + " roving key(s) (turn off Roving)." : "";
    if (r.keys) status.text = "Eased " + r.keys + " keyframe(s) (" + m + "): " + what + "." + skipped;
    else status.text = (skipped ? "Nothing eased." + skipped : "Select keyframes with a keyframe " + (m === "In" ? "before" : m === "Out" ? "after" : "next to") + " them.");
    return r.keys;
  }

  bezField.onChange = function () {
    var b = parseBezier(bezField.text);
    if (!b) {
      status.text = "Type four numbers: x1, y1, x2, y2";
      bezField.text = formatBezier(working);
      return;
    }
    setWorking(b, "");
    status.text = "Curve set from the numbers";
    if (live.value) apply("the curve");
  };
  reverseButton.onClick = function () {
    setWorking(reversed(working), "");
    if (live.value) apply("the reversed curve");
  };
  resetButton.onClick = function () {
    setWorking(LINEAR_BEZIER.slice(), "Linear");
    if (live.value) apply("Linear");
  };
  speedBox.onClick = saveOptions;
  mode.onChange = saveOptions;
  live.onClick = saveOptions;
  clickApplies.onClick = saveOptions;
  applyButton.onClick = function () {
    apply(current ? "“" + current + "”" : "the curve");
  };
  // Show the curve of the selected keyframes. Quiet (when the panel opens): with nothing to read,
  // keep the curve and say nothing about it.
  function readKeys(quiet) {
    var b;
    try {
      b = readCurve();
    } catch (err) {
      b = "Couldn't read the keys: " + (err && err.message ? err.message : err);
    }
    if (typeof b === "string") {
      if (!quiet) status.text = b;
      return false;
    }
    setWorking(b, "");
    status.text = "Showing the curve of the selected keyframes";
    return true;
  }
  readButton.onClick = function () {
    readKeys(false);
  };

  function selectedUser() {
    var i = find(user, current || "");
    return i < 0 ? null : user[i];
  }

  saveButton.onClick = function () {
    var name = cleanName(nameField.text);
    if (!name) {
      status.text = "Type a name for the curve first (up to " + MAX_NAME + " characters)";
      return;
    }
    var i = find(user, name), p = preset(name, working.slice());
    if (i >= 0) user[i] = p;
    else user.push(p);
    var ok = saveUser(user);
    current = name;
    refreshLibrary();
    status.text = ok ? (i >= 0 ? "Updated “" : "Saved “") + name + "” in My curves" : "Saved for this session only (settings can't be written)";
  };
  renameButton.onClick = function () {
    var p = selectedUser(), name = cleanName(nameField.text);
    if (!p) {
      status.text = "Click one of My curves first";
      return;
    }
    if (!name) {
      status.text = "Type the new name first";
      return;
    }
    var other = find(user, name);
    if (other >= 0 && user[other] !== p) {
      status.text = "A curve named “" + name + "” exists";
      return;
    }
    var old = p.name;
    p.name = name;
    current = name;
    saveUser(user);
    refreshLibrary();
    status.text = "Renamed “" + old + "” to “" + name + "”";
  };
  deleteButton.onClick = function () {
    var p = selectedUser();
    if (!p) {
      status.text = "Click one of My curves first";
      return;
    }
    user.splice(find(user, p.name), 1);
    saveUser(user);
    current = "";
    nameField.text = "";
    refreshLibrary();
    status.text = "Deleted “" + p.name + "”";
  };

  ui.onResize = ui.onResizing = function () {
    var before = grid.preferredSize ? grid.preferredSize[1] : 0;
    sizeGrid();
    if (grid.preferredSize[1] !== before) ui.layout.layout(true);
    else ui.layout.resize();
  };

  setWorking(working, current);
  refreshLibrary();
  status.text = "Select keyframes, shape the curve, then Apply";
  readKeys(true);

  // Read the keys when File > Scripts > Majestic VFX > M_EaseGraph.jsx (its key) asks for it. The task
  // runs in this window's script context and stops when the window closes.
  var seenRequest = requestCount();
  $.global.__monEaseGraphTick = function () {
    var n = requestCount();
    if (n !== seenRequest) {
      seenRequest = n;
      readKeys(false);
    }
  };
  try {
    app.scheduleTask("__monEaseGraphTick()", 200, true);
  } catch (e) {
    // Without tasks a second press just doesn't reach this window.
  }

  if (ui instanceof Window) ui.show();
  else ui.layout.layout(true);
})(this);
