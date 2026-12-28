"use strict";

function keyToken(code) {
  const aliases = {
    Quote: "Apostrophe", Backquote: "GraveAccent", BracketLeft: "LeftBracket",
    BracketRight: "RightBracket", ShiftLeft: "LeftShift", ShiftRight: "RightShift",
    ControlLeft: "LeftControl", ControlRight: "RightControl",
    AltLeft: "LeftAlt", AltRight: "RightAlt",
  };
  const name = aliases[code] ?? code.replace(/^(Key|Digit|Arrow)/, "").replace(/^Numpad/, "Keypad");
  return /^(?:[A-Z0-9]|F(?:[1-9]|1[0-9]|2[0-4])|Space|Enter|Escape|Backspace|Delete|Insert|Left|Right|Up|Down|Home|End|PageUp|PageDown|Comma|Minus|Period|Slash|Semicolon|Equal|Backslash|Keypad(?:[0-9]|Enter|Divide|Multiply|Subtract|Add|Decimal))$/.test(name) || Object.hasOwn(aliases, code)
    ? "Key:" + name : null;
}

function devices(canvas, enabled) {
  const held = new Set();
  const events = [];
  const maxBatch = 24;
  const timeout = 600;
  let oldest = 0;
  let pointer = null;
  let release = false;
  const focused = () => enabled() && document.activeElement === canvas && document.hasFocus() && !document.hidden;
  const clear = () => {
    release = true;
    held.clear();
    events.length = 0;
    pointer = null;
  };
  function enqueue(event) {
    const last = events.at(-1);
    if (event.type === "wheel" && last?.type === "wheel"
        && event.pointer.every((v, i) => v === last.pointer[i])
        && event.delta.every((v, i) => Math.sign(last.delta[i]) === v)) {
      // Coalesce trackpad bursts only at the same target and in the same direction.
      last.delta = event.delta.map((v, i) => Math.max(-32, Math.min(32, last.delta[i] + v)));
      return;
    }
    if (events.length >= maxBatch) {
      clear();
      return;
    }
    if (!events.length) oldest = Date.now();
    events.push(event);
  }
  function setButton(token, down) {
    if (held.has(token) === down) return;
    if (down) held.add(token);
    else held.delete(token);
    enqueue({ type: down ? "down" : "up", token, pointer });
  }
  function key(event) {
    if (!focused() || (event.metaKey && event.type === "keydown")) return;
    const token = keyToken(event.code);
    if (!token) return;
    event.preventDefault();
    if (!event.repeat) setButton(token, event.type === "keydown");
  }
  function position(event) {
    const box = canvas.getBoundingClientRect();
    const x = (event.clientX - box.left) * canvas.width / box.width;
    const y = (event.clientY - box.top) * canvas.height / box.height;
    pointer = x >= 0 && x <= canvas.width && y >= 0 && y <= canvas.height ? [x, y] : null;
  }
  function button(event) {
    if (!enabled() || !event.isPrimary) return;
    const down = event.type === "pointerdown";
    if (down) {
      canvas.focus({ preventScroll: true });
      canvas.setPointerCapture(event.pointerId);
    }
    position(event);
    if (down && !pointer) return;
    const name = ["Left", "Middle", "Right", "4", "5"][event.button];
    if (name && focused()) setButton("Mouse:" + name, down);
  }
  canvas.addEventListener("keydown", key);
  canvas.addEventListener("keyup", key);
  canvas.addEventListener("pointerdown", button);
  canvas.addEventListener("pointerup", button);
  canvas.addEventListener("pointermove", event => {
    if (focused() && event.isPrimary) position(event);
  });
  canvas.addEventListener("pointerleave", () => { pointer = null; });
  canvas.addEventListener("pointercancel", clear);
  canvas.addEventListener("lostpointercapture", () => {
    // Normal pointerup already removed its button. Keep its pending tap.
    if ([...held].some(token => token.startsWith("Mouse:"))) clear();
  });
  canvas.addEventListener("contextmenu", event => event.preventDefault());
  canvas.addEventListener("wheel", event => {
    if (!focused()) return;
    event.preventDefault();
    position(event);
    if (pointer) enqueue({
      type: "wheel", pointer, delta: [Math.sign(event.deltaX), -Math.sign(event.deltaY)],
    });
  }, { passive: false });
  canvas.addEventListener("blur", clear);
  window.addEventListener("blur", clear);
  document.addEventListener("visibilitychange", clear);
  return {
    clear,
    read() {
      if (!focused() || (events.length && Date.now() - oldest >= timeout)) clear();
      if (release) {
        release = false;
        return { focused: false, pointer: null, events: [] };
      }
      return { focused: true, pointer, events: events.splice(0) };
    },
  };
}

function connection(token) {
  const client = crypto.randomUUID().replaceAll("-", "");
  return async (route, body) => {
    try {
      const response = await fetch("/v1/" + route, {
        method: "POST", mode: "same-origin", redirect: "error", credentials: "omit",
        headers: {
          Authorization: "Bearer " + token,
          "Content-Type": "application/json",
          "X-Farwake-Client": client,
        },
        body: JSON.stringify(body), signal: AbortSignal.timeout(route === "control" ? 120000 : 5000),
      });
      if (!response.ok) return { error: response.status };
      if (response.status === 204) return { empty: true };
      if (route === "frame") {
        return {
          bytes: new Uint8ClampedArray(await response.arrayBuffer()),
          epoch: Number(response.headers.get("X-Epoch")),
          id: Number(response.headers.get("X-Frame")),
        };
      }
      return { status: await response.json() };
    } catch {
      return { error: 0 };
    }
  };
}

function play() {
  const token = location.hash.slice(1);
  history.replaceState(null, "", "/");
  const element = id => document.getElementById(id);
  const canvas = document.querySelector("canvas");
  const context = canvas.getContext("2d", { alpha: false });
  const dialog = document.querySelector("dialog");
  const report = message => { element("error").textContent = message; };
  if (!/^[\w-]{43}$/.test(token)) {
    report("Access link missing. Open the full private URL from the terminal.");
    element("state").textContent = "Disconnected";
    return;
  }
  const post = connection(token);
  let status = null;
  let pending = null;
  let after = 0;
  let sequence = 0;
  const playing = () => status?.state === "playing" && !pending;
  const input = devices(canvas, playing);

  function display(next) {
    if (next.epoch !== status?.epoch) {
      input.clear();
      after = 0;
      context.clearRect(0, 0, canvas.width, canvas.height);
    }
    const labels = { ready: "Ready", playing: "Playing", stopped: "Stopped", error: "Error", ended: "Session ended" };
    if (next.project_name !== status?.project_name) {
      element("project").textContent = next.project_name;
      document.title = next.project_name + " · Farwake Browser Play";
    }
    const values = {
      state: labels[next.state], scene: next.scene_id, ticks: next.ticks, scripts: next.active_scripts,
      pointer: next.pointer?.map(Math.round).join(", "), action: next.last_action,
    };
    for (const [id, value] of Object.entries(values)) {
      const text = String(value ?? "—");
      if (element(id).textContent !== text) element(id).textContent = text;
    }
    status = next;
    element("state").dataset.state = next.state;
    const ended = next.state === "ended";
    element("play").disabled = ended || playing() || !!pending;
    element("stop").disabled = ended || !!pending || !["playing", "ready"].includes(next.state);
    element("reload").disabled = ended || !!pending;
    element("end").disabled = ended || !!pending;
    report(next.state === "error" ? "The game failed. Check the terminal, repair the project and choose Reload." : "");
    const hint = {
      ready: "Choose Play to start. Reload reads the project from disk.",
      playing: "Click the canvas to focus the game. Tab leaves the game.",
      stopped: "Choose Play to start a fresh game.",
      error: "Reload reads the project from disk. Restart the command for Rust changes.",
      ended: "The local server has closed. Start the command again to play.",
    }[next.state];
    if (element("hint").textContent !== hint) element("hint").textContent = hint;
  }

  function queue(action) {
    if (pending || !status) return;
    input.clear();
    pending = action;
    display(status);
    element("state").textContent = {
      play: "Starting…", stop: "Stopping…", reload: "Reloading…", end: "Ending session…",
    }[action];
  }
  for (const name of ["play", "stop", "reload"]) {
    element(name).addEventListener("click", () => queue(name));
  }
  element("end").addEventListener("click", () => {
    dialog.returnValue = "cancel";
    dialog.showModal();
  });
  element("cancel").addEventListener("click", () => dialog.close("cancel"));
  element("confirm").addEventListener("click", () => dialog.close("end"));
  dialog.addEventListener("close", () => {
    if (dialog.returnValue === "end") queue("end");
  });

  async function draw() {
    if (pending || document.hidden || after >= status.frame || !["ready", "playing"].includes(status.state)) return;
    const frame = await post("frame", { epoch: status.epoch, after });
    if (frame.empty || pending) return;
    if (frame.epoch !== status.epoch || !(frame.id > after) || frame.bytes?.length !== canvas.width * canvas.height * 4) {
      report("Frame unavailable. Reconnecting…");
      return;
    }
    context.putImageData(new ImageData(frame.bytes, canvas.width, canvas.height), 0, 0);
    after = frame.id;
  }

  async function step() {
    const action = pending;
    const epoch = status?.epoch;
    const reply = action ? await post("control", { epoch, action })
      : playing() ? await post("input", { epoch, sequence: ++sequence, ...input.read() })
      : await post("status", {});
    if (action) pending = null;
    if (!reply.status) {
      input.clear();
      status = null;
      pending = null;
      for (const id of ["play", "stop", "reload", "end"]) element(id).disabled = true;
      element("state").textContent = "Disconnected";
      element("state").dataset.state = "error";
      report(reply.error === 429 ? "Input arrived too quickly. Release the controls while the game reconnects."
        : reply.error === 423 ? "Another tab is connected. Close it to take control."
        : "Cannot reach the session. Retrying… Check the private link and terminal.");
      return 750;
    }
    if (pending) return 0;
    display(reply.status);
    if (action && playing()) canvas.focus({ preventScroll: true });
    await draw();
    return playing() ? 32 : 180;
  }
  async function poll() {
    const delay = await step();
    if (status?.state !== "ended") window.setTimeout(run, delay);
  }
  function run() {
    poll().catch(() => report("The browser could not display this session. Reopen the private URL."));
  }
  run();
}

play();
