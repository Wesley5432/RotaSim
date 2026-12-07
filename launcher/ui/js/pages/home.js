// Home: RotaSim's start page. The drive as it is chosen, large, over the map's picture, with
// one button to go and one to carry on the last one; the rest of the launcher a tile away; the
// graphics for the computer and RotaSim's own passengers at hand. The picture leans with the
// mouse, the road under it moves, and the arrow keys walk the tiles.

import { html, useState, useEffect, useRef } from '../../vendor/preact-htm.js';
import { useStore, set, toast } from '../store.js';
import { t, clockTime, longDate } from '../i18n.js';
import { Icon } from '../icons.js';
import { Button, Toggle, Segmented } from '../ui.js';
import { curMap, curBus, curLine, curTour, start, loadSituations, weatherName, noServerBus, transportRefusal, saveSettings } from '../data.js';
import { mapPicture } from './drive.js';
import { continueIsPrimary } from './drive-classic.js';
import { withoutMaker } from './bus-list.js';
import { openChangelog } from '../changelog.js';

/** The tiles: page, label, icon, what it is for. */
const TILES = [
  ['drive', 'Plan the trip', 'route', 'Map, bus, line, time and weather'],
  ['multiplayer', 'Servers', 'globe', 'Drive with others online or on your network'],
  ['depot', 'Depot', 'garage', 'Your fleet: numbers, paints and plates'],
  ['mods', 'Mods', 'puzzle', 'Maps and buses for OMSI 2, installed in one go'],
  ['settings', 'Settings', 'sliders', 'Graphics, sound, passengers and the interface'],
  ['controls', 'Controls', 'keyboard', 'Keys, wheels and game controllers'],
];

/** Light for old computers and the processor's graphics, balanced, and the most. */
const LOOKS = [['vanilla', 'Light'], ['vanilla_plus', 'Balanced'], ['enhanced', 'Enhanced']];

/** What this version brings, on the "What's new" card: icon, text. */
const NEWS = [
  ['bus', 'The map live behind the loading screen, with your bus'],
  ['users', "Wheelchair passengers and the bus's own lift"],
  ['sliders', 'Light graphics for old computers and integrated graphics'],
];

/** The library's numbers: maps, buses, and the lines of the chosen map (none while unknown). */
export function libraryCounts(s) {
  const n = (list) => (Array.isArray(list) ? list.length : null);
  return [
    ['globe', 'Maps', n(s.maps), 'drive'],
    ['bus', 'Buses', n(s.vehicles), 'depot'],
    ['route', 'Lines', n(s.lines?.list), 'drive'],
  ];
}

/** Good morning, afternoon or evening by the computer's clock. */
export function greeting(hour = new Date().getHours()) {
  return hour >= 5 && hour < 12 ? 'Good morning' : hour >= 12 && hour < 18 ? 'Good afternoon' : 'Good evening';
}

/** Keys that walk a grid of `cols` columns: the index of the tile to go to, or none. */
export function tileStep(key, at, count, cols) {
  const to = { ArrowRight: at + 1, ArrowLeft: at - 1, ArrowDown: at + cols, ArrowUp: at - cols, Home: 0, End: count - 1 }[key];
  return to === undefined ? null : Math.max(0, Math.min(count - 1, to));
}

function Hero() {
  const s = useStore();
  const c = s.choice;
  const m = curMap();
  const v = curBus();
  const line = curLine();
  const tour = curTour();
  const box = useRef();
  const [busy, setBusy] = useState(false);
  const [armed, setArmed] = useState(0);
  // the map's picture, once it is known to load (a map without one gets the art instead)
  const [shown, setShown] = useState('');
  const wanted = c?.map ? mapPicture(c.map) : '';
  useEffect(() => {
    if (!wanted) return setShown('');
    let live = true;
    const img = new Image();
    img.onload = () => live && setShown(wanted);
    img.onerror = () => live && setShown('');
    img.src = wanted;
    return () => {
      live = false;
    };
  }, [wanted]);
  useEffect(() => {
    loadSituations();
  }, [c?.map]);
  useEffect(() => {
    if (!armed) return;
    const id = setTimeout(() => setArmed(0), 6000);
    return () => clearTimeout(id);
  }, [armed]);
  // the picture leans a little after the mouse (CSS variables: no redraw)
  const lean = (e) => {
    const r = box.current?.getBoundingClientRect();
    if (!r) return;
    box.current.style.setProperty('--lx', ((e.clientX - r.left) / r.width - 0.5).toFixed(3));
    box.current.style.setProperty('--ly', ((e.clientY - r.top) / r.height - 0.5).toFixed(3));
  };
  const rest = () => {
    box.current?.style.setProperty('--lx', '0');
    box.current?.style.setProperty('--ly', '0');
  };
  if (!c) return null;
  const joined = c.lan_mode === 'join';
  const refusal = transportRefusal(m, v);
  const ready = m && v && (c.free || (line && tour)) && !noServerBus() && !refusal && !joined;
  const last = !joined && continueIsPrimary(s.situations) ? s.situations.find((x) => x.name === 'Last situation') : null;
  const running = s.poll.instances?.length || 0;
  const go = async (extra) => {
    if (running > 0 && !armed) {
      setArmed(Date.now());
      toast(t('A game is running already (its window may be behind this one - see Running games). Click again to start another one anyway.'), 'error');
      return;
    }
    setArmed(0);
    setBusy(true);
    try {
      await start(extra);
    } finally {
      setBusy(false);
    }
  };
  const picture = shown;
  const where = m ? m.friendly || m.name : t('No map chosen');
  const service = c.free ? t('Free drive') : [line && `${t('Line')} ${line.name}`, tour && `${t('Tour')} ${tour.number}`].filter(Boolean).join(' · ');
  const chips = [
    v && ['bus', withoutMaker(v.name, v.manufacturer)],
    service && ['route', service],
    ['clock', `${clockTime(c.time, s.settings?.time_format)} · ${longDate(c.date)}`],
    ['cloud', weatherName(c.weather, s.weather)],
  ].filter(Boolean);
  const name = s.config?.profile || '';
  return html`<section class="home-hero" ref=${box} onPointerMove=${lean} onPointerLeave=${rest}>
    <div class="home-hero-picture" style=${picture ? `background-image:url("${picture}")` : ''}></div>
    <div class="home-hero-shade"></div>
    ${!picture && html`<div class="home-hero-art" aria-hidden="true"><${Icon} name="bus" size=${300} /></div>`}
    <div class="home-hero-body">
      <div class="home-hello">${t(greeting())}${name ? `, ${name}` : ''}</div>
      <h1 class="home-title">${where}</h1>
      <div class="home-chips">${chips.map(([icon, text]) => html`<span class="home-chip" title=${text}><${Icon} name=${icon} size=${15} /><span class="ellipsis">${text}</span></span>`)}</div>
      ${refusal && html`<div class="home-warn"><${Icon} name="alert" size=${15} />${refusal}</div>`}
      <div class="home-actions">
        ${joined
          ? html`<${Button} kind="primary" big icon="globe" onClick=${() => set({ page: 'drive' })}>${t('Join and drive')}</${Button}>`
          : html`<${Button} kind=${last ? '' : 'primary'} big icon="play" disabled=${!ready || busy} onClick=${() => go()}>${busy ? t('Starting…') : running > 0 && armed ? t('Start another game') : t('Drive now')}</${Button}>`}
        ${last && html`<${Button} kind="primary" big icon="history" disabled=${busy} onClick=${() => go({ situation: last.file })}>${t('Continue')}</${Button}>`}
        <${Button} big kind="glass" icon="route" onClick=${() => set({ page: 'drive' })}>${t('Plan the trip')}</${Button}>
      </div>
    </div>
    <div class="home-road" aria-hidden="true"><span class="home-road-bus"><${Icon} name="bus" size=${18} /></span></div>
  </section>`;
}

function Tiles() {
  const s = useStore();
  const grid = useRef();
  const running = s.poll.instances?.length || 0;
  const walk = (e) => {
    const tiles = [...(grid.current?.querySelectorAll('.home-tile') || [])];
    const at = tiles.indexOf(document.activeElement);
    if (at < 0) return;
    const cols = getComputedStyle(grid.current).gridTemplateColumns.split(' ').length || 1;
    const to = tileStep(e.key, at, tiles.length, cols);
    if (to === null) return;
    e.preventDefault();
    tiles[to].focus();
  };
  return html`<div class="home-tiles" ref=${grid} onKeyDown=${walk} role="group" aria-label=${t('Shortcuts')}>
    ${TILES.map(([page, label, icon, about]) => html`<button class="home-tile" onClick=${() => set({ page })}>
      <span class="home-tile-icon"><${Icon} name=${icon} size=${22} /></span>
      <span class="home-tile-text"><b>${t(label)}</b><span>${t(about)}</span></span>
      <span class="home-tile-go"><${Icon} name="right" size=${18} /></span>
    </button>`)}
    ${running > 0 && html`<button class="home-tile live" onClick=${() => set({ page: 'games' })}>
      <span class="home-tile-icon"><${Icon} name="gamepad" size=${22} /></span>
      <span class="home-tile-text"><b>${t('Running games')}</b><span>${t('{n} game(s) running', { n: running })}</span></span>
      <span class="home-tile-go"><${Icon} name="right" size=${18} /></span>
    </button>`}
  </div>`;
}

function Library() {
  const s = useStore();
  const counts = libraryCounts(s);
  if (counts.every(([, , n]) => n === null)) return null;
  return html`<section class="home-library" aria-label=${t('Your library')}>
    ${counts.map(([icon, label, n, page]) => html`<button class="home-stat" onClick=${() => set({ page })}>
      <span class="home-stat-icon"><${Icon} name=${icon} size=${20} /></span>
      <span class="home-stat-text"><b>${n ?? '–'}</b><span>${t(label)}</span></span>
    </button>`)}
  </section>`;
}

function News() {
  const s = useStore();
  const version = s.boot?.version || '';
  return html`<div class="home-card home-news">
    <div class="home-card-head"><${Icon} name="star" size=${18} /><b>${t("What's new in RotaSim {version}", { version })}</b></div>
    <ul>${NEWS.map(([icon, text]) => html`<li><${Icon} name=${icon} size=${15} /><span>${t(text)}</span></li>`)}</ul>
    <a class="home-link" onClick=${openChangelog}>${t('All changes')}<${Icon} name="right" size=${14} /></a>
  </div>`;
}

function Quick() {
  const s = useStore();
  const st = s.settings;
  if (!st) return null;
  const share = Number(st.pax_wheelchair_percent ?? 3);
  const put = (patch) => saveSettings(patch).catch((e) => toast(t(e.message), 'error'));
  return html`<section class="home-quick">
    <${News} />
    <div class="home-card">
      <div class="home-card-head"><${Icon} name="sliders" size=${18} /><b>${t('Graphics for this computer')}</b></div>
      <p>${t('Light runs on old computers and the processor\'s own graphics; Enhanced wants a graphics card.')}</p>
      <${Segmented} full value=${st.graphics || 'vanilla_plus'} options=${LOOKS} onChange=${(graphics) => put({ graphics })} />
      <a class="home-link" onClick=${() => set({ page: 'settings' })}>${t('More graphics settings')}<${Icon} name="right" size=${14} /></a>
    </div>
    <div class="home-card">
      <div class="home-card-head"><${Icon} name="users" size=${18} /><b>${t('Accessible buses')}</b><span class="home-badge">${t('New')}</span></div>
      <${Toggle} checked=${share > 0} label="Wheelchair passengers" help=${share > 0 ? t('{n} % of the adults at the stops', { n: share }) : t('None, as in OMSI 2')} onChange=${(on) => put({ pax_wheelchair_percent: on ? 3 : 0 })} />
      <${Toggle} checked=${st.pax_wheelchair_lift !== false} label="Wheelchair lift" help=${t('Alt+L on the bus you drive, or its button on a phone')} onChange=${(on) => put({ pax_wheelchair_lift: on })} />
    </div>
  </section>`;
}

export function HomePage() {
  const s = useStore();
  // Enter starts from anywhere on the page but a field or a button of its own
  useEffect(() => {
    const key = (e) => {
      if (e.key !== 'Enter' || e.defaultPrevented || e.target.closest?.('button, input, select, textarea, a, [role="button"]')) return;
      document.querySelector('.home-actions .btn.primary:not(:disabled)')?.click();
    };
    addEventListener('keydown', key);
    return () => removeEventListener('keydown', key);
  }, []);
  if (!s.choice) return null;
  return html`<div class="home">
    <${Hero} />
    <div class="home-lower">
      <div class="home-main">
        <${Library} />
        <${Tiles} />
      </div>
      <${Quick} />
    </div>
  </div>`;
}
