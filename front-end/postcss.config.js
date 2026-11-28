/**
 * Tailwind 4 spaces `space-x-*`/`space-y-*` children with a margin after every child but the
 * last. The app was laid out with Tailwind 3's rule, a margin before every child but the first,
 * which differs where a child is inline (a label's text) or hidden. This puts the old rule back:
 * the same selector Tailwind 3 used, and the reverse flag set so the margin goes before.
 */
const tailwind3Spacing = {
  postcssPlugin: "tailwind3-spacing",
  Rule(rule) {
    if (!/space-[xy]-/.test(rule.selector) || !/>\s*:not\(:last-child\)/.test(rule.selector)) return;
    rule.selector = rule.selector.replace(/>\s*:not\(:last-child\)/g, "> :not([hidden]) ~ :not([hidden])");
    rule.walkDecls(/^--tw-space-[xy]-reverse$/, (decl) => {
      decl.value = "1";
    });
  },
};

export default {
  plugins: [(await import("@tailwindcss/postcss")).default(), tailwind3Spacing],
};
