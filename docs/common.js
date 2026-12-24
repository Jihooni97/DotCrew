'use strict';
const $ = s => document.querySelector(s);
const all = s => [...document.querySelectorAll(s)];
const calm = matchMedia('(prefers-reduced-motion: reduce)');
const save = (key, value) => { try { localStorage.setItem('dotcrew-' + key, value); } catch {} };
const saved = key => { try { return localStorage.getItem('dotcrew-' + key); } catch { return null; } };

let lang = saved('lang') || (navigator.language.startsWith('ko') ? 'ko' : 'en');
let pixel = PIXELS.find(p => p.id === saved('pixel')) || PIXELS[0];
let state = 'turn';
let moving = !calm.matches;
let frame = 0;
const t = (ko, en) => lang === 'ko' ? ko : en;

/* ---- Pixels ---- */

const rgb = hex => [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16));
const mix = (a, b, k) => a.map((v, i) => Math.round(v + (b[i] - v) * k));

// Which cells flash in a frame: the same rule as in the app (`flash` in src/pixels.rs).
function flash(i, j, f) {
  if (i < 0 || j < 0) return 0;
  const seed = ((i * 31 + 7) * (j * 17 + 3) + i * i * 5 + j * 11) % 97;
  return seed % 6 ? 0 : [1, .7, .2, 0, 0, .5][(f + seed / 6) % 6];
}

function character(ctx, p, x, y, cell, awake) {
  p.rows.forEach((row, j) => [...row].forEach((letter, i) => {
    if (!p.colors[letter]) return;
    let color = rgb(p.colors[letter]);
    if (awake && !p.cut.includes(letter)) {
      const near = Math.max(flash(i + 1, j, frame), flash(i - 1, j, frame), flash(i, j + 1, frame), flash(i, j - 1, frame));
      color = mix(mix(color, [0, 0, 0], .05), [255, 255, 255], Math.max(flash(i, j, frame), near * .45));
    }
    ctx.fillStyle = `rgb(${color})`;
    ctx.fillRect(x + i * cell, y + j * cell, cell, cell);
  }));
}

function tile(canvas, p) {
  const ctx = canvas.getContext('2d'), size = canvas.width;
  const fade = ctx.createLinearGradient(0, 0, 0, size);
  p.tile.forEach((c, i) => fade.addColorStop(i, c));
  ctx.clearRect(0, 0, size, size);
  ctx.fillStyle = fade;
  ctx.beginPath();
  ctx.roundRect(0, 0, size, size, size * .23);
  ctx.fill();
  const cols = p.rows[0].length, cell = Math.floor(size * .76 / Math.max(cols, p.rows.length));
  character(ctx, p, Math.round((size - cols * cell) / 2), Math.round((size - p.rows.length * cell) / 2), cell, false);
}

// The figure of a project comes from its name, as in src/crew.rs.
function figure(name) {
  let n = [...new TextEncoder().encode(name)].reduce((n, b) => (Math.imul(n, 33) ^ b) >>> 0, 5381);
  n = Math.imul(n, 0x9E3779B1) >>> 0;
  n = Math.imul((n ^ n >>> 15) >>> 0, 0x85EBCA6B) >>> 0;
  n = (n ^ n >>> 13) >>> 0;
  const pick = list => { const it = list[n % list.length]; n = Math.floor(n / list.length); return it; };
  const color = pick(PARTS.colors), head = pick(PARTS.heads), face = pick(PARTS.faces), feet = pick(PARTS.feet);
  return { color, rows: [...head, ...face, ...feet].map(r => r + [...r].reverse().join('')) };
}

function drawFigure(ctx, f, x, y, cell, light = 0) {
  f.rows.forEach((row, j) => [...row].forEach((c, i) => {
    if (c === '.') return;
    ctx.fillStyle = c === 'o' ? '#1b1220' : `rgb(${mix(rgb(f.color), [255, 170, 90], light)})`;
    ctx.fillRect(x + i * cell, y + j * cell, cell, cell);
  }));
}

/* ---- Words ---- */

// Every element with data-en holds the Korean words; the English ones are in the attribute.
function words() {
  document.documentElement.lang = lang;
  all('[data-en]').forEach(el => {
    el.dataset.ko ??= el.innerHTML;
    el.innerHTML = el.dataset[lang];
  });
  all('[data-lang]').forEach(b => b.setAttribute('aria-pressed', b.dataset.lang === lang));
}
