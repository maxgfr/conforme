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

// --- The programme ---------------------------------------------------------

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

const programme = $('.programme');
const status = $('#status');
const state = { source: 'claude', open: null, kind: 'rule' };
let demo;

const nameOf = (id) => demo.tools.find(([tool]) => tool === id)[1];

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
  for (const tool of $$('.tool', programme)) {
    const id = tool.dataset.tool;
    const isSource = id === state.source;
    const isOpen = id === state.open;
    tool.classList.toggle('source', isSource);
    tool.classList.toggle('open', isOpen);
    const files = filesOf(id);
    $('.spine code', tool).textContent = files[0]?.[0] ?? '';
    $('.sheet', tool)?.remove();
    if (isSource || isOpen) tool.append(sheet(id, files, isSource));
  }
}

function sheet(id, files, isSource) {
  const root = element('div', null, 'sheet');
  const header = element('header');
  header.append(element('h2', nameOf(id)));
  if (isSource) {
    header.append(element('span', 'You write here', 'role'));
  } else {
    const button = element('button', 'Write here instead');
    button.type = 'button';
    button.addEventListener('click', () => {
      state.open = state.source;
      state.source = id;
      render();
      status.textContent = `${nameOf(id)} is now the source.`;
      $('.source .files').focus();
    });
    header.append(button);
  }
  const list = element('div', null, 'files');
  list.tabIndex = 0;
  list.setAttribute('role', 'region');
  list.setAttribute('aria-label', `${nameOf(id)} files`);
  for (const [path, text] of files) {
    const file = element('section');
    file.append(element('h3', path), element('pre', demo.texts[text].trimEnd()));
    list.append(file);
  }
  if (!files.length) list.append(element('p', missing(id, isSource)));
  root.append(header, list);
  return root;
}

function missing(id, isSource) {
  const { name } = KINDS[state.kind];
  if (isSource) return `${nameOf(id)} has no ${name} file in a project.`;
  if (!select(demo.sources[state.source]).length) return `The source, ${nameOf(state.source)}, holds no ${name}.`;
  return `conforme writes no ${name} here: ${nameOf(id)} has no project file for it.`;
}

async function start() {
  const response = await fetch('demo.json');
  if (!response.ok) throw new Error(`demo.json: ${response.status}`);
  demo = await response.json();
  $('#version').textContent = `Real output of conforme ${demo.version} on a five-file sample project.`;
  render();
  programme.addEventListener('click', (event) => {
    const spine = event.target.closest('.spine');
    if (!spine) return;
    state.open = spine.parentElement.dataset.tool;
    render();
    status.textContent = `${nameOf(state.open)} open.`;
    $('.open .files').focus({ preventScroll: true });
  });
  $('.kinds').addEventListener('click', (event) => {
    if (!event.target.dataset.kind) return;
    state.kind = event.target.dataset.kind;
    render();
  });
  // The opening move: one column unfolds, which shows that the others can.
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  setTimeout(() => {
    if (state.open) return;
    state.open = 'grok';
    render();
  }, still ? 0 : 900);
}

start().catch(() => {
  $('.kinds').hidden = true;
  $('#version').textContent = 'The interactive files did not load. Reload the page to try again.';
});
