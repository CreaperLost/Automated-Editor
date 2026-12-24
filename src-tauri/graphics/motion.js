/*
  AeroEdits motion verbs (KIT-1). A graphic says what moves and when, in verbs; the video's
  motion pack says how (its eases, durations, distances), so swapping the pack changes the feel
  of every graphic with no edit.

    <script src="gsap.min.js"></script>
    <script src="motion.js"></script>
    ...
    const m = AeroMotion.timeline();          // one paused GSAP timeline, the clip's length
    m.enter("#card", 0.1);                    // things come in the pack's way
    m.reveal("#title", 0.3);                  // text, word by word
    m.stagger(".row", 0.6);                   // one after another
    m.count("#total", 1.2, { to: 1250, prefix: "$" });
    m.draw("#line", 1.0);                     // an SVG stroke, or a bar growing from its start
    m.emphasize("#word", 2.0);
    m.turn("#phone", 0.2);                    // a 3D turn to face the viewer
    m.idle("#badge", 1.0);                    // a slight float until the exit
    m.exit("#card", m.length - m.n.out / 1000);
    AeroMotion.marked(word);                  // the marked word, in the look's own way
    AeroMotion.print(box, file);              // a library ink picture: a pale card on a dark ground
    m.done();                                 // registers it; HyperFrames seeks it

  Times are seconds from the graphic's start. Every verb returns the time it ends, so the next
  can follow it. Everything is on the one timeline, so seeking to any frame is the same as
  playing to it. A pack may replace a verb: `__aeroMotionVerbs.enter = (tl, els, at, o, m) =>
  end` (els is an array of elements, m the numbers).
*/
(function () {
  /** Seconds before the clip's end an exit is done by: one frame at 30 fps. */
  const LAST_FRAME = 1 / 30;
  const DEFAULTS = {
    duration: 700, out: 350, stagger: 90, ease: "expo.out", easeIn: "power2.in",
    cssEase: "cubic-bezier(0.22, 1, 0.36, 1)", entry: "rise", distance: 1.8, blur: 0,
    overshoot: 1, emphasis: 1.06, draw: 900, count: 1200, turn: 1400, turnDeg: 28, idle: 0.5,
    idlePeriod: 3200,
  };

  function numbers() {
    return Object.assign({}, DEFAULTS, window.__aeroMotion || {});
  }

  function els(target, root) {
    if (target == null) return [];
    if (typeof target === "string") return Array.from((root || document).querySelectorAll(target));
    if (target instanceof Element) return [target];
    return Array.from(target).flatMap((t) => els(t, root));
  }

  // A vmin length in pixels: GSAP moves transforms in pixels.
  function vmin(v) {
    return (v * Math.min(innerWidth, innerHeight)) / 100;
  }

  const s = (ms) => ms / 1000;

  const VERBS = {
    enter(tl, list, at, o, m) {
      const from = { opacity: 0 };
      const entry = o.entry || m.entry;
      if (entry !== "fade") from.y = vmin(o.distance ?? m.distance);
      if (entry === "scale") from.scale = m.overshoot;
      if (entry === "blur" || m.blur > 0) from.filter = `blur(${vmin(Math.max(m.blur, entry === "blur" ? 1.2 : 0))}px)`;
      const to = { opacity: o.opacity ?? 1, y: 0, duration: s(o.duration ?? m.duration), ease: o.ease || m.ease };
      if (from.scale != null) to.scale = 1;
      if (from.filter) to.filter = "blur(0px)";
      tl.fromTo(list, from, Object.assign(to, { immediateRender: true }), at);
      return at + to.duration;
    },
    exit(tl, list, at, o, m, motion) {
      const duration = s(o.duration ?? m.out);
      // Gone by the clip's last frame, whatever the frame rate.
      if (motion) at = Math.max(0, Math.min(at, motion.length - LAST_FRAME - duration));
      const to = { opacity: 0, duration, ease: o.ease || m.easeIn };
      if ((o.entry || m.entry) !== "fade") to.y = -vmin((o.distance ?? m.distance) * 0.5);
      tl.to(list, to, at);
      return at + duration;
    },
    reveal(tl, list, at, o, m) {
      // Each element's words become spans once, so the split is the same on every seek.
      const words = [];
      for (const el of list) {
        if (!el.dataset.aeroRevealed) {
          const text = el.textContent;
          el.textContent = "";
          text.split(/(\s+)/).forEach((part) => {
            if (!part) return;
            if (/^\s+$/.test(part)) {
              el.appendChild(document.createTextNode(part));
            } else {
              const span = document.createElement("span");
              span.textContent = part;
              span.style.display = "inline-block";
              el.appendChild(span);
            }
          });
          el.dataset.aeroRevealed = "1";
        }
        words.push(...el.querySelectorAll(":scope > span"));
      }
      const each = s(o.stagger ?? m.stagger * 0.5);
      let end = at;
      words.forEach((word, i) => {
        end = Math.max(end, VERBS.enter(tl, [word], at + i * each, Object.assign({}, o, { entry: o.entry || (m.entry === "scale" ? "rise" : m.entry) }), m));
      });
      return end;
    },
    emphasize(tl, list, at, o, m) {
      const half = s((o.duration ?? m.duration) / 2);
      const scale = o.scale ?? m.emphasis;
      tl.to(list, { scale, duration: half, ease: "power2.out" }, at);
      tl.to(list, { scale: 1, duration: half, ease: "power2.inOut" }, at + half);
      return at + half * 2;
    },
    count(tl, list, at, o, m) {
      const duration = s(o.duration ?? m.count);
      const decimals = o.decimals ?? 0;
      const format = (v) => (o.prefix || "") + Number(v).toLocaleString(o.locale || "en-US", { minimumFractionDigits: decimals, maximumFractionDigits: decimals }) + (o.suffix || "");
      for (const el of list) {
        const written = parseFloat(String(el.textContent).replace(/[^0-9.\-]/g, ""));
        const to = o.to ?? (Number.isFinite(written) ? written : 0);
        const proxy = { v: o.from ?? 0 };
        el.textContent = format(proxy.v);
        tl.to(proxy, { v: to, duration, ease: o.ease || "power2.out", onUpdate: () => { el.textContent = format(proxy.v); } }, at);
      }
      return at + duration;
    },
    draw(tl, list, at, o, m) {
      const duration = s(o.duration ?? m.draw);
      for (const el of list) {
        if (typeof el.getTotalLength === "function") {
          const length = el.getTotalLength();
          tl.fromTo(el, { strokeDasharray: length, strokeDashoffset: length }, { strokeDashoffset: 0, duration, ease: o.ease || "power2.inOut", immediateRender: true }, at);
        } else {
          const tall = el.offsetHeight > el.offsetWidth;
          tl.fromTo(el, tall ? { scaleY: 0, transformOrigin: o.origin || "50% 0%" } : { scaleX: 0, transformOrigin: o.origin || "0% 50%" }, Object.assign(tall ? { scaleY: 1 } : { scaleX: 1 }, { duration, ease: o.ease || m.ease, immediateRender: true }), at);
        }
      }
      return at + duration;
    },
    turn(tl, list, at, o, m) {
      const duration = s(o.duration ?? m.turn);
      for (const el of list) {
        if (el.parentElement && !el.parentElement.style.perspective) el.parentElement.style.perspective = "120vmin";
      }
      tl.fromTo(list, { rotationY: o.from ?? -m.turnDeg, opacity: 0 }, { rotationY: o.to ?? 0, opacity: 1, duration, ease: o.ease || m.ease, immediateRender: true }, at);
      return at + duration;
    },
    idle(tl, list, at, o, m) {
      const until = o.until ?? tl.__aeroLength;
      const amount = vmin(o.distance ?? m.idle);
      const half = s(m.idlePeriod / 2);
      if (amount <= 0 || until - at < half) return at;
      // A whole number of half-periods that fits: finite, so every frame is fixed.
      const repeats = Math.max(0, Math.floor((until - at) / half) - 1);
      tl.to(list, { y: `-=${amount}`, duration: half, ease: "sine.inOut", yoyo: true, repeat: repeats }, at);
      return at + half * (repeats + 1);
    },
  };

  /** The one marked word of a title. A look may give it a font of its own (a slanted serif):
   *  it takes that, if the font has its letters. A word with others (Greek) keeps the title's
   *  font, slanted, so it is never drawn in two fonts. Without such a font nothing changes. */
  function marked(el) {
    if (!el) return;
    const look = getComputedStyle(el);
    if (!look.getPropertyValue("--type-font-marked").trim()) return;
    el.style.color = "var(--color-marked)";
    el.style.fontStyle = "italic";
    if (/^[\p{Script=Latin}\p{Script=Common}]*$/u.test(el.textContent)) {
      el.style.fontFamily = "var(--type-font-marked)";
      el.style.fontWeight = "var(--type-marked-weight)";
      el.style.fontSize = "var(--type-marked-size)";
      el.style.letterSpacing = "-0.01em";
      el.style.lineHeight = "1";
    }
  }

  // A word of an alphabet, up to 30 letters: longer ones (links, keys) may break.
  const WORD = /[\p{Script=Latin}\p{Script=Greek}\p{Script=Cyrillic}\p{M}\d.,'\u2019;:!?]+/gu;
  const box = (node) => {
    let el = node.parentElement;
    while (el.parentElement && getComputedStyle(el).display.startsWith("inline")) el = el.parentElement;
    return el;
  };
  function splitWord(node) {
    const range = document.createRange();
    for (const word of node.data.matchAll(WORD)) {
      if (word[0].length < 4 || word[0].length > 30) continue;
      range.setStart(node, word.index);
      range.setEnd(node, word.index + word[0].length);
      if (range.getClientRects().length > 1) return true;
    }
    return false;
  }
  /** Text whose box is too narrow for one of its words gets smaller, with the others of its
   *  kind, until no word is split over two lines (long Greek words in 9:16). */
  function keepWords(root) {
    if (!root || !document.createTreeWalker) return;
    const kinds = new Map();
    const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    while (walk.nextNode()) {
      const node = walk.currentNode;
      if (!node.data.trim() || /^(SCRIPT|STYLE)$/.test(node.parentElement.tagName)) continue;
      const el = box(node);
      const key = `${el.tagName} ${el.className} ${el.parentElement ? el.parentElement.className : ""}`;
      if (!kinds.has(key)) kinds.set(key, { nodes: [], boxes: new Map() });
      const kind = kinds.get(key);
      kind.nodes.push(node);
      kind.boxes.set(el, [el.style.fontSize, parseFloat(getComputedStyle(el).fontSize)]);
    }
    const unit = Math.min(innerWidth, innerHeight) / 100;
    for (const { nodes, boxes } of kinds.values()) {
      let scale = 1;
      while (nodes.some(splitWord) && scale > 0.5) {
        scale *= 0.95;
        boxes.forEach(([, size], el) => { el.style.fontSize = `${(size * scale) / unit}vmin`; });
      }
      // It would not fit at half the size either: it breaks, as big as it was.
      if (scale < 1 && nodes.some(splitWord)) boxes.forEach(([own], el) => { el.style.fontSize = own; });
    }
  }

  class Motion {
    constructor(options = {}) {
      this.root = options.root || document.querySelector("[data-composition-id]");
      this.id = options.id || (this.root && this.root.dataset.compositionId) || "graphic";
      this.length = options.length || parseFloat(this.root && this.root.dataset.duration) || 4;
      this.n = numbers();
      this.verbs = Object.assign({}, VERBS, window.__aeroMotionVerbs || {});
      gsap.defaults({ duration: s(this.n.duration), ease: this.n.ease });
      this.tl = gsap.timeline({ paused: true });
      this.tl.__aeroLength = this.length;
      keepWords(this.root);
      // Again in the style's own font, when it was not there yet.
      if (document.fonts && document.fonts.status === "loading") document.fonts.ready.then(() => keepWords(this.root));
    }
    run(verb, target, at, o) {
      const list = els(target, this.root);
      if (!list.length) return at;
      return this.verbs[verb].call(VERBS, this.tl, list, at, o || {}, this.n, this);
    }
    enter(t, at, o) { return this.run("enter", t, at, o); }
    exit(t, at, o) { return this.run("exit", t, at, o); }
    reveal(t, at, o) { return this.run("reveal", t, at, o); }
    emphasize(t, at, o) { return this.run("emphasize", t, at, o); }
    count(t, at, o) { return this.run("count", t, at, o); }
    draw(t, at, o) { return this.run("draw", t, at, o); }
    turn(t, at, o) { return this.run("turn", t, at, o); }
    idle(t, at, o) { return this.run("idle", t, at, o); }
    /** `verb` (enter by default) on each of `targets` in turn, the pack's stagger apart. */
    stagger(t, at, o = {}) {
      if (this.verbs.stagger) return this.verbs.stagger.call(VERBS, this.tl, els(t, this.root), at, o, this.n, this);
      const each = s(o.each ?? this.n.stagger);
      let end = at;
      els(t, this.root).forEach((el, i) => {
        end = Math.max(end, this.run(o.verb || "enter", el, at + i * each, o));
      });
      return end;
    }
    /** Pads the timeline to the clip's length and registers it for HyperFrames. */
    done() {
      // Greek capitals drop their accents, which a page only does when it says it is Greek.
      if (/\p{Script=Greek}/u.test(document.body.textContent)) document.documentElement.lang = "el";
      this.tl.set({}, {}, this.length);
      window.__timelines = window.__timelines || {};
      window.__timelines[this.id] = this.tl;
      return this.tl;
    }
  }
  /** The library's ink engravings are dark lines on nothing: on a dark ground they would not
   * be seen, so `box` becomes the pale card they are printed on. Any other picture, or a light
   * ground, changes nothing. */
  function print(box, file) {
    if (!box || !/(^|\/)broadsheet-[^/]*$/.test(String(file || ""))) return;
    const hex = getComputedStyle(box).getPropertyValue("--color-ground").trim();
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
    if (!(0.3 * r + 0.59 * g + 0.11 * b < 110)) return;
    box.style.background = "var(--color-ink)";
    box.style.borderRadius = "var(--surface-radius)";
  }
  window.AeroMotion = {
    timeline: (options) => new Motion(options),
    numbers,
    marked,
    print,
    verbs: ["enter", "exit", "reveal", "emphasize", "stagger", "count", "draw", "turn", "idle"],
  };
})();
