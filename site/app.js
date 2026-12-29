const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];

function element(tag, text, className) {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  if (className) node.className = className;
  return node;
}

// --- Copy buttons ----------------------------------------------------------

for (const button of $$('.command button')) {
  button.addEventListener('click', async () => {
    const code = $('code', button.parentElement);
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.textContent = 'Copied';
    } catch {
      getSelection().selectAllChildren(code);
      button.textContent = 'Selected';
    }
    setTimeout(() => (button.textContent = 'Copy'), 1600);
  });
}

// --- Migrate command -------------------------------------------------------

const from = $('#from');
const to = $('#to');
function route(changed) {
  // A tool cannot migrate to itself: move the other list on.
  if (from.value === to.value) {
    const other = changed === from ? to : from;
    other.selectedIndex = (other.selectedIndex + 1) % other.options.length;
  }
  $('#migrate-command').textContent = `conforme migrate --source ${from.value} --output ${to.value}`;
}
for (const select of [from, to]) select.addEventListener('change', () => route(select));

// --- The map ---------------------------------------------------------------

const KINDS = {
  instructions: {
    name: 'instructions',
    own: /(^|\/)(00-)?general\.mdc?$|^(CLAUDE|GEMINI)\.md$|^\.rules$|copilot-instructions\.md$/,
  },
  rule: { name: 'rule file', own: /typescript/ },
  skill: { name: 'skill', own: /\/skills\// },
  agent: { name: 'agent', own: /\/agents\/reviewer/ },
  mcp: { name: 'MCP server', own: /mcp[^/]*\.json$|\/(settings|opencode)\.json$|kilo\.jsonc$|\/config\.toml$/ },
};

const map = $('.map');
const lines = $('.lines');
const origin = $('.origin');
const stations = $('.stations');
const status = $('#status');
const state = { source: 'claude', open: null, kind: 'rule' };
let demo;

const nameOf = (id) => demo.tools.find(([tool]) => tool === id)[1];
const stationOf = (id) => $(`[data-tool="${id}"]`, stations);

/** The files of one kind: a tool's own ones, else the single file it reads. */
function select(files) {
  const own = files.filter(([path]) => KINDS[state.kind].own.test(path));
  if (own.length || !['instructions', 'rule'].includes(state.kind)) return own;
  const single = files.filter(([path]) => /^(GEMINI\.md|\.rules)$/.test(path));
  return single.length ? single : files.filter(([path]) => path === 'AGENTS.md');
}

function filesOf(id) {
  return select(id === state.source ? demo.sources[id] : demo.outputs[state.source][id]);
}

function render() {
  for (const button of $$('.kinds button')) {
    button.setAttribute('aria-pressed', String(button.dataset.kind === state.kind));
  }
  $('h2', origin).textContent = nameOf(state.source);
  $('.files', origin).replaceWith(fileList(state.source, true));
  $('.sign')?.remove();
  for (const station of $$('li', stations)) {
    const id = station.dataset.tool;
    const files = filesOf(id);
    station.hidden = id === state.source;
    station.classList.toggle('open', id === state.open);
    station.classList.toggle('closed', !files.length);
    $('button', station).setAttribute('aria-pressed', String(id === state.open));
    $('code', station).textContent = files[0]?.[0] ?? `no ${KINDS[state.kind].name}`;
  }
  if (state.open) stationOf(state.open).append(sign(state.open));
  draw();
}

/** The board at the end of the open line. */
function sign(id) {
  const root = element('section', null, 'sign');
  root.setAttribute('aria-label', nameOf(id));
  const header = element('header');
  const button = element('button', 'Write here instead');
  button.type = 'button';
  button.addEventListener('click', () => {
    state.open = state.source;
    state.source = id;
    render();
    depart();
    status.textContent = `${nameOf(id)} is now the source.`;
    $('.files', origin).focus({ preventScroll: true });
  });
  header.append(element('h2', nameOf(id)), button);
  root.append(header, fileList(id, false));
  return root;
}

function fileList(id, isSource) {
  const list = element('div', null, 'files');
  list.tabIndex = 0;
  list.setAttribute('role', 'region');
  list.setAttribute('aria-label', `${nameOf(id)} files`);
  const files = filesOf(id);
  for (const [path, text] of files) {
    const file = element('section');
    file.append(element('h3', path), element('pre', demo.texts[text].trimEnd()));
    list.append(file);
  }
  if (!files.length) list.append(element('p', missing(id, isSource)));
  return list;
}

function missing(id, isSource) {
  const { name } = KINDS[state.kind];
  if (isSource) return `${nameOf(id)} has no ${name} file in a project.`;
  if (!select(demo.sources[state.source]).length) return `The source, ${nameOf(state.source)}, holds no ${name}.`;
  return `conforme writes no ${name} here: ${nameOf(id)} has no project file for it.`;
}

// --- Its lines -------------------------------------------------------------

const wide = matchMedia('(min-width: 1180px)');
const narrow = matchMedia('(max-width: 759px)');

/** A line that turns twice, each corner cut at 45 degrees. */
function track([x, y], turn, [endX, endY], vertical) {
  if (vertical) {
    const cut = Math.min(12, endX - x);
    return `M${x} ${y}V${endY - cut}L${x + cut} ${endY}H${endX}`;
  }
  const drop = endY - y;
  const cut = Math.min(12, Math.abs(drop) / 2);
  const step = Math.sign(drop) * cut;
  return `M${x} ${y}H${turn - cut}L${turn} ${y + step}V${endY - step}L${turn + cut} ${endY}H${endX}`;
}

/**
 * One line per tool, from the board to its station. They keep the order of the
 * stations, and the outer lines turn first, so no two ever cross.
 */
function draw() {
  const frame = map.getBoundingClientRect();
  const board = origin.getBoundingClientRect();
  const shown = $$('li:not([hidden])', stations);
  const pitch = narrow.matches ? 5.5 : 10;
  const middle = (shown.length - 1) / 2;
  lines.setAttribute('viewBox', `0 0 ${frame.width} ${frame.height}`);
  const paths = shown.map((station, i) => {
    const id = station.dataset.tool;
    const stop = $('button', station).getBoundingClientRect();
    const end = [stop.left - frame.left, stop.top - frame.top + stop.height / 2];
    let d;
    if (wide.matches) {
      const start = [board.right - frame.left - 4, board.top - frame.top + board.height / 2 + (i - middle) * pitch];
      const rank = end[1] < start[1] ? i : shown.length - 1 - i;
      d = track(start, start[0] + 40 + rank * pitch, end, false);
    } else {
      const start = [board.left - frame.left + pitch + (shown.length - 1 - i) * pitch, board.bottom - frame.top - 4];
      d = track(start, null, end, true);
    }
    const line = $(`path[data-tool="${id}"]`, lines) ?? document.createElementNS('http://www.w3.org/2000/svg', 'path');
    line.dataset.tool = id;
    line.setAttribute('pathLength', '1');
    line.classList.toggle('closed', station.classList.contains('closed'));
    const hung = $('.sign', station);
    if (hung) {
      if (narrow.matches) hung.style.top = '';
      else {
        // The board hangs level with its station, inside the map.
        const room = stations.offsetHeight - hung.offsetHeight;
        hung.style.top = `${Math.max(0, Math.min(station.offsetTop + station.offsetHeight / 2 - 32, room))}px`;
        d += `H${hung.getBoundingClientRect().left - frame.left + 4}`;
      }
    }
    line.setAttribute('d', d);
    return line;
  });
  // A line put back into the page would play its departure again: move none.
  for (const line of $$('path', lines)) if (!paths.includes(line)) line.remove();
  for (const line of paths) if (!line.isConnected) lines.append(line);
}

lines.addEventListener('animationend', (event) => event.target.classList.remove('departing'));

/** Draw every line again from the source. */
function depart() {
  $$('path', lines).forEach((line, i) => {
    line.style.animationDelay = `${i * 30}ms`;
    line.classList.remove('departing');
    line.getBoundingClientRect();
    line.classList.add('departing');
  });
}

async function start() {
  draw();
  depart();
  new ResizeObserver(draw).observe(map);
  document.fonts.ready.then(draw);
  const response = await fetch('demo.json');
  if (!response.ok) throw new Error(`demo.json: ${response.status}`);
  demo = await response.json();
  $('#version').textContent = `Real output of conforme ${demo.version} on a five-file sample project.`;
  state.open = 'codex';
  render();
  stations.addEventListener('click', (event) => {
    const station = event.target.closest('li > button')?.parentElement;
    if (!station) return;
    const id = station.dataset.tool;
    // On a phone the board opens under its station, and closes again.
    state.open = narrow.matches && state.open === id ? null : id;
    render();
    status.textContent = state.open ? `${nameOf(id)}: ${$('code', station).textContent}` : '';
  });
  $('.kinds').addEventListener('click', (event) => {
    if (!event.target.dataset.kind) return;
    state.kind = event.target.dataset.kind;
    render();
  });
}

start().catch(() => {
  $('.kinds').hidden = true;
  for (const button of $$('button', stations)) button.disabled = true;
  $('#version').textContent = 'The interactive files did not load. Reload the page to try again.';
});
