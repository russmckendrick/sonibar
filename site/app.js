// A working model of the Sonibar popover, for the landing page.
//
// It mirrors the app's views (src/ui) over a made-up household: the same one
// the app's own snapshot tests draw. Nothing here talks to a speaker.

(() => {
'use strict';

const popover = document.querySelector('.popover');
const view = document.getElementById('view');
const settings = document.getElementById('page-settings');
const networkPreview = document.getElementById('preview-network');
const onNetwork = () => ui.page === 'network' || ui.page === 'speaker';

// ---- the household ----

// Rooms, as the room list sees them: one entry per room, however many
// speakers are bonded into it.
const SPEAKERS = [
  { id: 'bath', name: 'Bathroom',      model: 'Sonos One',     volume: 26 },
  { id: 'bed',  name: 'Bedroom',       model: 'Sonos Era 100', volume: 18 },
  { id: 'din',  name: 'Dining Room',   model: 'Sonos Play:5',  volume: 38 },
  { id: 'kit',  name: 'Kitchen',       model: 'Sonos Play:1',  volume: 30 },
  { id: 'lr',   name: 'Living Room',   model: 'Sonos Arc',     volume: 34 },
  { id: 'off',  name: 'Office',        model: 'Sonos Move',    volume: 22 },
  { id: 'rec',  name: 'Record Player', model: 'Sonos Port',    volume: 40 },
];

// Every speaker on the network, including those bonded into a room.
const NODES = [
  { id: 'lr',      room: 'Living Room',   model: 'Sonos Arc',     ip: '192.168.1.26', wired: true,  mhz: 2437 },
  { id: 'lr-sub',  room: 'Living Room',   model: 'Sonos Sub',     ip: '192.168.1.27', mhz: 5200, bondedTo: 'lr', role: 'sub' },
  { id: 'lr-sl',   room: 'Living Room',   model: 'Sonos One',     ip: '192.168.1.30', mhz: 5200, bondedTo: 'lr', role: 'surroundLeft' },
  { id: 'lr-sr',   room: 'Living Room',   model: 'Sonos One',     ip: '192.168.1.31', mhz: 5200, bondedTo: 'lr', role: 'surroundRight' },
  { id: 'bath',    room: 'Bathroom',      model: 'Sonos One',     ip: '192.168.1.21', mhz: 2437 },
  { id: 'bed',     room: 'Bedroom',       model: 'Sonos Era 100', ip: '192.168.1.22', mhz: 2437 },
  { id: 'din',     room: 'Dining Room',   model: 'Sonos Play:5',  ip: '192.168.1.23', wired: true, mhz: 2437, role: 'left' },
  { id: 'din-r',   room: 'Dining Room',   model: 'Sonos Play:5',  ip: '192.168.1.24', mhz: 2437, bondedTo: 'din', role: 'right' },
  { id: 'din-sub', room: 'Dining Room',   model: 'Sonos Sub',     missing: true, bondedTo: 'din', role: 'sub' },
  { id: 'kit',     room: 'Kitchen',       model: 'Sonos Play:1',  ip: '192.168.1.28', mhz: 2437, role: 'left' },
  { id: 'kit-r',   room: 'Kitchen',       model: 'Sonos Play:1',  ip: '192.168.1.29', mhz: 2437, bondedTo: 'kit', role: 'right' },
  { id: 'off',     room: 'Office',        model: 'Sonos Move',    ip: '192.168.1.32', mhz: 2412, battery: { percent: 80, charging: false } },
  { id: 'rec',     room: 'Record Player', model: 'Sonos Port',    ip: '192.168.1.25', wired: true, mhz: 2437 },
];

const ROLES = {
  left:          { name: 'Left',           order: 0 },
  right:         { name: 'Right',          order: 1 },
  sub:           { name: 'Subwoofer',      order: 2 },
  surroundLeft:  { name: 'Left surround',  order: 3 },
  surroundRight: { name: 'Right surround', order: 4 },
};

const PLAYLISTS = ['Saturday', 'Kitchen Disco', 'Slow Sunday'];

// Shortcuts pinned to the bottom of the player, as the app's pins: each
// plays one of the playlists in the room on the player.
const PINS = PLAYLISTS;

// What each kind of speaker reports about itself when asked.
const HARDWARE = {
  'Sonos Arc':     { number: 'S19', series: 'A101', memory: 1024, airplay: true,  microphone: true },
  'Sonos Sub':     { number: 'Sub', series: 'A200', memory: 256 },
  'Sonos One':     { number: 'S18', series: 'A201', memory: 1024, airplay: true,  microphone: false },
  'Sonos Era 100': { number: 'S39', series: 'A101', memory: 2048, airplay: true,  microphone: true },
  'Sonos Play:5':  { number: 'S6',  series: 'P100', memory: 256,  airplay: true },
  'Sonos Play:1':  { number: 'S1',  series: 'A101', memory: 128,  airplay: false },
  'Sonos Move':    { number: 'S17', series: 'A101', memory: 1024, airplay: true,  microphone: false },
  'Sonos Port':    { number: 'S23', series: 'A101', memory: 512,  airplay: true },
};

// Rooms playing together. The first member is the room the rest follow.
let groups = [
  { id: 'din',  members: ['din', 'kit'], playing: true, muted: false,
    now: { title: 'Record Player', subtitle: 'Line-in', lineIn: true } },
  { id: 'lr', members: ['lr'], playing: true, muted: false, now: { title: 'TV', tv: true } },
  ...['bath', 'bed', 'off', 'rec'].map(id => ({ id, members: [id], playing: false, muted: false, now: null })),
];

const styles = {
  modern: ['Modern', ''], afterglow: ['Afterglow', 'afterglow.svg'],
  'tape-deck': ['Tape Deck', 'cassette.svg'], 'skin-98': ['Skin ’98', ''],
  synthwave: ['Synthwave', 'synthwave.svg'], 'blue-hour': ['Blue Hour', 'dusk.svg'],
  aurora: ['Aurora', 'aurora.svg'],
};
let style = 'modern';
try {
  // Classic, the style Modern replaced, opens as Modern, as in the app.
  const saved = localStorage.getItem('sonibar-style');
  const slug = saved === 'classic' ? 'modern' : saved;
  if (Object.hasOwn(styles, slug)) style = slug;
} catch {}
const ui = {
  focused: null,
  page: 'rooms',
  membersOpen: new Set(), // groups opened up to show the speakers in them
  editing: null,
  busy: new Set(),       // speakers part-way through joining or leaving a group
  target: null,          // the room media will play in
  networkView: 'orbit',
  orbit: null,
  channel: null,
  inspecting: new Set(),
  selected: null,
  asked: new Set(),      // speakers that have answered with their details
  wholeRoom: false,      // whether the speaker page shows every speaker in a room
  searching: false,
  queueRoom: null,       // the room whose queue is open
  soundSpeaker: null,    // the speaker whose sound settings are open
  filter: '',            // what has been typed to narrow the media lists
};

let albums = [];
let favourites = null;

// ---- small helpers ----

const esc = text => String(text).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const icon = name => `<i class="i" style="--i:url(icons/${name}.svg)"></i>`;
const speaker = id => SPEAKERS.find(s => s.id === id);
const group = id => groups.find(g => g.id === id);
const groupOf = id => groups.find(g => g.members.includes(id));
const random = list => list[Math.floor(Math.random() * list.length)];
const seconds = () => performance.now() / 1000;

const SPEAKER_ICONS = [
  ['sub', 'sub'], ['era 100', 'era-100'], ['arc', 'arc'], ['move', 'move'],
  ['play:5', 'five'], ['five', 'five'], ['play:1', 'one'], ['one', 'one'], ['port', 'port'],
];
function speakerIcon(model) {
  const lower = model.toLowerCase();
  const match = SPEAKER_ICONS.find(([name]) => lower.includes(name));
  return match ? `<i class="i" style="--i:url(speakers/${match[1]}.svg)"></i>` : icon('speaker-hifi');
}

const hasLineIn = model => ['port', 'connect', 'play:5', 'five', 'amp', 'era 100', 'era 300']
  .some(name => model.toLowerCase().includes(name));

const displayName = g => g.members.length === 1
  ? speaker(g.members[0]).name
  : `${speaker(g.members[0]).name} + ${g.members.length - 1}`;

function subtitle(g) {
  const playing = g.now && (g.now.subtitle ? `${g.now.title} · ${g.now.subtitle}` : g.now.title);
  const grouped = g.members.length > 1 && 'with ' + g.members.slice(1).map(id => speaker(id).name).join(', ');
  return [playing, grouped].filter(Boolean).join(' · ') || null;
}

const volumeOf = g => Math.round(g.members.reduce((sum, id) => sum + speaker(id).volume, 0) / g.members.length);

// Whatever is playing first, then by name.
function sortedGroups() {
  return [...groups].sort((a, b) =>
    (b.playing - a.playing) || speaker(a.members[0]).name.localeCompare(speaker(b.members[0]).name));
}

const isFull = g => g.playing || ui.editing === g.id;

function albumNow() {
  const length = 150 + Math.floor(Math.random() * 150);
  if (!albums.length) return { title: 'Song', subtitle: 'Artist', length };
  const album = random(albums);
  return { title: album.t, subtitle: album.a, art: 'https://assets.russ.fm' + album.i, length };
}

// ---- queues and the place in a track ----

// Fills a room's queue and starts at the top of it.
function startQueue(g, first) {
  g.queue = [first || albumNow(), ...Array.from({ length: 4 }, albumNow)];
  playTrack(g, 0);
}

function playTrack(g, index) {
  g.track = index;
  g.now = g.queue[index];
  g.elapsed = 0;
  g.since = seconds();
}

// A room playing from its queue moves on: to the next track, or as shuffle
// and repeat say.
function advance(g, step = 1) {
  if (!g.queue || !g.queue.length) return startQueue(g);
  if (g.repeat === 'one' && step === 1) return playTrack(g, g.track);
  const count = g.queue.length;
  const next = g.shuffle && count > 1
    ? (g.track + 1 + Math.floor(Math.random() * (count - 1))) % count
    : (g.track + step + count) % count;
  playTrack(g, next);
}

// Seconds into the current track: what was last known, plus the time since
// if the room is playing.
function elapsed(g) {
  if (!g.now || !g.now.length) return 0;
  const running = g.playing ? seconds() - g.since : 0;
  return Math.min(g.now.length, (g.elapsed || 0) + running);
}

const clockTime = total => `${Math.floor(total / 60)}:${String(Math.floor(total % 60)).padStart(2, '0')}`;

// ---- sound settings, per speaker ----

const isHomeTheatre = model => ['arc', 'beam', 'ray', 'playbar', 'playbase', 'amp']
  .some(name => model.toLowerCase().includes(name));

function soundOf(id) {
  const s = speaker(id);
  if (!s.sound) {
    const theatre = isHomeTheatre(s.model);
    const sub = NODES.some(n => n.bondedTo === id && n.role === 'sub' && !n.missing);
    s.sound = {
      bass: 2, treble: -1, loudness: true, crossfade: false, sleep: 0, limit: 100,
      night: theatre ? false : null, speech: theatre ? true : null, sub: sub ? 3 : null,
    };
  }
  return s.sound;
}

// The loudest a room may be set: that of its most limited speaker.
const limitOf = g => Math.min(...g.members.map(id => soundOf(id).limit));

// ---- network wording, as src/network.rs ----

function band(node) {
  const f = node.mhz;
  if (!f) return null;
  if (f >= 2412 && f <= 2472) return `2.4 GHz · channel ${(f - 2407) / 5}`;
  if (f === 2484) return '2.4 GHz · channel 14';
  if (f >= 5000 && f <= 5895) return `5 GHz · channel ${(f - 5000) / 5}`;
  if (f >= 5955 && f <= 7115) return `6 GHz · channel ${(f - 5950) / 5}`;
  return null;
}
const connection = node => node.wired ? 'Ethernet' : 'Wireless';
function link(node) {
  if (node.missing) return 'Not on the network';
  return (!node.wired && band(node)) || connection(node);
}
const shortLink = node => link(node).replace('channel', 'ch');
const shortModel = node => node.model.replace(/^Sonos /, '');

function sortedNodes() {
  const key = node => {
    const owner = NODES.find(n => n.id === (node.bondedTo || node.id));
    return [owner.room.toLowerCase(), owner.id, node.bondedTo ? 1 : 0, node.role ? ROLES[node.role].order : -1, node.id];
  };
  return [...NODES].sort((a, b) => {
    const [x, y] = [key(a), key(b)];
    for (let i = 0; i < x.length; i++) if (x[i] !== y[i]) return x[i] < y[i] ? -1 : 1;
    return 0;
  });
}

function facts(node) {
  const hardware = HARDWARE[node.model] || {};
  const index = NODES.indexOf(node);
  const mac = `48:A6:B8:2C:${(0x40 + index * 7).toString(16).toUpperCase()}:${(0x1E + index * 11).toString(16).toUpperCase()}`;
  const answered = ui.asked.has(node.id) && !node.missing;
  const yesNo = value => value ? 'Yes' : 'No';

  const network = [];
  if (node.missing) network.push(['Status', 'Listed in this room, but not on the network']);
  else network.push(['Connection', connection(node)]);
  if (band(node)) network.push(['Radio', band(node)]);
  if (node.ip) network.push(['IP address', node.ip]);
  if (answered) network.push(['MAC address', mac]);

  const about = [];
  if (node.role) about.push(['Role', ROLES[node.role].name]);
  if (node.battery) about.push(['Battery', node.battery.percent + '%' + (node.battery.charging ? ' · charging' : '')]);
  if (answered) {
    about.push(['Model number', hardware.number], ['Series', hardware.series],
      ['Serial number', mac.replace(/:/g, '-') + ':' + (index % 9 + 1)], ['Hardware', '1.36.1.10-2.2'],
      ['Memory', hardware.memory + ' MB']);
  }

  const software = [];
  if (answered) software.push(['Sonos version', '16.3']);
  if (!node.missing) software.push(['Software build', '86.11-82170'], ['System', 'S2']);

  const features = [];
  if (!node.missing && 'airplay' in hardware) features.push(['AirPlay', yesNo(hardware.airplay)]);
  if (!node.missing && 'microphone' in hardware) features.push(['Microphone on', yesNo(hardware.microphone)]);

  return [['Network', network], ['Speaker', about], ['Software', software], ['Features', features]]
    .filter(([, list]) => list.length);
}

// ---- the map's layout and Mermaid text, as src/diagram.rs ----

function networkRooms() {
  const nodes = sortedNodes();
  return nodes.filter(n => !n.bondedTo).map(node => {
    const bonded = nodes.filter(n => n.bondedTo === node.id);
    const theatre = bonded.some(n => n.role === 'surroundLeft' || n.role === 'surroundRight');
    bonded.sort((a, b) => Number(a.role === 'sub') - Number(b.role === 'sub'));
    const parts = bonded.length ? [node, ...bonded].map(n => ({
      ...n, title: n.role ? ROLES[n.role].name : theatre ? 'Soundbar' : 'Main speaker',
    })) : [];
    return {...node, parts, group: groupOf(node.id)};
  });
}

function mermaid() {
  const nodes = sortedNodes();
  const indexOf = id => nodes.findIndex(n => n.id === id);
  const label = node => {
    const name = node.bondedTo ? ROLES[node.role].name : node.room;
    let model = node.missing ? 'Not on the network' : node.model;
    if (!node.bondedTo && node.role) model += ' · ' + ROLES[node.role].name;
    return `${name}<br/>${model}`;
  };

  let out = 'flowchart LR\n    net(("Network"))\n';
  nodes.forEach((node, index) => {
    if (node.bondedTo) return;
    const bonded = nodes.filter(n => n.bondedTo === node.id);
    if (!bonded.length) {
      out += `    n${index}["${label(node)}"]\n`;
    } else {
      out += `    subgraph g${index}["${node.room}"]\n`;
      for (const member of [node, ...bonded]) out += `        n${indexOf(member.id)}["${label(member)}"]\n`;
      out += '    end\n';
    }
  });
  nodes.forEach((node, index) => {
    const from = node.bondedTo ? 'n' + indexOf(node.bondedTo) : 'net';
    out += `    ${from} ${node.wired ? '==>' : '-.->'}|"${link(node)}"| n${index}\n`;
  });
  for (const g of groups.filter(g => g.members.length > 1)) {
    const [first, ...rest] = g.members.map(indexOf).sort((a, b) => a - b);
    for (const member of rest) out += `    n${first} <-->|"plays with"| n${member}\n`;
  }
  return out;
}

// ---- views ----

function header() {
  if (ui.page === 'rooms') {
    const playing = groups.filter(g => g.playing).length;
    const rooms = groups.length === 1 ? '1 room' : `${groups.length} rooms`;
    return `<div class="head">
      <span class="tile">${icon('sonibar')}</span>
      <div class="titles"><div class="name">Sonibar</div><div class="status">${ui.searching ? 'Searching…' : playing ? `${rooms} · ${playing} playing` : rooms}</div></div>
      <button class="ib" aria-label="Search for speakers" title="Search for speakers" data-act="search">${icon('arrow-clockwise')}</button>
      <button class="ib" aria-label="Media" title="Media" data-act="page" data-id="media">${icon('playlist')}</button>
      <button class="ib" aria-label="Network" title="Network" data-act="page" data-id="network">${icon('wifi-high')}</button>
      <button class="ib" aria-label="Settings" title="Settings" data-act="page" data-id="settings">${icon('gear-six')}</button>
    </div>`;
  }
  const title = {
    media: 'Media', network: 'Network',
    speaker: ui.wholeRoom ? esc(NODES.find(n => n.id === ui.selected).room) : 'Speaker',
    queue: 'Queue · ' + esc(ui.queueRoom && groupOf(ui.queueRoom) ? speaker(ui.queueRoom).name : ''),
    sound: 'Sound · ' + esc(ui.soundSpeaker ? speaker(ui.soundSpeaker).name : ''),
  }[ui.page];
  const parent = ui.page === 'speaker' ? 'network' : 'rooms';
  const queued = ui.page === 'queue' && group(ui.queueRoom) && (group(ui.queueRoom).queue || []).length;
  return `<div class="head">
    <button class="ib back" aria-label="Back" title="Back" data-act="page" data-id="${parent}">${icon('caret-left')}</button>
    <div class="titles"><div class="name">${title}</div></div>
    ${ui.page === 'network' ? `<button class="ib" aria-label="Copy as Mermaid" title="Copy as Mermaid" data-act="copy">${icon('copy')}</button><button class="ib" aria-label="Search for speakers again" title="Search for speakers again" data-act="search">${icon('arrow-clockwise')}</button>` : ''}
    ${queued ? `<button class="ib" aria-label="Clear the queue" title="Clear the queue" data-act="qclear">${icon('trash')}</button>` : ''}
  </div>`;
}

function artwork(g) {
  if (g.now && g.now.lineIn) {
    // The label keeps turning from where it was, however often this is redrawn.
    return `<div class="record">${icon('record-sheen').replace('class="i"', 'class="i sheen"')}<i class="i label" style="--i:url(icons/record-label.svg);animation-delay:-${(seconds() % 1.8).toFixed(2)}s"></i></div>`;
  }
  if (g.now && g.now.tv) return television();
  if (g.now && g.now.art) return `<img class="art" src="${esc(g.now.art)}" alt="">`;
  if (g.playing) return `<div class="art note">${icon('music-notes')}</div>`;
  return `<div class="art idle">${speakerIcon(speaker(g.members[0]).model)}</div>`;
}

// A television set, its screen alive with static while the room plays.
const television = () => '<div class="tv"><div class="set"><div class="screen"></div></div><div class="stand"></div></div>';

// The place in the current track, with shuffle and repeat either side.
// Nothing for line-in or television, which have no length.
function progress(g) {
  if (!g.now || !g.now.length) return '';
  const at = Math.floor(elapsed(g));
  const repeat = g.repeat || 'off';
  return `<div class="line tight prog">
    <button class="ib${g.shuffle ? ' lit' : ' faint'}" style="--d:24px" aria-label="${g.shuffle ? 'Shuffle is on' : 'Shuffle'}" title="${g.shuffle ? 'Shuffle is on' : 'Shuffle'}" data-act="shuffle" data-id="${g.id}">${icon('shuffle')}</button>
    <span class="time end">${clockTime(at)}</span>
    <input type="range" min="0" max="${g.now.length}" value="${at}" style="--v:${(at / g.now.length * 100).toFixed(1)}%" aria-label="Place in the track" data-seek="${g.id}">
    <span class="time">${clockTime(g.now.length)}</span>
    <button class="ib${repeat !== 'off' ? ' lit' : ' faint'}" style="--d:24px" aria-label="Repeat" title="${{ off: 'Repeat', all: 'Repeating the queue', one: 'Repeating this track' }[repeat]}" data-act="repeat" data-id="${g.id}">${icon(repeat === 'one' ? 'repeat-once' : 'repeat')}</button>
  </div>`;
}

function editor(g) {
  const head = speaker(g.members[0]);
  const rows = SPEAKERS.filter(s => s.id !== g.id).map(s => {
    const member = g.members.includes(s.id);
    const tick = ui.busy.has(s.id) ? '<span class="tick busy"><span class="spin"></span></span>'
      : `<span class="tick">${member ? icon('check') : ''}</span>`;
    return `<button class="member" role="checkbox" aria-checked="${member}" data-act="member" data-id="${s.id}" data-room="${g.id}">${tick}${esc(s.name)}</button>`;
  }).join('');
  return `<div class="editor"><div class="cap">Play ${esc(head.name)} together with</div>${rows}</div>`;
}

function display(g, name) {
  const now = g.now;
  const grouped = g.members.length > 1;
  const room = grouped ? `<button class="group-name" data-act="open" data-id="${g.id}">${name} ${icon('caret-down')}</button>` : name;
  const track = now ? `<div class="n">${esc(now.title)}</div>${now.subtitle ? `<div class="s">${esc(now.subtitle)}</div>` : ''}`
    : `<button class="n" data-act="chooseMusic" data-id="${g.id}">Choose music ›</button>`;
  return `<div class="room"><div class="current">${g.playing ? bars(4) : ''}${room}</div>${track}</div>`;
}

function bars(n) {
  return `<span class="levels" aria-hidden="true">${Array.from({length:n}, (_, i) => `<b style="animation-delay:-${i * .23}s;animation-duration:${.33 + i%4*.11}s"></b>`).join('')}</span>`;
}

// Behind the header and the room on the player in Modern, as the app's
// modern_backdrop: the cover under a scrim of the theme's background, and
// two washes of the accent that drift slowly while the room plays.
function flow(g) {
  const cover = g.now?.art ? `<img src="${esc(g.now.art)}" alt=""><i class="scrim"></i>` : '';
  const drift = g.playing ? ` style="animation-delay:-${(seconds() % 18).toFixed(2)}s"` : '';
  return `${cover}<div class="flow${cover ? ' over-art' : ''}"${drift}><i></i><i></i></div>`;
}

function scene(g) {
  const cover = g.now?.art ? `<img src="${esc(g.now.art)}" alt="">` : '';
  const effects = {
    modern: flow(g),
    'tape-deck': '<i class="reel"></i><i class="reel"></i>',
    afterglow: cover || '<span class="birds">﹀ ﹀<br> ﹀</span><i class="shooting"></i>',
    'skin-98': bars(24),
    'blue-hour': '<div class="night"></div>',
    aurora: '<div class="ribbons"></div>',
    synthwave: '<div class="gridlines"></div>',
  };
  return `<div class="scene" aria-hidden="true">${effects[style]}</div>`;
}

// The room on the player, under the header. Modern puts its artwork beside
// what is playing; the other styles have scenery of their own.
function card(g) {
  const name = esc(displayName(g));
  const open = g.members.length > 1 && ui.membersOpen.has(g.id);
  const volume = volumeOf(g);
  const linked = ui.editing === g.id || g.members.length > 1;
  const position = g.now?.length ? elapsed(g) / g.now.length : .65;
  return `<div class="panel card${g.playing ? ' playing' : ''} featured" style="--played:${position}">
    ${header() + scene(g)}
    <div class="line primary-line">
      ${style === 'modern' ? artwork(g) : ''}${display(g, name)}
      <div class="transport">
        <button class="ib" style="--d:28px" aria-label="Previous" title="Previous" data-act="skip" data-id="${g.id}">${icon('skip-back')}</button>
        <button class="ib toggle" aria-label="${g.playing ? 'Pause' : 'Play'}" title="${g.playing ? 'Pause' : 'Play'}" data-act="toggle" data-id="${g.id}"><i class="i"></i></button>
        <button class="ib" style="--d:28px" aria-label="Next" title="Next" data-act="skip" data-id="${g.id}">${icon('skip-forward')}</button>
      </div>
    </div>
    ${progress(g)}
    <div class="line tight snug">
      <button class="ib${g.muted ? ' dim' : ''}" style="--d:28px" aria-label="${g.muted ? 'Unmute' : 'Mute'}" title="${g.muted ? 'Unmute' : 'Mute'}" data-act="mute" data-id="${g.id}">${icon(g.muted ? 'speaker-slash' : 'speaker-high')}</button>
      <input type="range" min="0" max="100" value="${volume}" style="--v:${volume}%" class="group${g.muted ? ' quiet' : ''}" aria-label="${name} volume" data-id="${g.id}">
      <span class="vol">${volume}</span>
      <button class="ib dim" style="--d:28px" aria-label="Queue" title="Queue" data-act="queue" data-id="${g.id}">${icon('queue')}</button>
      <button class="ib dim" style="--d:28px" aria-label="Sound" title="Sound" data-act="sound" data-id="${g.id}">${icon('sliders-horizontal')}</button>
      <button class="ib ${linked ? 'grouped' : 'dim'}" style="--d:28px" aria-label="Group rooms" title="Group rooms" data-act="edit" data-id="${g.id}">${icon('link-simple')}</button>
    </div>
    ${open ? members(g) : ''}
    ${ui.editing === g.id ? editor(g) : ''}
  </div>`;
}

// The speakers in a group, each with a volume of its own. The slider above
// sets the whole group's volume and moves these with it; these set one
// speaker's without touching the others.
function members(g) {
  const rows = g.members.map(id => {
    const s = speaker(id);
    const quiet = s.muted || g.muted;
    // The room the group is built around cannot leave it; the space is kept
    // so the sliders line up.
    const leave = id === g.id ? '' : ui.busy.has(id) ? '<span class="spin"></span>'
      : `<button class="ib dim" style="--d:24px" aria-label="Remove ${esc(s.name)} from the group" title="Remove ${esc(s.name)} from the group" data-act="unlink" data-id="${id}">${icon('link-simple-break')}</button>`;
    return `<div class="mrow">
      ${speakerIcon(s.model)}<span class="mn">${esc(s.name)}</span>
      <button class="ib${s.muted ? ' faint' : ''}" style="--d:24px" aria-label="${s.muted ? 'Unmute' : 'Mute'} ${esc(s.name)}" title="${s.muted ? 'Unmute' : 'Mute'} ${esc(s.name)}" data-act="smute" data-id="${id}">${icon(s.muted ? 'speaker-slash' : 'speaker-high')}</button>
      <input type="range" min="0" max="100" value="${s.volume}" style="--v:${s.volume}%" class="${quiet ? 'quiet' : ''}" aria-label="${esc(s.name)} volume" data-speaker="${id}">
      <span class="vol">${s.volume}</span><span class="slot">${leave}</span>
    </div>`;
  }).join('');
  return `<div class="members"><div class="cap">${g.members.length} speakers in this group</div>${rows}</div>`;
}

function row(g) {
  const name = esc(displayName(g));
  const volume = volumeOf(g);
  const text = subtitle(g);
  return `<div class="panel row">
    <div class="who" role="button" tabindex="0" aria-label="Show controls for ${name}" data-act="open" data-id="${g.id}">
      ${speakerIcon(speaker(g.members[0]).model)}
      <span class="t"><span class="n">${name}</span>${text ? `<span class="s">${esc(text)}</span>` : ''}</span>
    </div>
    <input type="range" min="0" max="100" value="${volume}" style="--v:${volume}%" aria-label="${name} volume" data-id="${g.id}">
    <span class="vol">${volume}</span>
    <button class="ib play${g.playing ? ' grouped' : ''}" aria-label="${g.playing ? 'Pause' : 'Play'}" data-act="toggle" data-id="${g.id}">${icon(g.playing ? 'pause' : 'play')}</button>
    <button class="ib ${g.members.length > 1 ? 'grouped' : 'link'}" style="--d:28px" aria-label="Group rooms" title="Group rooms" data-act="edit" data-id="${g.id}">${icon('link-simple')}</button>
  </div>`;
}

// Actions on the household as a whole, along the bottom. Modern sets them
// out wide, with the shortcuts on a line of their own below that scrolls
// sideways.
const hasActions = () => groups.length > 1 || groups.some(g => g.playing) || (style === 'modern' && PINS.length > 0);
function actionsBar() {
  if (!hasActions()) return '';
  const modern = style === 'modern';
  const mark = name => modern ? icon(name) : '';
  const pause = groups.some(g => g.playing) ? `<button class="pill" data-act="pauseAll">${mark('pause')}Pause all</button>` : '';
  const gather = groups.length > 1 ? `<button class="pill" data-act="groupAll">${mark('link-simple')}Group all</button>` : '';
  if (!modern) return `<div class="actions">${pause}${gather}</div>`;
  const wide = pause || gather ? `<div class="wide">${pause}${gather}</div>` : '';
  const pins = PINS.map((name, index) => `<button class="pill" aria-label="Play ${esc(name)}" data-act="pin" data-id="${index}">▶ ${esc(name)}</button>`).join('');
  return `<div class="actions">${wide}${pins ? `<div class="shortcuts">${pins}</div>` : ''}</div>`;
}

function styledRooms() {
  const ordered = sortedGroups();
  const current = group(ui.focused) || ordered[0];
  ui.focused = current.id;
  const others = ordered.filter(g => g !== current);
  const playing = others.filter(g => g.playing).length;
  const heading = others.length ? `<div class="others">Other rooms <small>${playing ? playing + ' playing' : 'All quiet'}</small></div>` : '';
  // Modern keeps the other rooms together in one panel.
  const list = style === 'modern' && others.length
    ? `<div class="panel others-list">${others.map(row).join('')}</div>`
    : others.map(row).join('');
  return `<div class="body"><div class="rooms">${card(current)}${heading}${list}</div></div>${actionsBar()}`;
}

// Every style shows the rooms on the player; this is only the wait while
// speakers are searched for.
const roomsPage = () => '<div class="body"><div class="wait" style="flex-direction:column;align-items:center;gap:12px;padding-top:72px;color:var(--text-dim)"><span class="spin big"></span>Looking for speakers…</div></div>';

// What one room has lined up: play a track, move it, or take it out.
function queuePage() {
  const g = group(ui.queueRoom);
  const tracks = (g && g.queue) || [];
  if (!tracks.length) {
    return '<div class="body"><div class="pagebody"><div class="note">Nothing is queued. Albums and playlists started from Media are added here.</div></div></div>';
  }
  const playing = g.now && g.now.length ? g.track : -1;
  const slot = (shown, act, index, name, label) => `<span class="slot">${shown
    ? `<button class="ib dim" style="--d:24px" aria-label="${label}" title="${label}" data-act="${act}" data-id="${index}">${icon(name)}</button>` : ''}</span>`;
  const rows = tracks.map((track, index) => `<div class="media qrow${index === playing ? ' current' : ''}" role="button" tabindex="0" aria-label="Play ${esc(track.title)}" data-act="qplay" data-id="${index}">
      <span class="qn">${index === playing ? icon('speaker-high') : index + 1}</span>
      <span class="t"><b>${esc(track.title)}</b><span>${esc(track.subtitle)}</span></span>
      ${slot(index > 0, 'qup', index, 'arrow-up', 'Move up')}${slot(index < tracks.length - 1, 'qdown', index, 'arrow-down', 'Move down')}${slot(true, 'qremove', index, 'x', 'Remove from the queue')}
    </div>`).join('');
  return `<div class="body"><div class="pagebody"><div class="panel medialist">${rows}</div></div></div>`;
}

// One speaker's tone and home theatre settings, its sleep timer, and the
// loudest it may be set.
function soundPage() {
  const id = ui.soundSpeaker;
  const sound = soundOf(id);
  const g = groupOf(id);
  const signed = level => level > 0 ? '+' + level : String(level);
  const dial = (key, name, min, max, text) => `<div class="dial"><span>${name}</span>
    <input type="range" min="${min}" max="${max}" value="${sound[key]}" style="--v:${((sound[key] - min) / (max - min) * 100).toFixed(1)}%" aria-label="${name}" data-sound="${key}">
    <span class="val">${text}</span></div>`;
  const toggle = (key, name, hint) => `<div class="setting"><div><span>${name}</span><span class="hint">${hint}</span></div>
    <button class="switch" role="switch" aria-checked="${sound[key]}" aria-label="${name}" data-act="soundToggle" data-id="${key}"></button></div>`;
  const chips = g.members.length > 1 ? `<div class="panel chips" role="radiogroup" aria-label="Speaker">${g.members.map(member =>
    `<button class="pill" role="radio" aria-checked="${member === id}" data-act="soundSpeaker" data-id="${member}">${esc(speaker(member).name)}</button>`).join('')}</div>` : '';
  const theatre = sound.night === null && sound.sub === null ? '' : `<div class="sect" style="padding-top:8px">Home theatre</div><div class="panel soundcard">
      ${sound.night === null ? '' : toggle('night', 'Night sound', 'Quietens loud passages.') + toggle('speech', 'Speech enhancement', 'Brings voices forward.')}
      ${sound.sub === null ? '' : dial('sub', 'Sub level', -15, 15, signed(sound.sub))}
    </div>`;
  const sleep = [0, 15, 30, 45, 60, 90].map(minutes =>
    `<button role="radio" aria-checked="${sound.sleep === minutes}" data-act="sleep" data-id="${minutes}">${minutes || 'Off'}</button>`).join('');
  return `<div class="body"><div class="pagebody">
    ${chips}
    <div class="sect">Tone</div>
    <div class="panel soundcard">${dial('bass', 'Bass', -10, 10, signed(sound.bass))}${dial('treble', 'Treble', -10, 10, signed(sound.treble))}${toggle('loudness', 'Loudness', 'Fuller sound at low volume.')}</div>
    ${theatre}
    <div class="sect" style="padding-top:8px">Playback</div>
    <div class="panel soundcard">${toggle('crossfade', 'Crossfade', 'Blends the end of each track into the next.')}
      <div class="setting"><div><span>Sleep timer</span><span class="hint">${sound.sleep ? `Stops in ${sound.sleep} minutes.` : 'Stops playing after a while, in minutes.'}</span></div></div>
      <div class="seg six" role="radiogroup" aria-label="Sleep timer">${sleep}</div></div>
    <div class="sect" style="padding-top:8px">Volume limit</div>
    <div class="panel soundcard">${dial('limit', 'Loudest', 10, 100, sound.limit >= 100 ? 'No limit' : sound.limit)}</div>
  </div></div>`;
}

function mediaRow(kind, index, title, description, art) {
  // A line-in is a record and a television a television; anything else
  // without artwork gets a note.
  const tile = art ? `<img class="art" src="${esc(art)}" alt="" loading="lazy">`
    : kind === 'tv' ? television()
    : kind === 'line-in' ? `<div class="record">${icon('record-sheen').replace('class="i"', 'class="i sheen"')}<i class="i label" style="--i:url(icons/record-label.svg)"></i></div>`
    : `<div class="art note">${icon('music-notes')}</div>`;
  const what = kind === 'line-in' ? 'Line-in' : kind === 'tv' ? 'Television' : 'Album or playlist';
  return `<button class="media" aria-label="Play ${esc(title)} (${what})" data-act="media" data-kind="${kind}" data-id="${index}">
    ${tile}<span class="t"><b>${esc(title)}</b><span>${esc(description)}</span></span><span class="go">${icon('play')}</span>
  </button>`;
}

// One card per section, its rows divided by hairlines.
function mediaSection(name, rows) {
  if (!rows.length) return '';
  return `<div class="secthead"><span class="sect">${name}</span><span class="count">${rows.length}</span></div>
    <div class="panel medialist">${rows.join('')}</div>`;
}

// The lists under the filter box, narrowed to what has been typed. Kept
// apart from the box so that typing redraws them and not the box.
function mediaLists() {
  const words = ui.filter.toLowerCase().split(/\s+/).filter(Boolean);
  const matches = (...text) => words.every(word => text.join(' ').toLowerCase().includes(word));
  const lineIns = SPEAKERS.filter(s => hasLineIn(s.model) && matches(s.name, 'Line-in'));
  const televisions = SPEAKERS.filter(s => isHomeTheatre(s.model) && matches(s.name, 'Television'));
  const library = favourites === null
    ? '<div class="wait"><span class="spin big"></span></div>'
    : mediaSection('Favourites', favourites.map((a, i) => matches(a.t, a.a) ? mediaRow('favourite', i, a.t, a.a, 'https://assets.russ.fm' + a.i) : '').filter(Boolean))
      + mediaSection('Playlists', PLAYLISTS.map((name, i) => matches(name, 'Sonos playlist') ? mediaRow('playlist', i, name, 'Sonos playlist') : '').filter(Boolean));
  const lists = library
    + mediaSection('Line-in', lineIns.map(s => mediaRow('line-in', s.id, s.name, 'Line-in')))
    + mediaSection('Television', televisions.map(s => mediaRow('tv', s.id, s.name, 'Television')));
  return lists || '<div class="note">Nothing here matches that.</div>';
}

function mediaPage() {
  const rooms = sortedGroups();
  const target = (rooms.find(g => g.id === ui.target) || rooms[0]).id;
  const chips = rooms.map(g =>
    `<button class="pill" role="radio" aria-checked="${g.id === target}" data-act="target" data-id="${g.id}">${esc(displayName(g))}</button>`).join('');
  return `<div class="body"><div class="pagebody">
    <div class="sect">Play in</div><div class="panel chips" role="radiogroup" aria-label="Play in">${chips}</div>
    <label class="filter">${icon('magnifying-glass')}<input type="search" id="filter" placeholder="Filter" aria-label="Filter" value="${esc(ui.filter)}"></label>
    <div id="media-lists">${mediaLists()}</div>
    <div class="note">To browse a streaming service, save what you want from it as a Sonos favourite: speakers do not share a service's full catalogue.</div>
  </div></div>`;
}

function roomRow(c, selected = false) {
  const missing = c.parts.filter(p => p.missing).length;
  const description = [c.parts.length ? c.parts.length + ' devices' : shortModel(c), missing ? missing + ' offline' : '', shortLink(c)].filter(Boolean).join(' · ');
  return `<button class="net-room${selected ? ' selected' : ''}" data-act="${c.parts.length ? 'room' : 'node'}" data-id="${c.id}">
    ${speakerIcon(c.model)}
    <span class="net-info"><b>${esc(c.room)}</b><small>${esc(description)}</small></span>
    ${c.group?.playing ? bars(4) : ''}
    ${selected && c.group?.members.length > 1 ? `<span class="net-link">${icon('link-simple')} +${c.group.members.length - 1}</span>` : ''}
    ${icon('caret-left')}</button>`;
}

function roomIndex(cards) {
  const section = (title, list, active = false) => list.length
    ? `<div class="net-section${active ? ' active' : ''}">${title}<span>${list.length}</span></div>${list.map(c => roomRow(c)).join('')}` : '';
  const together = groups.filter(g => g.members.length > 1);
  return together.map(g => section(g.playing ? 'Playing together' : 'Grouped rooms', cards.filter(c => c.group === g), true)).join('')
    + section(together.length ? 'Other rooms' : 'Rooms', cards.filter(c => !together.includes(c.group)));
}

function orbitView(cards) {
  const current = cards.find(c => c.id === ui.orbit) || cards.find(c => c.group?.playing) || cards[0];
  // Keep the links in the same coordinate system as the room buttons.
  const positions = cards.map((c, i) => {
    const angle = Math.PI * 2 * i / cards.length;
    const dx = 131 * Math.sin(angle), dy = -100 * Math.cos(angle);
    const stop = 1 - Math.min(44 / Math.abs(dx), 26 / Math.abs(dy));
    const line = `M185 130l${dx * stop} ${dy * stop}`;
    const playing = c.group?.playing;
    return {
      spoke: `<path d="${line}" class="${c.group?.members.length > 1 ? 'together' : ''}" ${c.wired ? '' : 'stroke-dasharray="3 3"'}/>
        ${playing ? `<circle r="2.6"><animateMotion path="${line}" dur="1.35s" repeatCount="indefinite"/></circle>` : ''}`,
      button: `<button class="satellite" aria-pressed="${current === c}" style="left:${(185 + dx) / 3.7}%;top:${130 + dy}px" data-act="orbit" data-id="${c.id}">
        ${speakerIcon(c.model)}<span>${esc(c.room)}</span></button>`,
    };
  });
  const parts = current.parts.map(p => `<button class="net-unit" data-act="node" data-id="${p.id}">
    ${speakerIcon(p.model)}<b>${esc(p.title)}</b><span>${esc(shortModel(p))}</span>
    <span class="${p.missing ? 'offline' : ''}">${esc(shortLink(p))}</span>${icon('caret-left')}</button>`).join('');
  return `<div class="orbit">
    <svg viewBox="0 0 370 260" preserveAspectRatio="none" aria-hidden="true">${positions.map(p => p.spoke).join('')}</svg>
    <span class="hub">${icon('wifi-high')}</span>${positions.map(p => p.button).join('')}
    </div><div class="legend"><i></i>Wi-Fi<i class="wired"></i>Ethernet<i class="together"></i>Grouped</div>
    <div aria-live="polite">${roomRow(current, true)}${parts}</div>`;
}

function channelKey(n) {
  if (n.missing) return 'Offline';
  if (n.wired) return 'Ethernet';
  return band(n) || 'Unknown channel';
}

function channelsView() {
  const nodes = sortedNodes();
  const counts = new Map();
  for (const n of nodes) {
    const key = channelKey(n);
    counts.set(key, (counts.get(key) || 0) + 1);
  }
  const peak = Math.max(...counts.values());
  const keys = [...counts.keys()].sort((a, b) => a.localeCompare(b, 'en', {numeric:true}));
  const columns = keys.map(key => {
    const count = counts.get(key);
    const [bandName, number] = key.split(' · channel ');
    const [name, detail] = number ? ['Ch ' + number, bandName] : key === 'Ethernet' ? ['Wired', 'Ethernet']
      : key === 'Offline' ? ['Offline', 'Missing'] : ['Wi-Fi', 'Unknown'];
    return `<button data-act="channel" data-id="${key}" aria-pressed="${ui.channel === key}">
      <b>${count}</b><i style="height:${62 * count / peak}px"></i>${name}<small>${detail}</small></button>`;
  }).join('');
  const filtered = ui.channel ? nodes.filter(n => channelKey(n) === ui.channel) : nodes;
  return `<div class="spectrum">${columns}</div>
    <div class="net-section active"><span>${ui.channel || 'All devices'} · ${filtered.length}</span>
    ${ui.channel ? '<button class="pill" data-act="channel" data-id="">Show all</button>' : ''}</div>
    <div class="net-list">${listView(filtered)}</div>`;
}

function networkPage() {
  const cards = networkRooms();
  const wired = NODES.filter(n => n.wired && !n.missing).length;
  const offline = NODES.filter(n => n.missing).length;
  const views = [['orbit','Orbit'], ['rooms','Room index'], ['channels','Channels']].map(([id,name]) =>
    `<button role="radio" aria-checked="${id === ui.networkView}" data-act="view" data-id="${id}">${name}</button>`).join('');
  return `<div class="seg net-switch" role="radiogroup" aria-label="Network view">${views}</div>
    <div class="net-summary"><b>${cards.length} rooms · ${NODES.length} devices</b><span>${NODES.length - wired - offline} Wi-Fi · ${wired} Ethernet${offline ? ' · ' + offline + ' offline' : ''}</span></div>
    <div class="body network-body">${ui.networkView === 'orbit' ? orbitView(cards) : ui.networkView === 'rooms' ? roomIndex(cards) : channelsView()}</div>`;
}

function listView(nodes) {
  const items = nodes.map(node => {
    const open = ui.inspecting.has(node.id);
    const kind = node.role ? ROLES[node.role].name + ' · ' + shortModel(node) : node.model;
    const where = link(node);
    const details = !open ? '' : `<div class="facts">${facts(node).flatMap(([, list]) => list).map(([label, value]) =>
      `<div><span>${label}</span><b>${esc(value)}</b></div>`).join('')}${ui.asked.has(node.id) ? '' : '<div style="justify-content:center;padding-top:4px"><span class="spin"></span></div>'}</div>`;
    return `<div class="panel node">
      <button class="nhead${node.bondedTo ? ' bonded' : ''}" aria-expanded="${open}" aria-label="Details for ${esc(node.room)}, ${esc(kind)}" data-act="inspect" data-id="${node.id}">
        ${speakerIcon(node.model)}
        <span class="t"><div><b>${esc(node.room)}</b><em>${esc(kind)}</em></div><div>${esc(where)}</div>${node.ip ? `<div>${node.ip}</div>` : ''}</span>
        <span class="dot${node.wired ? ' wired' : ''}"></span><i class="i caret" style="--i:url(icons/caret-down.svg)"></i>
      </button>${details}
    </div>`;
  }).join('');
  return items;
}

// One speaker has the page to itself, with its details under headings. A
// room's speakers each get a single list, so that all of them fit.
function speakerPage() {
  const nodes = NODES
    .filter(n => n.id === ui.selected || (ui.wholeRoom && n.bondedTo === ui.selected))
    .sort((a, b) => (!!a.bondedTo - !!b.bondedTo) || ((a.role ? ROLES[a.role].order : -1) - (b.role ? ROLES[b.role].order : -1)));
  const alone = nodes.length === 1;
  const rows = list => `<div class="panel factpanel${alone ? '' : ' compact'}">${list.map(([label, value]) =>
    `<div class="factrow"><span>${label}</span><b>${esc(value)}</b></div>`).join('')}</div>`;

  const blocks = nodes.map(node => {
    const name = !alone && node.role ? ROLES[node.role].name : !alone && !node.bondedTo ? 'Main speaker' : node.room;
    const what = [alone && node.role && ROLES[node.role].name, node.model].filter(Boolean).join(' · ');
    const sections = facts(node);
    const lists = alone
      ? sections.map(([title, list]) => `<div class="sect" style="padding-top:4px">${title}</div>${rows(list)}`).join('')
      : rows(sections.flatMap(([, list]) => list));
    return `<div class="who2${alone ? '' : ' compact'}"><span class="tile${node.missing ? ' missing' : ''}">${speakerIcon(node.model)}</span>
        <div><b>${esc(name)}</b><span>${esc(what)}</span><span${node.missing ? ' class="gone"' : ''}>${esc(link(node))}</span></div></div>
      ${lists}
      ${ui.asked.has(node.id) || node.missing ? '' : '<div class="wait" style="padding:12px 0"><span class="spin"></span></div>'}
      ${alone ? '' : '<div style="height:8px"></div>'}`;
  }).join('');
  return `<div class="body"><div class="pagebody">${blocks}</div></div>`;
}

// The height the popover wants, as the app works it out.
function preferredHeight() {
  const card = g => !isFull(g) ? 52 : g.now && g.now.length ? 138 : 110;
  const cards = groups.reduce((sum, g) => sum + card(g) + 8, 0);
  const rooms = Math.min(680, Math.max(280, 66 + cards + (hasActions() ? 48 : 36)));
  if (onNetwork()) return Math.max(640, rooms);
  if (ui.page !== 'rooms') return Math.max(rooms, 520);
  // Unlike the app, grow to show the group editor: here there is room to.
  const speakers = groups.filter(g => g.members.length > 1 && ui.membersOpen.has(g.id))
    .reduce((sum, g) => sum + 33 + g.members.length * 34, 0);
  return Math.min(680, rooms + speakers + (ui.editing ? 37 + (SPEAKERS.length - 1) * 34 : 0));
}

function render() {
  const body = view.querySelector('.body');
  const scroll = body ? body.scrollTop : 0;
  const samePage = view.dataset.page === ui.page;

  const onSettings = ui.page === 'settings';
  view.hidden = onSettings;
  settings.hidden = !onSettings;
  popover.dataset.style = style;
  popover.classList.add('styled');
  if (styles[style][1]) popover.style.setProperty('--art', `url(players/${styles[style][1]})`);
  else popover.style.removeProperty('--art');
  for (const b of document.querySelectorAll('[data-style-choice]')) b.setAttribute('aria-pressed', b.dataset.styleChoice === style);
  if (!onSettings) {
    view.innerHTML = ui.page === 'rooms' && !ui.searching ? styledRooms() : header() + { rooms: roomsPage, media: mediaPage, network: networkPage, speaker: speakerPage, queue: queuePage, sound: soundPage }[ui.page]();
    if (samePage) view.querySelector('.body').scrollTop = scroll;
  }
  view.dataset.page = ui.page;
  networkPreview.querySelector('span').textContent = onNetwork() ? 'Show player' : 'Explore Network';
  // A line only scrolls when it is too long to show at once.
  for (const line of view.querySelectorAll('.marquee')) {
    line.classList.toggle('fits', line.firstElementChild.offsetWidth - 32 <= line.clientWidth);
  }
  const rooms = view.querySelector('.rooms');
  const height = !onSettings && ui.page === 'rooms' && rooms
    ? Math.min(680, Math.ceil(rooms.offsetHeight + (view.querySelector('.actions')?.offsetHeight || 0) + 2))
    : preferredHeight();
  popover.style.height = height + 'px';
}

// ---- what the buttons do ----

// A speaker takes a moment to answer when asked about itself.
function ask(id) {
  if (ui.asked.has(id)) return;
  setTimeout(() => { ui.asked.add(id); render(); }, 500);
}

// Speakers take a second or so to agree on a new grouping.
function regroup(id, change) {
  if (ui.busy.has(id)) return;
  ui.busy.add(id);
  render();
  setTimeout(() => {
    ui.busy.delete(id);
    change();
    render();
  }, 900);
}

function leave(id) {
  const from = groupOf(id);
  from.members = from.members.filter(member => member !== id);
  if (!from.members.length) groups = groups.filter(g => g !== from);
  // A room whose lead speaker left carries on under the next one.
  else if (from.id === id) {
    if (ui.editing === id) ui.editing = from.members[0];
    from.id = from.members[0];
  }
}

const actions = {
  page(id) {
    if (id === 'network' && ui.page !== 'speaker') ui.networkView = 'orbit';
    ui.page = id;
  },
  toggle(id) {
    const g = group(id);
    // The place in the track is held while paused, and picked up again.
    if (g.playing) g.elapsed = elapsed(g);
    g.since = seconds();
    g.playing = !g.playing;
    if (g.playing && !g.now) startQueue(g);
  },
  skip(id, el) {
    const g = group(id);
    if (g.now && (g.now.lineIn || g.now.tv)) return;
    advance(g, el.getAttribute('aria-label') === 'Previous' ? -1 : 1);
  },
  shuffle(id) { const g = group(id); g.shuffle = !g.shuffle; },
  repeat(id) { const g = group(id); g.repeat = { off: 'all', all: 'one', one: 'off' }[g.repeat || 'off']; },
  pauseAll() {
    for (const g of groups.filter(g => g.playing)) {
      g.elapsed = elapsed(g);
      g.playing = false;
    }
  },
  // Everything joins the first room listed, which is whatever is playing.
  groupAll() {
    const lead = sortedGroups()[0];
    const others = SPEAKERS.map(s => s.id).filter(id => !lead.members.includes(id));
    others.forEach(id => ui.busy.add(id));
    ui.editing = lead.id;
    render();
    setTimeout(() => {
      for (const id of others) {
        ui.busy.delete(id);
        leave(id);
        lead.members.push(id);
      }
      ui.editing = null;
      render();
    }, 900);
    return false;
  },
  queue(id) { ui.queueRoom = id; ui.page = 'queue'; },
  qplay(index) {
    const g = group(ui.queueRoom);
    playTrack(g, +index);
    g.playing = true;
  },
  qup(index) { moveTrack(+index, +index - 1); },
  qdown(index) { moveTrack(+index, +index + 1); },
  qremove(index) {
    const g = group(ui.queueRoom);
    g.queue.splice(+index, 1);
    if (+index < g.track) g.track--;
    else if (+index === g.track) {
      // The track that was playing has gone: on to what is now in its place.
      if (g.queue.length) playTrack(g, Math.min(g.track, g.queue.length - 1));
      else { g.now = null; g.playing = false; }
    }
  },
  qclear() {
    const g = group(ui.queueRoom);
    g.queue = [];
    if (g.now && g.now.length) { g.now = null; g.playing = false; }
  },
  sound(id) { ui.soundSpeaker = id; ui.page = 'sound'; },
  soundSpeaker(id) { ui.soundSpeaker = id; },
  soundToggle(key) { const sound = soundOf(ui.soundSpeaker); sound[key] = !sound[key]; },
  sleep(minutes) { soundOf(ui.soundSpeaker).sleep = +minutes; },
  mute(id) { const g = group(id); g.muted = !g.muted; },
  // Another room's row puts that room on the player. The room already there
  // opens, if it is a group, to the speakers in it.
  open(id) {
    if (ui.focused !== id) {
      ui.focused = id;
      ui.editing = null;
      view.querySelector('.body').scrollTop = 0;
      return;
    }
    if (group(id).members.length < 2) return;
    if (ui.membersOpen.delete(id)) {
      if (ui.editing === id) ui.editing = null;
    } else ui.membersOpen.add(id);
  },
  // A shortcut plays its playlist in the room on the player.
  pin() {
    const g = group(ui.focused) || sortedGroups()[0];
    startQueue(g);
    g.playing = true;
  },
  smute(id) { const s = speaker(id); s.muted = !s.muted; },
  unlink(id) {
    regroup(id, () => {
      leave(id);
      groups.push({ id, members: [id], playing: false, muted: false, now: null });
    });
    return false;
  },
  chooseMusic(id) { ui.target = id; ui.page = 'media'; },
  edit(id) {
    ui.focused = id;
    view.querySelector('.body').scrollTop = 0;
    ui.editing = ui.editing === id ? null : id;
  },
  member(id, el) {
    const room = el.dataset.room;
    if (group(room).members.includes(id)) {
      regroup(id, () => {
        leave(id);
        groups.push({ id, members: [id], playing: false, muted: false, now: null });
      });
    } else {
      regroup(id, () => {
        leave(id);
        group(room).members.push(id);
      });
    }
    return false;
  },
  target(id) { ui.target = id; },
  media(id, el) {
    const rooms = sortedGroups();
    const g = rooms.find(room => room.id === ui.target) || rooms[0];
    const kind = el.dataset.kind;
    ui.focused = g.id;
    if (kind === 'tv') {
      // A television plays through its own soundbar, whichever room is picked.
      const own = groupOf(id);
      own.now = { title: 'TV', tv: true };
      own.playing = true;
      ui.focused = own.id;
      ui.page = 'rooms';
      return;
    }
    if (kind === 'line-in') g.now = { title: speaker(id).name, subtitle: 'Line-in', lineIn: true };
    else if (kind === 'favourite') {
      const album = favourites[id];
      startQueue(g, { title: album.t, subtitle: album.a, art: 'https://assets.russ.fm' + album.i, length: 150 + Math.floor(Math.random() * 150) });
    } else startQueue(g);
    g.playing = true;
    // Back to the rooms, where it is about to start playing.
    ui.page = 'rooms';
  },
  view(id) { ui.networkView = id; view.querySelector('.body').scrollTop = 0; },
  orbit(id) { ui.orbit = id; },
  channel(id) { ui.channel = !id || ui.channel === id ? null : id; },
  copy(_, el) {
    const feedback = (symbol, label) => {
      el.innerHTML = icon(symbol);
      el.title = label;
      el.setAttribute('aria-label', label);
    };
    navigator.clipboard.writeText(mermaid()).then(
      () => feedback('check', 'Copied'),
      () => feedback('copy', 'Clipboard unavailable')
    ).finally(() => setTimeout(() => feedback('copy', 'Copy as Mermaid'), 1600));
    return false;
  },
  node(id) { ui.selected = id; ui.wholeRoom = false; ui.page = 'speaker'; ask(id); },
  // A room of several speakers opens all of them.
  room(id) {
    ui.selected = id; ui.wholeRoom = true; ui.page = 'speaker';
    NODES.filter(n => n.id === id || n.bondedTo === id).forEach(n => ask(n.id));
  },
  search() {
    ui.page = 'rooms';
    ui.searching = true;
    setTimeout(() => { ui.searching = false; render(); }, 1400);
  },
  inspect(id) {
    if (!ui.inspecting.delete(id)) { ui.inspecting.add(id); ask(id); }
  },
};

// Moves one track to another place in the open queue, keeping hold of
// whichever one is playing.
function moveTrack(from, to) {
  const g = group(ui.queueRoom);
  const [track] = g.queue.splice(from, 1);
  g.queue.splice(to, 0, track);
  if (g.track === from) g.track = to;
  else if (g.track === to) g.track = from;
}

function act(event) {
  const el = event.target.closest('[data-act]');
  if (!el || !popover.contains(el)) return;
  if (actions[el.dataset.act](el.dataset.id, el) !== false) render();
}
popover.addEventListener('click', act);
popover.addEventListener('keydown', event => {
  if ((event.key === 'Enter' || event.key === ' ') && event.target.matches('[role="button"][data-act]')) {
    event.preventDefault();
    act(event);
  }
  // Escape steps back out, as in the app.
  if (event.key === 'Escape' && event.target.id === 'filter' && ui.filter) return;
  if (event.key === 'Escape' && ui.page !== 'rooms') {
    actions.page(ui.page === 'speaker' ? 'network' : 'rooms');
    render();
  }
});

// Dragging a slider, without a redraw. A group's slider sets every speaker
// in it to the same level; a speaker's own sets it apart again, and the
// group's follows as their average.
popover.addEventListener('input', event => {
  const slider = event.target;
  // Typing in the filter redraws the lists beneath it, not the box itself.
  if (slider.id === 'filter') {
    ui.filter = slider.value;
    document.getElementById('media-lists').innerHTML = mediaLists();
    return;
  }
  if (slider.type !== 'range') return;
  if (slider.dataset.seek) {
    const g = group(slider.dataset.seek);
    g.elapsed = +slider.value;
    g.since = seconds();
    slider.style.setProperty('--v', (slider.value / g.now.length * 100).toFixed(1) + '%');
    slider.closest('.card')?.style.setProperty('--played', slider.value / g.now.length);
    slider.previousElementSibling.textContent = clockTime(+slider.value);
    return;
  }
  if (slider.dataset.sound) {
    const key = slider.dataset.sound;
    const value = +slider.value;
    soundOf(ui.soundSpeaker)[key] = value;
    slider.style.setProperty('--v', ((value - slider.min) / (slider.max - slider.min) * 100).toFixed(1) + '%');
    slider.nextElementSibling.textContent = key === 'limit' ? (value >= 100 ? 'No limit' : value) : value > 0 ? '+' + value : value;
    return;
  }
  const show = (input, value) => {
    input.value = value;
    input.style.setProperty('--v', value + '%');
    const readout = input.nextElementSibling;
    if (readout && readout.classList.contains('vol')) readout.textContent = value;
  };
  const card = slider.closest('.card');

  if (slider.dataset.speaker) {
    // No louder than the limit set for the speaker.
    slider.value = Math.min(+slider.value, soundOf(slider.dataset.speaker).limit);
    speaker(slider.dataset.speaker).volume = +slider.value;
    show(slider, slider.value);
    show(card.querySelector('input.group'), volumeOf(groupOf(slider.dataset.speaker)));
    return;
  }
  const g = group(slider.dataset.id);
  if (!g) return;
  slider.value = Math.min(+slider.value, limitOf(g));
  for (const id of g.members) speaker(id).volume = +slider.value;
  show(slider, slider.value);
  if (card) card.querySelectorAll('input[data-speaker]').forEach(input => show(input, slider.value));
});

for (const picker of document.querySelectorAll('.style-picker')) {
  for (const [slug, [name, asset]] of Object.entries(styles)) {
    const choice = document.createElement('button');
    choice.dataset.styleChoice = slug;
    choice.innerHTML = `<span>${slug === 'modern' ? icon('sonibar') : slug === 'skin-98' ? bars(11) : ''}</span>${name}`;
    if (asset) choice.firstChild.style.backgroundImage = `url(players/${asset})`;
    choice.addEventListener('click', () => {
      style = slug;
      try { localStorage.setItem('sonibar-style', style); } catch {}
      if (!settings.contains(picker)) {
        show(true);
        if (!onNetwork()) ui.page = 'rooms';
        ui.editing = null;
        view.querySelector('.body')?.scrollTo(0, 0);
      }
      render();
    });
    picker.append(choice);
  }
}
render();

// A playing track moves on by itself: once a second its line is brought up
// to date where it stands, and at its end the room goes on to the next.
setInterval(() => {
  let moved = false;
  for (const g of groups) {
    if (!g.playing || !g.now || !g.now.length) continue;
    if (elapsed(g) >= g.now.length) { advance(g); moved = true; }
  }
  if (moved) return render();
  for (const slider of view.querySelectorAll('input[data-seek]')) {
    if (slider.matches(':active')) continue;
    const g = group(slider.dataset.seek);
    const at = Math.floor(elapsed(g));
    slider.value = at;
    slider.style.setProperty('--v', (at / g.now.length * 100).toFixed(1) + '%');
    slider.closest('.card')?.style.setProperty('--played', slider.value / g.now.length);
    slider.previousElementSibling.textContent = clockTime(at);
  }
}, 1000);

// A cover that will not load gives way to the note the app shows when
// there is no artwork. (Errors do not bubble, so this listens on the way down.)
popover.addEventListener('error', event => {
  const cover = event.target;
  if (cover.closest?.('.scene')) {
    if (cover.nextElementSibling?.classList.contains('scrim')) cover.nextElementSibling.remove();
    cover.remove();
    return;
  }
  if (!cover.matches || !cover.matches('img.art')) return;
  const note = document.createElement('div');
  note.className = 'art note';
  note.innerHTML = icon('music-notes');
  cover.replaceWith(note);
}, true);

// The menu bar: its icon shows and hides the popover, as a left-click on the
// real one does, and its clock keeps the time.
const tray = document.getElementById('tray');
function show(open) {
  popover.classList.toggle('closed', !open);
  popover.inert = !open;
  tray.setAttribute('aria-pressed', open);
}
tray.addEventListener('click', () => show(popover.classList.contains('closed')));

const clock = document.getElementById('clock');
function tick() {
  const now = new Date();
  clock.textContent = now.toLocaleDateString('en-GB', { weekday: 'short', day: 'numeric', month: 'short' })
    + ' ' + now.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
}
tick();
setInterval(tick, 15000);

networkPreview.addEventListener('click', () => {
  show(true);
  actions.page(onNetwork() ? 'rooms' : 'network');
  render();
  if (matchMedia('(max-width: 860px)').matches) popover.scrollIntoView({block: 'nearest'});
});

// The page's own "Change theme" button opens the app's Settings page.
document.getElementById('change-theme').addEventListener('click', () => {
  show(true);
  actions.page('settings');
  render();
  popover.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
});

// Albums come from russ.fm: albums.json is a small sample of its collection,
// refreshed by the deploy workflow. Without it, the line-in record plays on.
fetch('albums.json').then(response => response.json()).then(list => {
  albums = list;
  favourites = [...list].sort(() => Math.random() - 0.5).slice(0, 5);
  const first = groups.find(g => g.playing);
  const now = albumNow();
  const cover = new Image();
  cover.onload = () => { if (first && first.now && first.now.lineIn) startQueue(first, now); render(); };
  cover.onerror = () => render();
  cover.src = now.art;
}).catch(() => { favourites = []; render(); });
})();
