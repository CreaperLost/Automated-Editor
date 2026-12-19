import React from "react";
import { presetBackgroundCss, type CaptionStyle, type ColorRoles, type Style, type StyleBackground, type TypePart } from "../../lib/types";

/** The colours and fonts of the style's parts (KIT-1); a neutral look until they load. */
export interface SampleLook {
  roles?: ColorRoles;
  fonts?: TypePart["fonts"];
}
const look = (l?: SampleLook) => ({
  colors: {
    background: l?.roles?.surface ?? "#ffffff",
    text: l?.roles?.ink ?? "#111111",
    muted: l?.roles?.muted ?? "#666666",
    accent: l?.roles?.accent ?? "#2563eb",
  },
  fonts: { title: { family: l?.fonts?.title?.family ?? "Inter" }, body: { family: l?.fonts?.body?.family ?? "" } },
});

/** A background as CSS: a built-in one, a gradient or one colour. */
export function backgroundCss(background: StyleBackground): string {
  if (background.type === "preset") return presetBackgroundCss(background.preset);
  if (background.type === "gradient") return `linear-gradient(135deg, ${background.colorStart}, ${background.colorEnd})`;
  // The blurred screen, suggested: a dark wash of colour.
  if (background.type === "blur") return "linear-gradient(135deg, #2b3a4a, #1a1f29)";
  return background.colorStart;
}

const fontStack = (family: string | undefined) =>
  family?.trim() ? `"${family.trim()}", Inter, system-ui, sans-serif` : "Inter, system-ui, sans-serif";

/** `#rrggbb` at `opacity`, for the caption box. */
function withOpacity(hex: string, opacity: number): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return hex;
  const n = parseInt(m[1], 16);
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${opacity})`;
}

const CAPTION_WORDS = ["Now", "click", "Export", "to", "finish"];
/** The caption's emphasis word, and how far a karaoke caption has lit (the words said). */
const EMPHASIS = 2;
const SAID = 3;

/// One caption line as the style draws it: its font, weight, colours, outline or box, the
/// emphasis word in colour, and a still of how its words appear (pop, karaoke, static, word colour).
export const CaptionSample: React.FC<{ style: Style; captionStyle?: CaptionStyle; scale?: number; parts?: SampleLook }> = ({
  style,
  captionStyle,
  scale = 1,
  parts,
}) => {
  const brand = look(parts);
  const c = style.captions;
  const how = captionStyle ?? c.style;
  const emphasisColor = c.emphasisColor || brand.colors.accent;
  const o = Math.max(1, Math.round(2 * (c.outlineWidth ?? 1)));
  const outline = c.outline ? `0 0 ${o}px #000, 0 0 ${o}px #000, 0 1px ${o + 1}px rgba(0,0,0,.8)` : "0 1px 3px rgba(0,0,0,.45)";
  return (
    <span
      className="inline-flex flex-wrap justify-center gap-x-[0.28em] rounded-[0.3em] px-[0.45em] py-[0.15em] leading-tight"
      style={{
        fontFamily: fontStack(brand.fonts.title.family),
        fontWeight: c.weight || 700,
        fontSize: `${14 * scale}px`,
        color: c.textColor,
        background: c.box.on ? withOpacity(c.box.color, c.box.opacity) : undefined,
        textShadow: c.box.on ? undefined : outline,
      }}
    >
      {CAPTION_WORDS.map((word, i) => {
        const emphasis = c.emphasis && i === EMPHASIS;
        // Word colour: the word being said in the active colour.
        const active = how === "highlight" && i === SAID - 1;
        // Pop: the words said so far, the last one landing; karaoke: all, those not said yet dim.
        if (how === "pop" && i >= SAID) return null;
        return (
          <span
            key={word}
            style={{
              color: active ? c.activeColor || "#FACC15" : emphasis ? emphasisColor : undefined,
              opacity: how === "karaoke" && i >= SAID ? 0.4 : 1,
              display: "inline-block",
              transform: how === "pop" && i === SAID - 1 ? "scale(1.12)" : undefined,
            }}
          >
            {word}
          </span>
        );
      })}
    </span>
  );
};

/// What the style looks like on a 16:9 frame, drawn from its values: the frame's background,
/// the screen with its corners and shadow, the camera with its border, a graphic card in the
/// brand's colours and fonts (corners and padding from the look), and a caption. A sketch,
/// not a render: Preview under Graphics renders the video's own graphics.
export const StyleSample: React.FC<{ style: Style; parts?: SampleLook }> = ({ style, parts }) => {
  const { colors, fonts } = look(parts);
  const g = style.graphics;
  const screen = style.frame.screen;
  const camera = style.frame.camera;
  const radius = (px: number) => `${Math.round(px * g.roundness)}px`;
  const pad = (px: number) => `${Math.round(px * g.density)}px`;
  return (
    <div
      className="relative aspect-video w-full overflow-hidden rounded-control border border-studio-800"
      style={{ background: backgroundCss(style.frame.background) }}
      role="img"
      aria-label="A sketch of the style: the frame, a graphic card and a caption"
    >
      {/* The screen recording, as a plain window. */}
      <div
        className="absolute left-[6%] top-[8%] h-[70%] w-[64%] overflow-hidden bg-[#f4f5f7]"
        style={{
          borderRadius: `${screen.cornerRadiusPx * 0.35}px`,
          boxShadow: screen.shadowBlurPx
            ? `0 ${screen.shadowBlurPx * 0.15}px ${screen.shadowBlurPx * 0.5}px rgba(0,0,0,${screen.shadowOpacity ?? 0.4})`
            : undefined,
          transform: screen.turnDeg || screen.leanDeg ? `perspective(400px) rotateY(${screen.turnDeg}deg) rotateX(${screen.leanDeg}deg)` : undefined,
        }}
      >
        <div className="flex h-[12%] items-center gap-[3%] bg-[#e3e5ea] px-[3%]">
          <span className="h-1 w-1 rounded-full bg-[#f87171]" />
          <span className="h-1 w-1 rounded-full bg-[#fbbf24]" />
          <span className="h-1 w-1 rounded-full bg-[#34d399]" />
        </div>
        <div className="space-y-[4%] p-[5%]">
          <div className="h-1 w-3/4 rounded-full bg-[#cfd3da]" />
          <div className="h-1 w-1/2 rounded-full bg-[#cfd3da]" />
          <div className="h-1 w-2/3 rounded-full bg-[#cfd3da]" />
        </div>
      </div>
      {/* The camera. */}
      <div
        className="absolute bottom-[8%] right-[5%] aspect-square w-[20%] rounded-full"
        style={{
          background:
            camera.background === "color" && camera.backgroundColor
              ? camera.backgroundColor
              : "radial-gradient(circle at 50% 38%, #e8c4a8 0 22%, transparent 23%), radial-gradient(ellipse 48% 38% at 50% 100%, #4b5563 0 99%, transparent 100%), #9ca3af",
          border: camera.borderWidth ? `${camera.borderWidth * 0.5}px solid ${camera.borderColor}` : undefined,
          boxShadow: camera.shadow ? "0 2px 8px rgba(0,0,0,.45)" : undefined,
        }}
      />
      {/* A graphic card in the brand's colours. */}
      <div
        className="absolute right-[5%] top-[8%] w-[42%] space-y-[3px]"
        style={{
          background: colors.background,
          borderRadius: radius(8),
          padding: pad(8),
          boxShadow: "0 3px 10px rgba(0,0,0,.25)",
          fontSize: `${9 * g.size}px`,
        }}
      >
        <div className="h-[3px] w-6 rounded-full" style={{ background: colors.accent }} />
        <div
          className="font-bold leading-tight"
          style={{ color: colors.text, fontFamily: fontStack(fonts.title.family), fontSize: "1.35em" }}
        >
          Step 2: Export
        </div>
        <div style={{ color: colors.muted, fontFamily: fontStack(fonts.body.family || fonts.title.family) }}>
          Pick a size, then save
        </div>
      </div>
      {/* The caption. */}
      <div className="absolute inset-x-0 bottom-[6%] flex justify-center px-[26%]">
        <CaptionSample style={style} scale={0.8} parts={parts} />
      </div>
    </div>
  );
};
