{
const $ = (s, r = document) => r.querySelector(s), $$ = (s, r = document) => [...r.querySelectorAll(s)];
const html = document.documentElement, calm = matchMedia('(prefers-reduced-motion:reduce)');
const store = { get(k) { try { return localStorage[k] } catch { } }, set(k, v) { try { localStorage[k] = v } catch { } } };
const pl = () => html.lang == 'pl';

/* Language */
const spoken = [];
const words = () => {
  for (const e of $$('[data-pl-aria-label]')) e.setAttribute('aria-label', e.getAttribute(`data-${html.lang}-aria-label`));
  document.title = pl() ? 'USBscape, mapa USB Twojego komputera' : 'USBscape, a map of your USB';
  spoken.forEach(f => f());
};
$('#lang').onclick = () => { html.lang = pl() ? 'en' : 'pl'; store.set('lang', html.lang); words() };

/* The system of the visitor. Phones cannot run the program, they see Windows. */
const agent = navigator.userAgent, plat = navigator.userAgentData?.platform || navigator.platform || '';
const mobile = /android|iphone|ipad|mobile/i.test(agent) || (/mac/i.test(plat) && navigator.maxTouchPoints > 1);
const system = mobile ? null : /win/i.test(plat) ? 'windows' : /mac/i.test(plat) ? 'macos' : /linux|x11|cros/i.test(plat + agent) ? 'linux' : null;
const names = { windows: ['Windows', 'Windows'], linux: ['Linuksa', 'Linux'], macos: ['macOS', 'macOS'] };
const pick = s => {
  $$('.system').forEach(e => e.hidden = e.id != s);
  $(`[name=system][value=${s}]`).checked = true;
  $('.found').hidden = !system; $('.found').classList.toggle('off', s != system);
};
pick(system || 'windows');
spoken.push(() => $('#os').textContent = names[system || 'windows'][pl() ? 0 : 1]);
// Linux has three packages, so its button leads to the choice.
if (system != 'linux') $('#direct').href = $(`#${system || 'windows'} .button`).href;
$$('[name=system]').forEach(e => e.onchange = () => pick(e.value));
$$('.code button').forEach(b => b.onclick = async () => {
  const code = b.previousElementSibling, old = b.innerHTML;
  try { await navigator.clipboard.writeText(code.textContent); b.textContent = pl() ? 'Gotowe' : 'Copied'; setTimeout(() => b.innerHTML = old, 1600) }
  catch { getSelection().selectAllChildren(code) }
});

/* The cable in the bar: from the logo to the part that is on the screen. */
const links = $$('header nav a'), parts = links.map(a => $(a.hash)), cord = $('.cord');
let here = -1;
const lay = () => {
  const a = links[here];
  cord.classList.toggle('on', !!a);
  if (!a || !a.offsetParent) return;
  const bar = $('header').getBoundingClientRect(), l = $('header .logo svg').getBoundingClientRect(), r = a.getBoundingClientRect();
  const x = l.left - bar.left + 5, y = l.bottom - bar.top + 3, X = r.left - bar.left + r.width / 2, Y = r.bottom - bar.top + 5;
  const sag = 26 + (X - x) * .03, d = `M${x} ${y}C${x} ${y + sag * 1.4} ${X} ${Y + sag * 1.5} ${X} ${Y + 7}`;
  $$('path', cord).forEach(p => p.setAttribute('d', d));
  const tip = $('.tip', cord); tip.setAttribute('x', X - 8); tip.setAttribute('y', Y - 3);
};
const seek = () => {
  const y = innerHeight * .4; let n = -1;
  parts.forEach((p, i) => { const r = p.getBoundingClientRect(); if (r.top < y && r.bottom > y) n = i });
  if (n == here) return;
  links[here]?.removeAttribute('aria-current'); here = n; links[n]?.setAttribute('aria-current', 'true'); lay();
};
addEventListener('scroll', seek, { passive: true }); addEventListener('resize', lay); spoken.push(lay);

/* The first screen. Positions come from the pictures: millimetres on the axes of the renders. */
const bench = $('.bench'), plug = $('.plug'), plate = $('.plate'), ssd = $('.ssd');
const LINKS = [
  { rate: 41.2, core: 5, color: '#ff6a1a', wide: 62, flow: 5 },
  { rate: 431, core: 11, color: '#ff6a1a', wide: 92, flow: 1.3 },
  { rate: 1012, core: 17, color: '#2fd07a', wide: 125, flow: .55 },
];
const PLATE_MM = 100, PLATE_Y = .5, PLUG_MM = 36, PLUG_AT = [.5678, .3701], TAIL = 22, SSD_END = [0.1083, 0.6171], SSD_OUT = [-0.9709, 0.2396];
const TOTAL = 50000, IN = [.4067, -.3124], ROW = [.9135, .1391], GAP = 27;
const paths = Object.fromEntries(['shade', 'tube', 'core', 'flow'].map(k => [k, $('.cable .' + k)]));
let W = 0, mm = 0, holes = [], start = [0, 0], size = 0;
let at = [0, 0], goal = 0, depth = 1, held = null, tried = false;
const N = 30; let rope = [], old = [], piece = 0, busy = 0;
const measure = () => {
  const b = bench.getBoundingClientRect(); if (!b.width) return;
  W = b.width; const k = W / 900;
  const p = [plate.offsetLeft, plate.offsetTop, plate.offsetWidth, plate.offsetHeight];
  mm = p[2] / PLATE_MM;
  holes = [-1, 0, 1].map(i => [p[0] + p[2] / 2 + ROW[0] * GAP * i * mm, p[1] + p[3] * PLATE_Y + ROW[1] * GAP * i * mm]);
  size = PLUG_MM * mm; plug.style.width = size + 'px'; plug.style.height = size * 760 / 900 + 'px';
  start = [ssd.offsetLeft + ssd.offsetWidth * SSD_END[0], ssd.offsetTop + ssd.offsetHeight * SSD_END[1]];
  $$('label', bench).forEach((l, i) => { l.style.left = holes[i][0] + (W < 500 ? 4 * mm : 0) + 'px'; l.style.top = holes[i][1] + 14 * mm + 'px' });
  piece = W * .56 / N;
  paths.shade.style.strokeWidth = 26 * k; paths.tube.style.strokeWidth = 24 * k; paths.flow.style.strokeWidth = 4 * k; paths.shade.setAttribute('transform', `translate(${8 * k} ${20 * k})`);
  paths.core.style.strokeWidth = LINKS[goal].core * k;
  if (!held) at = seat(goal, depth);
  if (!rope.length) { rope = Array.from({ length: N + 1 }, (_, i) => [start[0] + (at[0] - start[0]) * i / N, start[1] + W * .3 * Math.sin(Math.PI * i / N)]); old = rope.map(p => [...p]) }
  wake();
};
// Where the front of the plug is when it sits `d` deep in a socket: 1 is in, 0 is just out.
const seat = (i, d) => { const out = (1 - d) * 13.5 * mm; return [holes[i][0] - IN[0] * out, holes[i][1] - IN[1] * out] };
const ends = () => {
  const tail = [at[0] - IN[0] * TAIL * mm, at[1] - IN[1] * TAIL * mm];
  return [start, [start[0] + SSD_OUT[0] * piece, start[1] + SSD_OUT[1] * piece], [tail[0] - .793 * piece, tail[1] + .609 * piece], tail];
};
const step = () => {
  const [a, b, c, d] = ends();
  // Slack, but not so much that it lies in loops.
  piece += (Math.max(W * .56, Math.hypot(d[0] - a[0], d[1] - a[1]) * 1.12) / N - piece) * .2;
  for (let i = 0; i <= N; i++) {
    const p = rope[i], o = old[i], vx = (p[0] - o[0]) * .965, vy = (p[1] - o[1]) * .965;
    old[i] = [p[0], p[1]]; p[0] += vx; p[1] += vy + W * .00055;
  }
  for (let r = 0; r < 24; r++) {
    rope[0] = [...a]; rope[1] = [...b]; rope[N - 1] = [...c]; rope[N] = [...d];
    for (let i = 0; i < N; i++) {
      const p = rope[i], q = rope[i + 1], x = q[0] - p[0], y = q[1] - p[1], l = Math.hypot(x, y) || 1, f = (l - piece) / l / 2;
      p[0] += x * f; p[1] += y * f; q[0] -= x * f; q[1] -= y * f;
    }
    // A thick cable does not like to fold.
    for (const [n, least] of [[2, piece * 1.95], [5, piece * 4.1]]) for (let i = 0; i <= N - n; i++) {
      const p = rope[i], q = rope[i + n], x = q[0] - p[0], y = q[1] - p[1], l = Math.hypot(x, y) || 1;
      if (l < least) { const f = (l - least) / l / 2 * .5; p[0] += x * f; p[1] += y * f; q[0] -= x * f; q[1] -= y * f }
    }
  }
  rope[0] = [...a]; rope[N] = [...d];
  return Math.max(...rope.map((p, i) => Math.hypot(p[0] - old[i][0], p[1] - old[i][1])));
};
const draw = () => {
  let d = `M${rope[0][0].toFixed(1)} ${rope[0][1].toFixed(1)}`;
  for (let i = 0; i < N; i++) {
    const [p, q, r, s] = [rope[Math.max(i - 1, 0)], rope[i], rope[i + 1], rope[Math.min(i + 2, N)]];
    d += `C${(q[0] + (r[0] - p[0]) / 6).toFixed(1)} ${(q[1] + (r[1] - p[1]) / 6).toFixed(1)} ${(r[0] - (s[0] - q[0]) / 6).toFixed(1)} ${(r[1] - (s[1] - q[1]) / 6).toFixed(1)} ${r[0].toFixed(1)} ${r[1].toFixed(1)}`;
  }
  Object.values(paths).forEach(p => p.setAttribute('d', d));
  plug.style.transform = `translate(${at[0] - size * PLUG_AT[0]}px,${at[1] - size * PLUG_AT[1]}px)`;
  // The metal that is behind the front of the socket cannot be seen.
  const inside = held ? 0 : depth, m = $('.metal', plug);
  m.style.visibility = inside == 1 ? 'hidden' : 'visible';
  if (!inside) m.style.clipPath = 'none';
  else {
    const x = size * PLUG_AT[0] + IN[0] * (1 - inside) * 13.5 * mm, y = size * PLUG_AT[1] + IN[1] * (1 - inside) * 13.5 * mm - 2.4 * mm, far = size, w = 5.9 * mm;
    m.style.clipPath = `polygon(${x - ROW[0] * far}px ${y - ROW[1] * far}px,${x + ROW[0] * w}px ${y + ROW[1] * w}px,${x + ROW[0] * w}px ${y + far}px,${x - far}px ${y + far}px)`;
  }
};
let still = 0, from = null, begun = 0;
const frame = now => {
  if (from) {
    // Out of one socket, across and into the next one.
    const t = Math.min((now - begun) / 420, 1), e = t < .5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2, to = seat(goal, 0);
    depth = Math.max(0, (t - .72) / .28);
    const [x, y] = t < .72 ? [from[0] + (to[0] - from[0]) * Math.min(1, e / .912), from[1] + (to[1] - from[1]) * Math.min(1, e / .912) + (1 - Math.abs(t / .36 - 1)) * 5 * mm] : seat(goal, depth);
    at = [x, y];
    if (t == 1) { from = null; depth = 1; arrive() }
  }
  let v = 0; for (let i = 0; i < 2; i++) v = step();
  draw();
  still = v < .06 && !held && !from ? still + 1 : 0;
  busy = still < 12 ? requestAnimationFrame(frame) : 0;
};
const wake = () => {
  still = 0;
  if (calm.matches) { cancelAnimationFrame(busy); busy = 0; if (from) { from = null; depth = 1; at = seat(goal, 1); arrive() } for (let i = 0; i < 400; i++) step(); draw() }
  else if (!busy) busy = requestAnimationFrame(frame);
};
const go = i => { goal = i; from = [...at]; begun = performance.now(); $$('[name=socket]')[i].checked = true; wake() };

const number = (x, n) => x.toLocaleString(html.lang, { minimumFractionDigits: n, maximumFractionDigits: n, useGrouping: false });
let shown = 41.2, count = 0, copied = 0, since = 0;
const arrive = () => {
  const l = LINKS[goal], k = W / 900;
  $$('label', bench)[goal].classList.add('seen');
  paths.core.style.stroke = l.color; $('.cable').style.setProperty('--pace', l.flow * 8 + 's'); paths.core.style.strokeWidth = l.core * k;
  $('#rate').style.fontStretch = l.wide + '%';
  const s = TOTAL / l.rate; $('#time').textContent = s < 60 ? `${Math.round(s)} s` : `${Math.floor(s / 60)} min ${Math.round(s % 60)} s`;
  const a = shown, t0 = performance.now(); cancelAnimationFrame(count);
  const tick = now => { const t = calm.matches ? 1 : Math.min((now - t0) / 600, 1); shown = a + (l.rate - a) * (1 - (1 - t) ** 3); $('#rate').textContent = Math.round(shown); if (t < 1) count = requestAnimationFrame(tick) };
  tick(t0); copied = 0; since = performance.now(); progress();
};
const progress = () => {
  const now = performance.now(); copied = Math.min(TOTAL, copied + (now - since) / 1000 * LINKS[goal].rate); since = now;
  $('#bar').style.transform = `scaleX(${copied / TOTAL})`; $('#done').textContent = number(copied / 1000, 1);
};
spoken.push(progress);

const near = p => { let best = 0, d = 1e9; holes.forEach((h, i) => { const l = Math.hypot(h[0] - p[0] - IN[0] * 6 * mm, h[1] - p[1] - IN[1] * 6 * mm); if (l < d) { d = l; best = i } }); return [best, d] };
plug.onpointerdown = e => {
  if (e.button) return; e.preventDefault(); plug.setPointerCapture(e.pointerId); plug.classList.add('held');
  $('.hint').classList.add('gone'); from = null;
  const out = depth ? 6 * mm : 0; at = [at[0] - IN[0] * out, at[1] - IN[1] * out];
  held = [e.clientX - at[0], e.clientY - at[1]]; tried = false; wake();
};
plug.onpointermove = e => {
  if (!held) return;
  const b = W; at = [Math.max(-b * .1, Math.min(b * 1.05, e.clientX - held[0])), Math.max(-b * .05, Math.min(b * .75, e.clientY - held[1]))]; tried = true; wake();
};
const drop = () => { if (!held) return; held = null; plug.classList.remove('held'); depth = 0; go(tried ? near(at)[0] : goal) };
plug.onpointerup = plug.onpointercancel = drop;
$$('[name=socket]').forEach((e, i) => e.onchange = () => { $('.hint').classList.add('gone'); go(i) });
bench.onsubmit = e => e.preventDefault();
let tick = 0;
new IntersectionObserver(([e]) => {
  clearInterval(tick); since = performance.now();
  html.classList.toggle('far', !e.isIntersecting);
  if (e.isIntersecting) tick = setInterval(() => copied < TOTAL && !document.hidden ? progress() : since = performance.now(), 250);
}).observe($('.result'));

/* Films */
const FILMS = [
  ['map', 'Mapa', 'Map', 'Każdy port, każdy kabel, każde urządzenie', 'Every port, every cable, every device', 'Kabel jest tak gruby, jak szybkie jest urządzenie, a wypełniony tak, jak szybkie jest łącze. Pomarańczowy znaczy, że mogłoby działać szybciej. Blady kabel prowadzi do gniazda, do którego warto je przełożyć.', 'A cable is as thick as what the device can do and filled as far as the link really goes. Orange means it could be faster. A pale cable leads to the socket worth moving it to.'],
  ['speed', 'Test prędkości', 'Speed test', 'Wynik, który kończy się zdaniem', 'A result that ends in a sentence', 'Program mierzy odczyt i zapis, a potem mówi, co ogranicza nośnik: gniazdo, kabel czy on sam. Wykres pokazuje, kiedy dysk zwalnia, a obok widać ten sam dysk w innych portach.', 'The program measures reading and writing, then says what limits the drive: the socket, the cable or the drive itself. The chart shows when it slows down, next to the same drive in your other ports.'],
  ['health', 'Stan dysku', 'Disk condition', 'Ile życia zostało dyskowi', 'How much life the disk has left', 'Dysk prowadzi własny dziennik, SMART: godziny pracy, temperaturę, zapisane dane i uszkodzone sektory. USBscape czyta go także z dysków w obudowach USB, ocenia jednym zdaniem i niczego nie zmienia.', 'A disk keeps a record of its own, SMART: hours of work, temperature, data written and bad sectors. USBscape reads it even from disks in USB cases, sums it up in one sentence and changes nothing.'],
  ['gear', 'Mysz i klawiatura', 'Mouse and keyboard', 'Do 8000 raportów na sekundę', 'Up to 8000 reports a second', 'Sprawdź, czy mysz naprawdę wysyła tyle raportów, ile obiecuje pudełko, i czy klawiatura nie gubi klawiszy w grze. Są też testy dwukliku, czasu reakcji, mikrofonu i słuchawek.', 'See whether the mouse really sends as many reports as the box promises and whether the keyboard loses keys in a game. There are tests of double clicks, reaction time, microphones and headphones too.'],
  ['history', 'Historia', 'History', 'Co się rozłącza i kiedy', 'What drops out, and when', 'Każde wpięcie, rozłączenie i zmiana prędkości trafia do dziennika. Od razu widać dysk, który wypadł sześć razy w ciągu godziny, i wyniki testów sprzed tygodnia.', 'Every connect, disconnect and change of speed is written down. You see at once the drive that dropped out six times within an hour, and the results of last week’s tests.'],
  ['panel', 'Panel przy zegarze', 'Panel by the clock', 'Jedno kliknięcie od wszystkiego', 'One click away', 'Ikona przy zegarze otwiera małe okno z listą urządzeń i ostatnim testem. Gdy coś podłączy się za wolno, program sam da znać. Tu na pulpicie Xfce w Linuksie.', 'The icon by the clock opens a small window with your devices and the last test. When something connects too slowly, the program tells you. Here on an Xfce desktop in Linux.'],
  ['glass', 'Szkło i ciemny wygląd', 'Glass and dark look', 'Szkło, przez które naprawdę widać', 'Glass you can really see through', 'Pulpit prześwieca przez okno i załamuje się na krawędziach szyb. Sam ustalasz, ile go widać, aż do zupełnie pełnego tła. Na słabszym komputerze szkło samo się upraszcza.', 'The desktop shines through the window and bends at the edges of the panes. You decide how much of it shows, down to a solid background. On a weaker computer the glass gets simpler by itself.'],
];
const tabs = $('.tabs'), film = $('#film video'), play = $('#play');
let now = 0, wanted = !calm.matches, seen = false;
tabs.innerHTML = FILMS.map((f, i) => `<button type="button" role="tab" id="tab-${f[0]}" aria-controls="film" aria-selected="${!i}" tabindex="${i ? -1 : 0}"><span lang="pl">${f[1]}</span><span lang="en">${f[2]}</span></button>`).join('');
// Polish does not leave a one-letter word at the end of a line.
const tie = s => s.replace(/(^|\s)([aiouwz]) /gi, '$1$2\u00a0');
const roll = () => { if (wanted && seen) film.play().catch(() => { wanted = false; state() }); else film.pause(); state() };
const state = () => play.setAttribute('aria-pressed', wanted);
const show = i => {
  now = i; const f = FILMS[i];
  $$('button', tabs).forEach((b, n) => { b.setAttribute('aria-selected', n == i); b.tabIndex = n == i ? 0 : -1 });
  $('#film').setAttribute('aria-labelledby', 'tab-' + f[0]);
  film.poster = `media/${f[0]}-${html.lang}.webp`; film.src = `media/${f[0]}-${html.lang}.mp4`;
  $('#film figcaption').innerHTML = `<h3><span lang="pl">${tie(f[3])}</span><span lang="en">${f[4]}</span></h3><p><span lang="pl">${tie(f[5])}</span><span lang="en">${f[6]}</span></p>`;
  roll();
};
tabs.onclick = e => { const b = e.target.closest('button'); if (b) { show($$('button', tabs).indexOf(b)); b.scrollIntoView({ inline: 'nearest', block: 'nearest' }) } };
tabs.onkeydown = e => { const d = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (d) { e.preventDefault(); show((now + d + FILMS.length) % FILMS.length); const b = $$('button', tabs)[now]; b.focus(); b.scrollIntoView({ inline: 'nearest', block: 'nearest' }) } };
play.onclick = () => { wanted = !wanted; roll() };
new IntersectionObserver(([e]) => { seen = e.isIntersecting; roll() }, { threshold: .35 }).observe(film);
spoken.push(() => show(now));

/* Versions */
$('#all').onclick = e => {
  const open = e.currentTarget.getAttribute('aria-pressed') != 'true'; e.currentTarget.setAttribute('aria-pressed', open);
  $$('.list details').forEach(d => d.open = open);
  e.currentTarget.innerHTML = open ? '<span lang="pl">Zwiń wszystkie</span><span lang="en">Close all</span>' : '<span lang="pl">Rozwiń wszystkie</span><span lang="en">Open all</span>';
};
const jump = () => { const d = /^#v[\d-]+$/.test(location.hash) && $(location.hash); if (d) d.open = true };
addEventListener('hashchange', jump); jump();

words(); seek();
new ResizeObserver(measure).observe(bench);
document.fonts?.ready.then(lay);
arrive();
}
