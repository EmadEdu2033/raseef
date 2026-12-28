// The small copy of Raseef in the first view: a window that pours into its icon, and icons that grow.
const $ = (id) => document.getElementById(id);
const stage = $('stage'), sea = $('sea'), dock = $('dock'), down = $('down'), hint = $('hint'), photo = $('photo');
const pen = sea.getContext('2d');
const calm = matchMedia('(prefers-reduced-motion: reduce)');
const POUR = 620; // ms
const BAR = 34;

const ICONS = {
  start: '<rect x="5" y="5" width="17" height="17" rx="6" fill="#7de3d4"/><rect x="26" y="5" width="17" height="17" rx="6" fill="#bff3ea"/><rect x="5" y="26" width="17" height="17" rx="6" fill="#bff3ea"/><rect x="26" y="26" width="17" height="17" rx="6" fill="#7de3d4"/>',
  files: '<path d="M4 13a5 5 0 0 1 5-5h9l5 5h16a5 5 0 0 1 5 5v18a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5z" fill="#e9a63a"/><rect x="4" y="18" width="40" height="23" rx="5" fill="#ffd08a"/>',
  web: '<circle cx="24" cy="24" r="20" fill="#1c8fa8"/><path d="M24 4c8 9 8 31 0 40M24 4c-8 9-8 31 0 40M4 24h40M8 14h32M8 34h32" fill="none" stroke="#dff5ef" stroke-width="2.4"/>',
  notes: '<rect x="7" y="4" width="34" height="40" rx="7" fill="#f5efe2"/><path d="M14 15h20M14 23h20M14 31h12" stroke="#0b3a5c" stroke-width="3" stroke-linecap="round"/>',
  photo: '<rect x="4" y="4" width="40" height="40" rx="11" fill="#ff8f70"/><circle cx="31" cy="17" r="5" fill="#fff1d0"/><path d="M4 36l12-14 9 9 6-6 13 12a11 11 0 0 1-11 7H15A11 11 0 0 1 4 36z" fill="#5a2c5c"/>',
  music: '<rect x="4" y="4" width="40" height="40" rx="11" fill="#0b3a5c"/><path d="M19 33V15l15-3v18" fill="none" stroke="#7de3d4" stroke-width="3.4"/><circle cx="15.500" cy="33" r="4.500" fill="#7de3d4"/><circle cx="30.500" cy="30" r="4.500" fill="#7de3d4"/>',
  gear: '<circle cx="24" cy="24" r="13" fill="none" stroke="#c4d6dc" stroke-width="8"/><g stroke="#c4d6dc" stroke-width="7" stroke-linecap="round"><path d="M24 5v4M24 39v4M5 24h4M39 24h4M10.600 10.600l2.800 2.800M34.600 34.600l2.800 2.800M10.600 37.400l2.800-2.800M34.600 13.400l2.800-2.800"/></g>',
};
const icons = [...dock.children];
for (const b of icons) b.innerHTML = `<svg viewBox="0 0 48 48" aria-hidden="true">${ICONS[b.dataset.icon]}</svg>`;

let box = null;      // where the window is
let picture = null;  // what it looks like
let at = 0;          // 0 open, 1 in its icon
let running = 0;

function place() {
  const w = stage.clientWidth, h = stage.clientHeight, dpr = Math.min(2, devicePixelRatio || 1);
  sea.width = w * dpr;
  sea.height = h * dpr;
  pen.setTransform(dpr, 0, 0, dpr, 0, 0);
  const wide = w > 900, ww = wide ? Math.min(560, w * 0.38) : Math.min(420, w - 48);
  const wh = ww * 0.62 + BAR, floor = h - 120;
  const start = document.documentElement.dir === 'rtl' ? w * 0.06 : w * 0.94 - ww;
  box = { x: wide ? start : (w - ww) / 2, y: wide ? Math.max(110, floor - wh - 60) : floor - wh, w: ww, h: wh };
  picture = paint(ww, wh, dpr);
  down.style.left = `${box.x + box.w - 125}px`;
  down.style.top = `${box.y}px`;
  hint.style.left = `${box.x + box.w - 131}px`;
  hint.style.top = `${box.y - 40}px`;
  draw();
}

function paint(w, h, dpr) {
  const c = document.createElement('canvas');
  c.width = w * dpr;
  c.height = h * dpr;
  const p = c.getContext('2d');
  p.scale(dpr, dpr);
  p.beginPath();
  p.roundRect(0, 0, w, h, 12);
  p.clip();
  const sky = p.createLinearGradient(0, BAR, 0, h);
  [[0, '#ffb27a'], [0.45, '#ff7f6b'], [0.8, '#7b3f6e'], [1, '#2d2350']].forEach(([o, k]) => sky.addColorStop(o, k));
  p.fillStyle = sky;
  p.fillRect(0, BAR, w, h);
  p.fillStyle = '#fff1d0';
  p.beginPath();
  p.arc(w * 0.68, BAR + (h - BAR) * 0.36, w * 0.075, 0, 7);
  p.fill();
  const H = h - BAR;
  const hills = [['#8a3f66', [0.62, 0.4, 0.55, 0.3, 0.62, 0.45, 0.66]], ['#5a2c5c', [0.75, 0.6, 0.76, 0.56, 0.78, 0.64, 0.74]], ['#2b1c40', [0.9, 0.84, 0.86, 0.9, 0.88, 0.84, 0.88]]];
  for (const [colour, tops] of hills) {
    p.fillStyle = colour;
    p.beginPath();
    p.moveTo(0, h);
    tops.forEach((t, i) => p.lineTo((i / (tops.length - 1)) * w, BAR + t * H));
    p.lineTo(w, h);
    p.fill();
  }
  p.fillStyle = '#f3f6f5';
  p.fillRect(0, 0, w, BAR);
  p.strokeStyle = '#0b2538';
  p.lineWidth = 1.2;
  const m = BAR / 2;
  p.stroke(new Path2D(`M${w - 110} ${m}h11M${w - 68} ${m - 5}h10v10h-10zM${w - 28} ${m - 5}l10 10M${w - 18} ${m - 5}l-10 10`));
  return c;
}

const smooth = (t) => { t = Math.max(0, Math.min(1, t)); return t * t * (3 - 2 * t); };

// First the lower edge narrows towards the icon, then the whole window slides down the funnel.
function draw() {
  pen.clearRect(0, 0, stage.clientWidth, stage.clientHeight);
  if (at >= 1) return;
  if (at <= 0) {
    pen.save();
    pen.shadowColor = '#0008';
    pen.shadowBlur = 40;
    pen.shadowOffsetY = 18;
    pen.drawImage(picture, box.x, box.y, box.w, box.h);
    pen.restore();
    return;
  }
  const s = stage.getBoundingClientRect(), k = photo.getBoundingClientRect();
  const goal = { x: k.left - s.left + 6, w: k.width - 12, y: k.top - s.top + 6 };
  const bend = smooth(at / 0.42), slide = smooth((at - 0.22) / 0.78) * (goal.y - box.y);
  const way = goal.y - box.y, STEP = 2, scale = picture.height / box.h;
  for (let y = 0; y < box.h; y += STEP) {
    const to = box.y + y + slide;
    if (to > goal.y) break;
    const f = smooth((to - box.y) / way) * bend;
    const x = box.x + (goal.x - box.x) * f, w = box.w + (goal.w - box.w) * f;
    pen.drawImage(picture, 0, y * scale, picture.width, STEP * scale, x, to, w, STEP + 0.6);
  }
}

function pour(into) {
  cancelAnimationFrame(running);
  hint.style.opacity = 0;
  down.hidden = into;
  const from = at, to = into ? 1 : 0, began = performance.now();
  if (calm.matches) { at = to; draw(); return; }
  const step = (now) => {
    const t = Math.min(1, (now - began) / POUR);
    at = from + (to - from) * t;
    draw();
    if (t < 1) running = requestAnimationFrame(step);
  };
  running = requestAnimationFrame(step);
}
down.addEventListener('click', () => { pour(true); photo.focus({ preventScroll: true }); });
photo.addEventListener('click', () => pour(at < 0.5));

// Icons near the pointer grow and push the others aside.
const REACH = 120, MORE = 0.62;
function grow(x) {
  const size = icons[0].offsetWidth, mid = icons.map((b) => b.offsetLeft + size / 2);
  const by = mid.map((m) => (x === null ? 0 : MORE * smooth(1 - Math.abs(m - x) / REACH)));
  const all = by.reduce((a, b) => a + b, 0);
  let before = 0;
  dock.style.setProperty('--more', `${((all * size) / 2).toFixed(1)}px`);
  icons.forEach((b, i) => {
    const push = (before + by[i] / 2 - all / 2) * size;
    before += by[i];
    b.style.transform = by.some(Boolean) ? `translateX(${push.toFixed(1)}px) scale(${(1 + by[i]).toFixed(3)})` : '';
  });
}
dock.addEventListener('pointermove', (e) => {
  if (calm.matches || e.pointerType === 'touch') return;
  icons.forEach((b) => { b.style.transition = 'transform .08s linear'; });
  grow(e.clientX - dock.getBoundingClientRect().left);
});
dock.addEventListener('pointerleave', () => {
  icons.forEach((b) => { b.style.transition = 'transform .35s cubic-bezier(.16,1,.3,1)'; });
  grow(null);
});

$('lang').addEventListener('click', () => {
  const root = document.documentElement, ar = root.lang !== 'ar';
  root.lang = ar ? 'ar' : 'en';
  root.dir = ar ? 'rtl' : 'ltr';
  try { localStorage.setItem('lang', root.lang); } catch {}
  place();
});
addEventListener('resize', place);
place();
