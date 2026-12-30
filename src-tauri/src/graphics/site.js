// WEB-1: a public page's picture and where its lines are, for the website graphic. Run by the
// renderer's own Node with its puppeteer-core and chrome-headless-shell: node site.js <a file in
// the renderer's packages> <chrome> <address> <picture out> <width> <most height>.
// Prints one line of JSON: the page's title, its size, and every line of text on it in pixels.
import { createRequire } from "node:module";
import { lookup } from "node:dns/promises";
import { isIP } from "node:net";

const [, , base, chrome, address, out, widthArg, mostArg] = process.argv;
const require = createRequire(base);
const puppeteer = require("puppeteer-core");
const width = Number(widthArg) || 1280;
const most = Number(mostArg) || 6000;

// An address of this computer or a private network (as site.rs's private_ip says).
function privateIp(ip) {
  if (isIP(ip) === 4) {
    const [a, b] = ip.split(".").map(Number);
    return a === 0 || a === 10 || a === 127 || (a === 100 && b >= 64 && b < 128) || (a === 169 && b === 254) || (a === 172 && b >= 16 && b < 32) || (a === 192 && b === 168) || ip === "255.255.255.255";
  }
  const v6 = ip.toLowerCase();
  const mapped = v6.match(/^::ffff:(\d+\.\d+\.\d+\.\d+)$/);
  if (mapped) return privateIp(mapped[1]);
  // The same written in hex, as URL writes it: ::ffff:c0a8:101.
  const hex = v6.match(/^::ffff:([0-9a-f]{1,4}):([0-9a-f]{1,4})$/);
  if (hex) {
    const [hi, lo] = [parseInt(hex[1], 16), parseInt(hex[2], 16)];
    return privateIp(`${hi >> 8}.${hi & 255}.${lo >> 8}.${lo & 255}`);
  }
  return v6 === "::1" || v6 === "::" || /^f[cd]/.test(v6) || /^fe[89ab]/.test(v6);
}

// A page the browser is sent to, its first address or a redirect: never this computer's or a
// private network's, by its name or by what the name stands for.
async function privatePage(url) {
  let host;
  try {
    const parsed = new URL(url);
    if (!/^https?:$/.test(parsed.protocol)) return parsed.protocol !== "about:" && parsed.protocol !== "data:";
    host = parsed.hostname.replace(/^\[|\]$/g, "").toLowerCase();
  } catch {
    return true;
  }
  if (host === "localhost" || /\.(local|localhost|internal)$/.test(host)) return true;
  if (isIP(host)) return privateIp(host);
  const found = await lookup(host, { all: true }).catch(() => []);
  return found.some((a) => privateIp(a.address));
}

const args = ["--hide-scrollbars", "--mute-audio", "--no-first-run"];
// Chrome refuses its sandbox to root (a Linux server or container).
if (process.getuid?.() === 0) args.push("--no-sandbox");
const browser = await puppeteer.launch({
  executablePath: chrome,
  headless: "shell",
  args,
  defaultViewport: { width, height: 900, deviceScaleFactor: 1 },
});
try {
  const page = await browser.newPage();
  // No sign-in: a fresh profile with no cookies, as anyone sees the page.
  let answer = null;
  let refused = null;
  await page.setRequestInterception(true);
  page.on("request", async (request) => {
    if (request.isInterceptResolutionHandled()) return;
    // Only where the page itself goes (a redirect too): what a public page loads is its own.
    if (request.isNavigationRequest() && request.frame() === page.mainFrame() && (await privatePage(request.url()))) {
      refused = request.url();
      return request.abort("blockedbyclient");
    }
    return request.continue();
  });
  page.on("response", (response) => {
    const request = response.request();
    const status = response.status();
    // The page's own answer: the first that is not a redirect.
    if (!answer && request.isNavigationRequest() && request.frame() === page.mainFrame() && (status < 300 || status >= 400)) answer = response;
  });
  await page.goto(address, { waitUntil: "networkidle2", timeout: 45000 }).catch(async (error) => {
    if (refused) return;
    // Offline, a name that is not found, a certificate refused: Chrome shows its own error
    // page, which is never the page.
    if (error.name !== "TimeoutError") throw error;
    // A page that never goes quiet (ads, live feeds) is taken as it is once loaded.
    if (!(await page.evaluate(() => document.readyState).catch(() => ""))) throw error;
  });
  if (refused) throw new Error(`it led to ${refused.slice(0, 120)}, not a public page: only pages anyone can open come in`);
  if (!answer || page.url().startsWith("chrome-error:")) throw new Error("the site did not answer");
  // An error page (not found, turned away, sign-in wanted) is not the page.
  if (answer && answer.status() >= 400) throw new Error(`the site answered ${answer.status()} ${answer.statusText().slice(0, 80)}`.trim());
  const seen = await page.evaluate(async (most) => {
    // Pictures that wait to be scrolled to: scroll down the page once, then back.
    for (let y = 0; y < Math.min(document.documentElement.scrollHeight, most); y += 700) {
      window.scrollTo(0, y);
      await new Promise((done) => setTimeout(done, 120));
    }
    window.scrollTo(0, 0);
    await new Promise((done) => setTimeout(done, 400));
    // Cookie and sign-up boxes over the page are not the page.
    for (const el of document.querySelectorAll("body *")) {
      const style = getComputedStyle(el);
      if (style.position !== "fixed" && style.position !== "sticky") continue;
      const words = (el.innerText || "").toLowerCase();
      if (/cookie|consent|privacy|subscribe|sign up|newsletter|accept/.test(words) && style.position === "fixed") el.remove();
      // A bar or a side list that follows the scroll shows once, where it starts.
      else if (style.position === "sticky") el.style.position = "relative";
      else el.style.position = "absolute";
    }
    await document.fonts?.ready;
    const height = Math.min(document.documentElement.scrollHeight, most);
    // Every line of text: the words of each text node, put together by the line they sit on.
    const lines = [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    const range = document.createRange();
    let count = 0;
    for (let node = walker.nextNode(); node && count < 20000; node = walker.nextNode()) {
      const parent = node.parentElement;
      if (!parent || /^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE)$/.test(parent.tagName)) continue;
      const style = getComputedStyle(parent);
      if (style.visibility === "hidden" || style.display === "none" || Number(style.opacity) === 0) continue;
      const text = node.textContent;
      let line = null;
      for (const match of text.matchAll(/\S+/g)) {
        count++;
        range.setStart(node, match.index);
        range.setEnd(node, match.index + match[0].length);
        const box = range.getBoundingClientRect();
        if (!(box.width > 0 && box.height > 0)) continue;
        const y = box.top + window.scrollY;
        if (y < 0 || y + box.height > height) continue;
        if (line && Math.abs(line.y - y) < box.height * 0.5 && box.left >= line.x + line.w - 2) {
          line.w = box.right - line.x;
          line.h = Math.max(line.h, box.height);
          line.text += " " + match[0];
        } else {
          line = { text: match[0], x: box.left, y, w: box.width, h: box.height };
          lines.push(line);
        }
      }
    }
    // One line on screen made of several text nodes (a link inside a sentence) is one line.
    // The page's own order is kept: it is the order it is read in, column by column.
    const joined = [];
    for (const line of lines) {
      const last = joined[joined.length - 1];
      if (last && Math.abs(last.y - line.y) < Math.min(last.h, line.h) * 0.5 && line.x >= last.x + last.w - 2 && line.x - (last.x + last.w) < line.h * 1.5) {
        last.w = line.x + line.w - last.x;
        last.h = Math.max(last.h, line.h);
        last.text += " " + line.text;
      } else {
        joined.push({ ...line });
      }
    }
    const round = (n) => Math.round(n * 10) / 10;
    return {
      title: document.title || "",
      height,
      lines: joined.map((l) => ({ text: l.text, x: round(l.x), y: round(l.y), w: round(l.w), h: round(l.h) })),
    };
  }, most);
  await page.screenshot({
    path: out,
    type: "jpeg",
    quality: 88,
    clip: { x: 0, y: 0, width, height: seen.height },
    captureBeyondViewport: true,
  });
  process.stdout.write(JSON.stringify({ title: seen.title, width, height: seen.height, lines: seen.lines }) + "\n");
} finally {
  await browser.close();
}
