// Run with node --test crates/engine-tooling/tests/browser_play_input.cjs.
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const test = require("node:test");
const vm = require("node:vm");

const source = readFileSync(join(__dirname, "../src/browser_play/play.js"), "utf8");

function controller() {
  const listeners = new Map();
  let capture = null;
  const canvas = {
    width: 640, height: 360,
    focus() {},
    setPointerCapture(id) { capture = id; },
    hasPointerCapture(id) { return capture === id; },
    getBoundingClientRect: () => ({ left: 100, top: 100, width: 320, height: 180 }),
    addEventListener: (name, fn) => listeners.set(name, fn),
  };
  const context = {
    document: { activeElement: canvas, hasFocus: () => true, hidden: false, addEventListener() {} },
    window: { addEventListener: (name, fn) => listeners.set("window-" + name, fn) },
  };
  vm.runInNewContext(source, context);
  const input = context.devices(canvas, () => true);
  function send(type, button = -1, buttons = 0, x = 130, properties = {}) {
    if (type === "lostpointercapture") capture = null;
    listeners.get(type)({
      type, button, buttons, pointerType: "mouse", pointerId: 7, isPrimary: true,
      clientX: x, clientY: 120, code: "ArrowRight", preventDefault() {},
      ...properties,
    });
  }
  function read() {
    return Array.from(input.read().events, event => [event.type, event.token, event.pointer?.[0]]);
  }
  // Copy the VM's arrays into this realm for strict comparisons.
  return { send, read, sample: () => structuredClone(input.read()) };
}

test("a click keeps its scaled press and release locations after movement or leave", () => {
  for (const leave of [false, true]) {
    const { send, sample } = controller();
    send("pointerdown", 0, 1);
    send("pointerup", 0, 0);
    send("pointermove", -1, 0, 280, { clientY: 195 });
    if (leave) send("pointerleave");
    const batch = sample();
    assert.deepEqual(batch.pointer, leave ? null : [360, 190]);
    assert.deepEqual(batch.events, [
      { type: "down", token: "Mouse:Left", pointer: [60, 40] },
      { type: "up", token: "Mouse:Left", pointer: [60, 40] },
    ]);
  }
});

test("wheel position and direction survive movement before the next poll", () => {
  const { send, sample } = controller();
  send("wheel", -1, 0, 130, { deltaX: 0, deltaY: 1 });
  send("pointermove", -1, 0, 280, { clientY: 195 });
  const batch = sample();
  assert.deepEqual(batch.pointer, [360, 190]);
  assert.deepEqual(batch.events, [{ type: "wheel", pointer: [60, 40], delta: [0, -1] }]);
  assert.deepEqual(sample().events, []);
});

test("two taps and a held retap keep their edges while key repeat stays silent", () => {
  const { send, read } = controller();
  const down = ["down", "Key:Right", undefined];
  const up = ["up", "Key:Right", undefined];
  for (const type of ["keydown", "keyup", "keydown", "keyup"]) send(type);
  assert.deepEqual(read(), [down, up, down, up]);
  send("keydown");
  assert.deepEqual(read(), [down]);
  send("keydown", -1, 0, 130, { repeat: true });
  assert.deepEqual(read(), []);
  send("keyup");
  send("keydown");
  assert.deepEqual(read(), [up, down]);
  assert.deepEqual(read(), []);
});

test("an alert changes once per failure, recovery and recurrence", () => {
  const context = { window: { addEventListener() {} } };
  vm.runInNewContext(source, context);
  const writes = [];
  const report = context.alertWriter({
    get textContent() { return writes.at(-1) ?? ""; },
    set textContent(message) { writes.push(message); },
  });
  for (const message of ["", "Failed", "Failed", "", "", "Failed"]) report(message);
  assert.deepEqual(writes, ["Failed", "", "Failed"]);
});

for (const [index, mask, name] of [[1, 4, "Middle"], [2, 2, "Right"], [3, 8, "4"], [4, 16, "5"]]) {
  test("captured left and " + name + " transitions keep their targets and keyboard state", () => {
    const { send, read } = controller();
    send("keydown");
    send("pointerdown", 0, 1);
    send("pointermove", -1, 1, 131);
    send("pointermove", index, 1 | mask, 132);
    send("pointermove", 0, mask, 133);
    assert.deepEqual(read(), [
      ["down", "Key:Right", undefined], ["down", "Mouse:Left", 60],
      ["down", "Mouse:" + name, 64], ["up", "Mouse:Left", 66],
    ]);
    send("pointermove", 0, 1 | mask, 134);
    send("pointermove", 0, mask, 135);
    send("pointerup", index, 0, 136);
    send("lostpointercapture");
    send("keyup");
    assert.deepEqual(read(), [
      ["down", "Mouse:Left", 68], ["up", "Mouse:Left", 70],
      ["up", "Mouse:" + name, 72], ["up", "Key:Right", 72],
    ]);
  });
}

test("ordinary motion and a changed button after blur cannot recreate held input", () => {
  const { send, read } = controller();
  send("pointerdown", 0, 1);
  send("pointermove", -1, 3);
  assert.deepEqual(read(), [["down", "Mouse:Left", 60]]);
  send("window-blur");
  read();
  send("pointermove", -1, 1);
  send("pointermove", 2, 3);
  assert.deepEqual(read(), []);
});

test("capture loss releases delivered buttons and cancels pending presses only", () => {
  const { send, read } = controller();
  send("keydown");
  send("pointerdown", 0, 1);
  read();
  send("pointermove", 2, 3);
  send("lostpointercapture");
  send("keyup");
  assert.deepEqual(read(), [["up", "Mouse:Left", undefined], ["up", "Key:Right", undefined]]);
});
