// Tests of M_EaseGraph.jsx: its maths, and its keyframe code on real keys.
//
//     effectcraft-cli script panels/M_EaseGraph.tests.jsx
//
// Prints one line per check and "M_EaseGraph tests: N passed, M failed" at the end. The panel
// file is included with MAJESTIC_EASE_GRAPH_API defined, so it hands over its functions instead of
// building the panel. The UI itself (dragging, the library, Live) is tested by
// tools/test_ease_graph.py through EffectCraft's scriptui commands.

var MAJESTIC_EASE_GRAPH_API = {};
#include "M_EaseGraph.jsx"
var G = MAJESTIC_EASE_GRAPH_API;
var passed = 0, failed = 0;

function check(name, ok, detail) {
  if (ok) passed++;
  else failed++;
  writeLn((ok ? "ok   " : "FAIL ") + name + (ok || detail === undefined ? "" : ": " + detail));
}
function near(a, b, tol) {
  return Math.abs(a - b) <= tol;
}
function nearAll(a, b, tol) {
  if (a.length !== b.length) return false;
  for (var i = 0; i < a.length; i++) if (!near(a[i], b[i], tol)) return false;
  return true;
}
// Test curves (cubic-bezier x1, y1, x2, y2). Cubic In is exactly x^3: with x1 = 1/3, x2 = 2/3
// x(t) = t, and y(t) = t^3 when y1 = y2 = 0.
var CURVES = {
  "Ease 33": [0.333, 0, 0.667, 1],
  "Ease 50": [0.5, 0, 0.5, 1],
  "Ease 90": [0.9, 0, 0.1, 1],
  "Cubic In": [1 / 3, 0, 2 / 3, 0],
  "Quad Out": [0.31, 0.619, 0.644, 1],
  "Sine In-Out": [0.363, -0.002, 0.637, 1.002],
  "Back In": [0.333, 0, 0.667, -0.567],
  "Back Out": [0.333, 1.567, 0.667, 1]
};
function find(name) {
  if (!CURVES[name]) throw new Error("no test curve " + name);
  return CURVES[name];
}

// ---------------------------------------------------------------- maths

(function conversions() {
  var b = [0.25, 0.1, 0.6, 1];
  var e = G.toEase(b);
  check("toEase: influences are x1 and 1 - x2", near(e.outInfluence, 25, 1e-9) && near(e.inInfluence, 40, 1e-9));
  check("toEase: speeds are y1/x1 and (1-y2)/(1-x2)", near(e.outSpeed, 0.4, 1e-9) && near(e.inSpeed, 0, 1e-9));
  check("fromEase inverts toEase", nearAll(G.fromEase(e), b, 1e-9), G.fromEase(e));
  var easy = G.fromEase({ outInfluence: 33.333, outSpeed: 0, inInfluence: 33.333, inSpeed: 0 });
  check("Easy Ease (33.3 %, speed 0) is (0.333, 0, 0.667, 1)", nearAll(easy, [0.33333, 0, 0.66667, 1], 1e-5), easy);
  check("Linear is linear", G.isLinear([1 / 3, 1 / 3, 2 / 3, 2 / 3]) && G.isLinear([0.2, 0.2, 0.9, 0.9]) && !G.isLinear(find("Ease 50")));
})();

(function sanitizing() {
  var s = G.sanitized([0, 0, 1, 1]);
  check("influence stays at least 0.1 %", near(s[0], 0.001, 1e-12) && near(s[2], 0.999, 1e-12), s);
  var big = G.sanitized([0.001, 50, 0.5, 1]);
  check("speed stays within 1000", near(G.toEase(big).outSpeed, 1000, 1e-6), big);
  check("not four numbers: null", G.sanitized([0.1, 0.2, 0.3]) === null && G.sanitized([0.1, NaN, 0.3, 1]) === null && G.sanitized("x") === null);
})();

(function parsing() {
  check("parse plain list", nearAll(G.parseBezier("0.42, 0, 0.58, 1"), [0.42, 0, 0.58, 1], 1e-12));
  check("parse cubic-bezier()", nearAll(G.parseBezier("cubic-bezier(.42,0,.58,1)"), [0.42, 0, 0.58, 1], 1e-12));
  check("parse negatives and spaces", nearAll(G.parseBezier("[0.6 -0.28 0.735 1.045]"), [0.6, -0.28, 0.735, 1.045], 1e-12));
  check("parse too few: null", G.parseBezier("0.4, 0") === null && G.parseBezier("") === null && G.parseBezier(null) === null);
  check("format and parse round trip", nearAll(G.parseBezier(G.formatBezier([0.123, -0.456, 0.789, 1.234])), [0.123, -0.456, 0.789, 1.234], 1e-12));
  check("format has no -0", G.formatBezier([0.5, -0.0000001, 0.5, 1]) === "0.5, 0, 0.5, 1", G.formatBezier([0.5, -0.0000001, 0.5, 1]));
})();

(function curves() {
  var lin = [1 / 3, 1 / 3, 2 / 3, 2 / 3], worst = 0, x;
  for (x = 0; x <= 1.0001; x += 0.05) worst = Math.max(worst, Math.abs(G.progress(lin, x) - x), Math.abs(G.speed(lin, x) - 1));
  check("linear: progress x, speed 1", worst < 1e-6, worst);
  var c = find("Cubic In");
  worst = 0;
  for (x = 0; x <= 1.0001; x += 0.05) worst = Math.max(worst, Math.abs(G.progress(c, x) - x * x * x));
  check("Cubic In is x^3", worst < 2e-3, worst);
  var e = find("Ease 50");
  check("Ease 50: starts and ends at rest", near(G.speed(e, 0), 0, 1e-6) && near(G.speed(e, 1), 0, 1e-6));
  check("Ease 50: symmetric, halfway at the middle", near(G.progress(e, 0.5), 0.5, 1e-6) && near(G.progress(e, 0.25) + G.progress(e, 0.75), 1, 1e-6));
  var b = [0.2, 0.7, 0.3, 1.2], r = G.reversed(b);
  worst = 0;
  for (x = 0; x <= 1.0001; x += 0.05) worst = Math.max(worst, Math.abs(G.progress(r, x) - (1 - G.progress(b, 1 - x))));
  check("reversed plays the motion backwards", worst < 1e-6 && nearAll(G.reversed(r), b, 1e-12), worst);
  check("Back Out overshoots past 1", G.progress(find("Back Out"), 0.6) > 1.05, G.progress(find("Back Out"), 0.6));
  check("Back In dips below 0", G.progress(find("Back In"), 0.3) < -0.03, G.progress(find("Back In"), 0.3));
})();

// Shift snaps a dragged handle to the nearer key level.
(function levels() {
  check("Shift: below the middle goes to the bottom line", G.nearestLevel(0.2) === 0 && G.nearestLevel(-0.4) === 0 && G.nearestLevel(0.49) === 0);
  check("Shift: above the middle goes to the top line", G.nearestLevel(0.8) === 1 && G.nearestLevel(1.3) === 1 && G.nearestLevel(0.5) === 1);
})();

// The library is only the curves the user saved; bad entries are skipped.
(function library() {
  var ok = G.saveUser([{ name: "Linear", bezier: [0.2, 0.2, 0.8, 0.8] }, { name: "Pop", bezier: [0.1, 0.9, 0.2, 1] }]);
  var u = G.loadUser();
  check("saved curves load back, a name like a former built-in included", !ok || (u.length === 2 && u[0].name === "Linear" && nearAll(u[1].bezier, [0.1, 0.9, 0.2, 1], 1e-12)), JSON.stringify(u));
  app.settings.saveSetting("Majestic EaseGraph", "presets", JSON.stringify({ version: 1, presets: [{ name: "", bezier: [0.1, 0, 0.9, 1] }, { name: "A", bezier: [1, 2] }, { name: "B", bezier: [0.1, 0, 0.9, 1] }, { name: "b", bezier: [0.2, 0, 0.8, 1] }] }));
  u = G.loadUser();
  check("no name, bad numbers or a repeated name: skipped", u.length === 1 && u[0].name === "B", JSON.stringify(u));
  G.saveUser([]);
  check("nothing saved: an empty library", G.loadUser().length === 0);
})();

// ---------------------------------------------------------------- keyframes

var comp = app.project.items.addComp("EaseGraph Test", 640, 360, 1, 10, 30);
comp.openInViewer();
var layer = comp.layers.addSolid([1, 0, 0], "Box", 100, 100, 1);

function keyed(prop, a, b) {
  prop.setValueAtTime(0, a);
  prop.setValueAtTime(2, b);
  return prop;
}
function only(props) {
  // Select the keys of these properties and nothing else.
  var all = [layer.transform.opacity, layer.transform.rotation, layer.transform.position, layer.transform.scale];
  for (var i = 0; i < all.length; i++) for (var k = 1; k <= all[i].numKeys; k++) all[i].setSelectedAtKey(k, false);
  for (var j = 0; j < props.length; j++) for (var n = 1; n <= props[j].numKeys; n++) props[j].setSelectedAtKey(n, true);
}

(function oneDimension() {
  var p = keyed(layer.transform.rotation, 0, 100);
  only([p]);
  var b = find("Ease 50");
  var r = G.applyCurve(b, "In-Out");
  check("apply: eased 2 keys on 1 property", r.keys === 2 && r.props === 1, JSON.stringify(r));
  var o = p.keyOutTemporalEase(1)[0], n = p.keyInTemporalEase(2)[0];
  check("apply: out side 50 % at rest", near(o.influence, 50, 1e-6) && near(o.speed, 0, 1e-9), o.influence + " " + o.speed);
  check("apply: in side 50 % at rest", near(n.influence, 50, 1e-6) && near(n.speed, 0, 1e-9));
  var worst = 0;
  for (var t = 0; t <= 2.0001; t += 0.1) worst = Math.max(worst, Math.abs(p.valueAtTime(t, false) - 100 * G.progress(b, t / 2)));
  check("apply: the value plays the curve", worst < 0.05, worst);
  check("apply: keys stay selected", p.selectedKeys.length === 2);
  var back = G.readCurve();
  check("read keys gives the curve back", typeof back !== "string" && nearAll(back, b, 1e-6), back);
  // Overshoot.
  var bo = find("Back Out");
  G.applyCurve(bo, "In-Out");
  worst = 0;
  var peak = 0;
  for (var u = 0; u <= 2.0001; u += 0.05) {
    var v = p.valueAtTime(u, false);
    peak = Math.max(peak, v);
    worst = Math.max(worst, Math.abs(v - 100 * G.progress(bo, u / 2)));
  }
  check("overshoot plays past the second key", peak > 105 && worst < 0.1, "peak " + peak + " err " + worst);
  check("read keys after overshoot", nearAll(G.readCurve(), bo, 1e-6), G.readCurve());
  // Linear is applied as Linear interpolation.
  G.applyCurve([1 / 3, 1 / 3, 2 / 3, 2 / 3], "In-Out");
  check("Linear sets Linear interpolation", p.keyOutInterpolationType(1) === KeyframeInterpolationType.LINEAR && p.keyInInterpolationType(2) === KeyframeInterpolationType.LINEAR);
})();

(function sides() {
  var p = layer.transform.opacity;
  p.setValueAtTime(0, 0);
  p.setValueAtTime(1, 100);
  p.setValueAtTime(2, 0);
  only([]);
  p.setSelectedAtKey(2, true);
  var b = [0.1, 0, 0.7, 1]; // out side 10 %, in side 30 %
  var r = G.applyCurve(b, "In");
  check("In: the selected key's incoming side only", r.keys === 1 && r.sides === 1 && near(p.keyInTemporalEase(2)[0].influence, 30, 1e-6) && p.keyOutInterpolationType(2) === KeyframeInterpolationType.LINEAR, JSON.stringify(r));
  r = G.applyCurve(b, "Out");
  check("Out: its outgoing side", r.sides === 1 && near(p.keyOutTemporalEase(2)[0].influence, 10, 1e-6) && near(p.keyInTemporalEase(2)[0].influence, 30, 1e-6));
  check("the neighbours are not changed", p.keyOutInterpolationType(1) === KeyframeInterpolationType.LINEAR && p.keyInInterpolationType(3) === KeyframeInterpolationType.LINEAR);
  only([]);
  p.setSelectedAtKey(1, true);
  r = G.applyCurve(b, "In-Out");
  check("a first key eases the side that has a neighbour", r.keys === 1 && r.sides === 1);
  only([]);
  check("nothing selected: nothing eased", G.applyCurve(b, "In-Out").keys === 0 && typeof G.readCurve() === "string");
})();

(function manyDimensions() {
  var p = keyed(layer.transform.scale, [100, 100], [200, 50]);
  only([p]);
  var b = find("Quad Out");
  G.applyCurve(b, "In-Out");
  var worst = 0;
  for (var t = 0; t <= 2.0001; t += 0.1) {
    var v = p.valueAtTime(t, false), f = G.progress(b, t / 2);
    worst = Math.max(worst, Math.abs(v[0] - (100 + 100 * f)), Math.abs(v[1] - (100 - 50 * f)));
  }
  check("Scale: each dimension plays the curve (one going down)", worst < 0.05, worst);
  check("Scale: read keys", nearAll(G.readCurve(), b, 1e-6), G.readCurve());
})();

(function spatial() {
  var p = keyed(layer.transform.position, [100, 180], [500, 180]);
  only([p]);
  var b = find("Sine In-Out");
  G.applyCurve(b, "In-Out");
  var worst = 0;
  for (var t = 0; t <= 2.0001; t += 0.1) {
    var v = p.valueAtTime(t, false);
    worst = Math.max(worst, Math.abs(v[0] - (100 + 400 * G.progress(b, t / 2))), Math.abs(v[1] - 180));
  }
  check("Position: the motion along the path plays the curve", worst < 0.2, worst);
  check("Position: read keys", nearAll(G.readCurve(), b, 1e-4), G.readCurve());
})();

(function roving() {
  var p = layer.transform.rotation;
  p.setValueAtTime(1, 50);
  p.setRovingAtKey(2, true);
  only([p]);
  var r = G.applyCurve(find("Ease 33"), "In-Out");
  check("roving keys are skipped and counted", r.roving === 1 && r.keys === 2, JSON.stringify(r));
})();

(function undo() {
  var p = layer.transform.opacity;
  only([p]);
  var before = p.keyOutTemporalEase(1)[0].influence;
  G.applyCurve(find("Ease 90"), "In-Out");
  var after = p.keyOutTemporalEase(1)[0].influence;
  app.executeCommand(app.findMenuCommandId("Undo"));
  check("one apply is one undo step", near(after, 90, 1e-6) && near(p.keyOutTemporalEase(1)[0].influence, before, 1e-6), before + " -> " + after + " -> " + p.keyOutTemporalEase(1)[0].influence);
})();

writeLn("M_EaseGraph tests: " + passed + " passed, " + failed + " failed");
