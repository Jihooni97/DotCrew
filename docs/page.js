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

// Who asks holds an arm up, and who rests has closed eyes, as `cells` in src/crew.rs.
function drawPose(ctx, f, tone) {
  const behind = [39, 26, 24], cell = 6, left = tone === 'turn' ? 0 : 6;
  const paint = (x, y, color) => { ctx.fillStyle = `rgb(${color})`; ctx.fillRect(left + x * cell, 9 + y * cell, cell, cell); };
  f.rows.forEach((row, y) => [...row].forEach((c, x) => {
    if (c !== '.') paint(x, y, c === '#' ? rgb(f.color) : tone === 'rest' ? mix(rgb(f.color), behind, .5) : behind);
  }));
  if (tone !== 'turn') return;
  const wide = f.rows[0].length, from = f.rows.findIndex((row, y) => y > 1 && row[wide - 1] === '#');
  [[0, 0], [1, -1], [1, -2]].forEach(([x, y]) => paint(wide + x, from + y, rgb(f.color)));
}

/* ---- Title ---- */

const LETTERS = {
  D: ['####.', '#...#', '#...#', '#...#', '#...#', '#...#', '####.'],
  o: ['.....', '.....', '.###.', '#...#', '#...#', '#...#', '.###.'],
  t: ['.#..', '.#..', '####', '.#..', '.#..', '.#..', '..##'],
  C: ['.####', '#....', '#....', '#....', '#....', '#....', '.####'],
  r: ['....', '....', '#.##', '##..', '#...', '#...', '#...'],
  e: ['.....', '.....', '.###.', '#...#', '#####', '#....', '.####'],
  w: ['.....', '.....', '#...#', '#...#', '#.#.#', '#.#.#', '.#.#.'],
};
function title() {
  let x = 0, cells = ['', ''];
  [...'DotCrew'].forEach((letter, n) => {
    const rows = LETTERS[letter];
    rows.forEach((row, y) => [...row].forEach((c, i) => {
      if (c === '#') cells[n < 3 ? 0 : 1] += `M${x + i + .04} ${y + .04}h.92v.92h-.92z`;
    }));
    x += rows[0].length + 1;
  });
  $('#title').innerHTML = `<svg viewBox="0 0 ${x - 1} 7" role="img" aria-label="DotCrew"><path fill="#ffefd8" d="${cells[0]}"/><path fill="#ffd48a" d="${cells[1]}"/></svg>`;
}

/* ---- Night scene ---- */

const FIRE = [
  ['....y....', '...oy....', '...oyo...', '..royo.r.', '..ryyoor.', '.rryyyor.', '.royyyoor', '.rrowworr', '..roowor.'],
  ['.....y...', '....yo...', '..r.yoo..', '..royyo..', '.rooyyor.', '.royyyor.', 'rroywyoor', 'rrowwwor.', '.roowoor.'],
  ['...y.....', '...yo....', '...oyo.r.', '.r.oyyor.', '.rroyyoo.', '.rooyyyor', '.roywyyor', 'rrowwwoor', '.rroowor.'],
];
const FLAME = { r: '#e8452f', o: '#ff8a3d', y: '#ffd35c', w: '#fff3cf' };
const CREW = ['payment-server', 'mobile-app', 'blog', 'docs'].map(figure);
const rand = n => { const v = Math.sin(n * 127.1 + 11.7) * 43758.5453; return v - Math.floor(v); };
const ridge = (x, seed, wide) => Math.sin(x / wide + seed) + .5 * Math.sin(x / wide * 2.3 + seed * 2) + .25 * Math.sin(x / wide * 5.1 + seed);

function scene() {
  const canvas = $('#sky'), box = canvas.getBoundingClientRect();
  if (!box.width) return;
  const narrow = matchMedia('(max-width:760px)').matches, unit = narrow ? 3 : 4;
  const w = Math.ceil(box.width / unit), h = Math.ceil(box.height / unit);
  if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
  const ctx = canvas.getContext('2d');
  const ground = h - 20;

  // The sky in bands, with a checkered row between two of them.
  const bands = ['#0f1433', '#141a40', '#1b214c', '#282654', '#3a2a56', '#4c2f50'];
  const tall = Math.ceil(ground / bands.length);
  bands.forEach((c, i) => {
    ctx.fillStyle = c;
    ctx.fillRect(0, i * tall, w, tall + 20);
    if (i) for (let x = i % 2; x < w; x += 2) ctx.fillRect(x, i * tall - 1, 1, 1);
  });
  for (let i = 0; i < w * h / 230; i++) {
    const x = Math.floor(rand(i) * w), y = Math.floor(rand(i + 500) * ground * .72);
    // None behind the words.
    if (y < 19 || (narrow ? y < ground * .62 : x < w * .53 && y > 24)) continue;
    const glow = (Math.floor(frame / 3) + i) % 9 === 0;
    ctx.fillStyle = glow ? '#ffffff' : i % 4 ? '#7f86bd' : '#ffe9c4';
    ctx.fillRect(x, y, 1, 1);
    if (glow && i % 3 === 0) { ctx.fillStyle = '#8c93cc'; ctx.fillRect(x - 1, y, 3, 1); ctx.fillRect(x, y - 1, 1, 3); ctx.fillStyle = '#fff'; ctx.fillRect(x, y, 1, 1); }
  }

  for (const [color, up, high, wide, seed] of [['#2b2450', 24, 9, 34, 1], ['#231c3f', 13, 6, 21, 4]]) {
    ctx.fillStyle = color;
    for (let x = 0; x < w; x++) { const y = Math.round(ground - up - ridge(x, seed, wide) * high); ctx.fillRect(x, y, 1, h - y); }
  }
  ctx.fillStyle = '#1a1428';
  for (let x = -4; x < w; x += 7) {
    const tree = 8 + Math.floor(rand(x + 40) * 12), at = x + Math.floor(rand(x) * 5);
    for (let j = 0; j < tree; j++) { const half = Math.floor(j / 3 + j % 3 * .8); ctx.fillRect(at - half, ground - tree + j + 1, half * 2 + 1, 1); }
  }

  // Firelight on the ground, in steps.
  const big = 2, fx = narrow ? Math.round(w / 2) : Math.min(Math.round(w * .755), w - 64), fy = ground + 7;
  ctx.fillStyle = '#271a18';
  ctx.fillRect(0, ground, w, h - ground);
  const flicker = frame % 2;
  [['#33211c', 74], ['#452a20', 54], ['#5f3724', 35]].forEach(([c, r]) => {
    ctx.fillStyle = c;
    r += flicker;
    for (let y = ground; y < h; y++) { const d = (y - fy) / 11, half = Math.floor(r * Math.sqrt(Math.max(0, 1 - d * d))); ctx.fillRect(fx - half, y, half * 2, 1); }
  });

  const seats = narrow ? [[-46, 1, 0], [-25, 4, 1], [10, 4, 2], [31, 1, 3]] : [[-58, 1, 0], [-34, 4, 1], [18, 4, 2], [42, 1, 3]];
  seats.forEach(([dx, dy, who], i) => {
    const hop = (Math.floor(frame / 4) + i) % 5 === 0 ? 1 : 0;
    drawFigure(ctx, CREW[who], fx + dx, ground - 14 + dy + 6 - hop, big, Math.abs(dx) < 35 ? .16 : .05);
  });
  ctx.fillStyle = '#6b4230';
  ctx.fillRect(fx - 9, fy + 2, 18, 2);
  ctx.fillStyle = '#4a2c22';
  ctx.fillRect(fx - 7, fy + 4, 14, 2);
  FIRE[Math.floor(frame / 1) % 3].forEach((row, j) => [...row].forEach((c, i) => {
    if (c !== '.') { ctx.fillStyle = FLAME[c]; ctx.fillRect(fx - 9 + i * big, fy - 16 + j * big, big, big); }
  }));
  for (let i = 0; i < 5; i++) {
    const age = (frame + i * 5) % 24;
    ctx.fillStyle = age < 12 ? '#ffb05c' : '#a8542f';
    ctx.fillRect(fx + Math.round(Math.sin(age / 3 + i * 2) * 5) + i * 2 - 4, fy - 18 - age * 2, 1, 1);
  }

  // The chosen character is the moon of this night.
  const cell = narrow ? 3 : 5, wide = pixel.rows[0].length * cell;
  const top = narrow ? ground - 72 : Math.round(ground * .2);
  character(ctx, pixel, Math.round(fx - wide / 2), top, cell, state !== 'rest');
}

/* ---- Menu bar and card ---- */

// On the card: tone, project, the lines and the state.
const SESSIONS = {
  turn: ['turn', 'payment-server', [['이 명령, 돌려도 될까요?', 'May I run this command?'], ['payment-server, 결제 테이블 마이그레이션', 'payment-server, Migrate the payments table']], ['2분째', '2m']],
  app: ['work', 'mobile-app', [['로그인 화면 새로 그리기', 'New login screen'], ['mobile-app', 'mobile-app']], ['코드 고치는 중', 'Changing the code']],
  api: ['work', 'payment-server', [['환불 API 테스트 추가', 'Refund API tests'], ['payment-server', 'payment-server']], ['명령 돌리는 중', 'Running a command']],
  blog: ['rest', 'blog', [['출시 소식 글 초안', 'Draft the launch post'], ['blog', 'blog']], ['쉬는 중', 'Resting']],
  docs: ['rest', 'docs', [['설치 문서 정리', 'Tidy up the install guide'], ['docs', 'docs']], ['쉬는 중', 'Resting']],
};
const SHOWN = { rest: ['blog', 'docs'], work: ['app', 'api', 'blog'], turn: ['turn', 'app', 'blog'] };
const LIMITS = [['Claude', 62, 41], ['Codex', 78, 37]];

function card() {
  const rows = SHOWN[state].map(key => {
    const [tone, project, [first, second], side] = SESSIONS[key];
    return `<div class="row ${tone}"><canvas width="60" height="60" data-project="${project}" data-tone="${tone}" aria-hidden="true"></canvas>
      <div><b>${t(...first)}</b><i>${t(...second)}</i></div><em>${t(...side)}</em></div>`;
  });
  const gauge = v => `<span class="gauge${v >= 70 ? ' warn' : ''}">${Array.from({ length: 10 }, (_, i) => `<u class="${i < Math.ceil(v / 10) ? 'on' : ''}"></u>`).join('')}</span><b class="percent">${v}%</b>`;
  const limits = LIMITS.map(([who, day, week]) => `<b>${who}</b><span>${t('5시간', '5 hours')}</span>${gauge(day)}<b></b><span>${t('주간', 'Week')}</span>${gauge(week)}`);
  $('#card').innerHTML = `${rows.join('')}<div class="limits">${limits.join('')}</div><div class="end">${t('DotCrew 열기', 'Open DotCrew')}<span>${t('종료', 'Quit')}</span></div>`;
  all('[data-project]').forEach(c => drawPose(c.getContext('2d'), figure(c.dataset.project), c.dataset.tone));
  $('#count').textContent = state === 'turn' ? '1' : '';
}

function menuItem() {
  const canvas = $('#item'), cols = pixel.rows[0].length, cell = Math.max(1, Math.floor(36 / pixel.rows.length));
  canvas.width = cols * cell;
  canvas.height = pixel.rows.length * cell;
  const ctx = canvas.getContext('2d');
  ctx.globalAlpha = state === 'rest' ? .47 : 1;
  character(ctx, pixel, 0, 0, cell, state !== 'rest');
}

/* ---- Page ---- */

function choose() {
  all('[data-tile]').forEach(c => tile(c, pixel));
  all('#crew button').forEach(b => b.setAttribute('aria-pressed', b.dataset.pixel === pixel.id));
  all('#states button').forEach(b => b.setAttribute('aria-pressed', b.dataset.state === state));
  card();
  menuItem();
  scene();
}

function speak() {
  document.documentElement.lang = lang;
  document.title = t('DotCrew · AI 코딩 에이전트가 나를 기다릴 때 알려주는 Mac 앱', 'DotCrew · A Mac app that tells you when your coding agents wait for you');
  all('[data-en]').forEach(el => {
    el.dataset.ko ??= el.innerHTML;
    el.innerHTML = el.dataset[lang];
  });
  all('[data-lang]').forEach(b => b.setAttribute('aria-pressed', b.dataset.lang === lang));
  $('#crew').innerHTML = PIXELS.map(p => `<button data-pixel="${p.id}"><canvas width="128" height="128" aria-hidden="true"></canvas>${p[lang]}</button>`).join('');
  all('#crew canvas').forEach((c, i) => tile(c, PIXELS[i]));
  $('#evening').src = `images/day-${lang}.png`;
  $('#evening').alt = t('오늘 하루 그림: 난로가 있는 방에 오늘 일한 캐릭터 다섯이 앉아 있고, 아래에 끝낸 일 18개, 일한 시간, 나를 기다린 시간이 적혀 있어요.', 'The picture of a day: the five figures that worked sit in a room with a fire. Below it 18 finished pieces of work, the time the agents worked and the time they waited.');
  $('#shot').src = `images/window-${lang}.png`;
  $('#shot').alt = t('DotCrew 창: 위에는 난로가 있는 방에 픽셀 캐릭터 여섯이 있고, 아래 목록에는 허락을 기다리는 세션과 에러로 멈춘 세션이 먼저, 작업 중인 세션이 그다음에 있어요.', 'The DotCrew window: six pixel figures in a room with a fire, and below it the list. A session that asks for permission and one stopped by an error come first, then the working ones.');
  $('#clock').textContent = new Intl.DateTimeFormat(lang, { weekday: 'short', hour: 'numeric', minute: '2-digit' }).format(new Date());
  $('#motion').textContent = moving ? t('움직임 멈추기', 'Stop the motion') : t('움직이기', 'Start the motion');
  choose();
}

document.addEventListener('click', e => {
  const b = e.target.closest('button');
  if (!b) return;
  if (b.dataset.lang) { lang = b.dataset.lang; save('lang', lang); speak(); }
  if (b.dataset.pixel) { pixel = PIXELS.find(p => p.id === b.dataset.pixel); save('pixel', pixel.id); choose(); }
  if (b.dataset.state) { state = b.dataset.state; choose(); }
  if (b.id === 'motion') { moving = !moving; speak(); }
});
calm.addEventListener('change', () => { moving = !calm.matches; speak(); });
new ResizeObserver(scene).observe($('header'));

// The app glitters at about this speed with two or three agents at work.
setInterval(() => {
  if (!moving || document.hidden) return;
  frame++;
  menuItem();
  if (scrollY < $('header').offsetHeight) scene();
}, 240);

title();
speak();
