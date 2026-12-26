// Draws the app's icons. Run it again only if the chest changes.
import { chromium } from "playwright-core";
const chest = (ink) => `
  <path d="M24 120V84a40 40 0 0 1 40-40h128a40 40 0 0 1 40 40v36z" fill="${ink ?? "#ffbc47"}"/>
  <path d="M24 132h208v72a16 16 0 0 1-16 16H40a16 16 0 0 1-16-16z" fill="${ink ?? "#e5932d"}"/>
  ${ink ? "" : `<path d="M50 44.5h12V120H50zM194 44.5h12V120h-12z" fill="#d49c3b"/><path d="M50 132h12v88H50zM194 132h12v88h-12z" fill="#be7a25"/>
  <ellipse cx="128" cy="132" rx="32" ry="42" fill="#35220c"/><ellipse cx="128" cy="132" rx="13" ry="22" fill="#fff2cf"/>`}`;
const page = (size, ground, scale, ink) => `<body style="margin:0"><svg width="${size}" height="${size}" viewBox="0 0 256 256">
  ${ground ? `<rect width="256" height="256" fill="${ground}"/>` : ""}
  <g transform="translate(128 128) scale(${scale}) translate(-128 -132)">${chest(ink)}</g>
  ${ink ? `<ellipse cx="128" cy="128" rx="${32 * scale}" ry="${42 * scale}" fill="#000" style="mix-blend-mode:destination-out"/>` : ""}</svg>`;
const b = await chromium.launch({ channel: "chrome" });
const p = await b.newPage();
// iPhones and Android round the corners themselves, so these are full squares.
for (const [name, size, ground, scale, ink] of [["apple", 180, "#1f272b", 0.74], ["192", 192, "#1f272b", 0.74], ["512", 512, "#1f272b", 0.74], ["mask", 512, "#1f272b", 0.62]]) {
  await p.setViewportSize({ width: size, height: size });
  await p.setContent(page(size, ground, scale, ink));
  await p.screenshot({ path: `public/icons/${name}.png` });
}
// Android shows this one in the status bar, as a white shape.
await p.setViewportSize({ width: 96, height: 96 });
await p.setContent(`<body style="margin:0;background:transparent"><svg width="96" height="96" viewBox="0 0 256 256"><mask id="m"><rect width="256" height="256" fill="#fff"/><ellipse cx="128" cy="132" rx="34" ry="44" fill="#000"/></mask><g mask="url(#m)" transform="translate(128 128) scale(1.08) translate(-128 -132)">${chest("#fff")}</g></svg>`);
await p.screenshot({ path: "public/icons/badge.png", omitBackground: true });
await b.close();
