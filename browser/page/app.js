import init, { Api } from "./api.js";

const SAVED = "todo-axum-api";
const $ = (id) => document.getElementById(id);

const mistakes = [
  ["Empty title", "POST", "/todos", '{"title": "  "}'],
  ["Broken JSON", "POST", "/todos", '{"title": "Buy milk"'],
  ["Number as a title", "POST", "/todos", '{"title": 5}'],
  ["Misspelled field", "POST", "/todos", '{"titel": "Buy milk"}'],
  ["Todo that isn’t there", "GET", "/todos/9999"],
  ["Word as an id", "GET", "/todos/milk"],
  ["Too many at once", "GET", "/todos?limit=5000"],
  ["Delete the whole list", "DELETE", "/todos"],
];

let api;

// --- Keeping todos between visits ---

function open() {
  try {
    return new Api(localStorage.getItem(SAVED) ?? undefined);
  } catch {
    // Storage is blocked, or it holds something this version can't read.
    return new Api();
  }
}

function save() {
  try {
    localStorage.setItem(SAVED, api.snapshot());
  } catch {
    // Storage is blocked or full. The todos still last until the tab closes.
  }
}

// --- Talking to the API ---

/** Sends a request and shows both sides of it. */
async function send(method, path, body) {
  fillRequest(method, path, body);
  try {
    const { pathname, search } = new URL(path, "http://localhost");
    const started = performance.now();
    const answer = await api.send(method, pathname + search, takesBody(method) ? body : undefined);
    showAnswer(answer, performance.now() - started);
    save();
    await showTodos();
    return answer.status < 400;
  } catch {
    $("status").className = "bad";
    $("status").textContent = "That path isn’t a web address, so there was nothing to send.";
    $("answer").textContent = "";
    return false;
  }
}

const takesBody = (method) => method === "POST" || method === "PATCH";

function fillRequest(method, path, body) {
  $("method").value = method;
  $("path").value = path;
  $("body").value = body ?? "";
  $("body-field").hidden = !takesBody(method);
}

function showAnswer({ status, reason, body }, took) {
  $("status").className = status < 400 ? "good" : "bad";
  const speed = took < 1 ? "under 1 ms" : `${Math.round(took)} ms`;
  $("status").replaceChildren(element("strong", `${status} ${reason}`), ` in ${speed}`);
  $("answer").textContent = body ? JSON.stringify(JSON.parse(body), null, 2) : "(no body)";
}

/** Reads the whole list, a page at a time, through the API like any client. */
async function everyTodo() {
  const todos = [];
  let next = null;
  do {
    const path = `/todos?limit=100${next ? `&before=${next}` : ""}`;
    const page = JSON.parse((await api.send("GET", path)).body);
    todos.push(...page.todos);
    next = page.nextBefore;
  } while (next);
  return todos;
}

// --- Drawing the list ---

async function showTodos() {
  const todos = await everyTodo();
  const focused = document.activeElement?.id;
  $("list").replaceChildren(...todos.map(row));
  $("empty").hidden = todos.length > 0;
  $("reset").hidden = todos.length === 0;
  if (focused) $(focused)?.focus();
}

function row({ id, title, completed }) {
  const check = element("input");
  check.type = "checkbox";
  check.id = `todo-${id}`;
  check.checked = completed;
  check.onchange = () =>
    send("PATCH", `/todos/${id}`, JSON.stringify({ completed: check.checked }));

  const label = element("label", title);
  label.htmlFor = check.id;

  const remove = element("button", "Delete");
  remove.className = "quiet";
  remove.setAttribute("aria-label", `Delete ${title}`);
  remove.onclick = async () => {
    await send("DELETE", `/todos/${id}`);
    // The button that was pressed is gone, so the keyboard needs a new place.
    $("title").focus({ preventScroll: true });
  };

  const item = element("li");
  item.append(check, label, remove);
  return item;
}

function element(name, text = "") {
  const made = document.createElement(name);
  made.textContent = text;
  return made;
}

// --- Buttons and forms ---

$("add").onsubmit = async (event) => {
  event.preventDefault();
  const added = await send("POST", "/todos", JSON.stringify({ title: $("title").value }));
  if (added) $("title").value = "";
};

$("request").onsubmit = (event) => {
  event.preventDefault();
  send($("method").value, $("path").value, $("body").value);
};

$("method").onchange = () => {
  const method = $("method").value;
  $("body-field").hidden = !takesBody(method);
  if (method === "POST" && !$("body").value) $("body").value = '{"title": "Buy milk"}';
  if (method === "PATCH" && !$("body").value) $("body").value = '{"completed": true}';
};

$("reset").onclick = () => {
  if (!confirm("Delete every todo in this browser?")) return;
  api = new Api();
  save();
  send("GET", "/todos");
};

for (const [name, method, path, body] of mistakes) {
  const button = element("button", name);
  button.onclick = async () => {
    await send(method, path, body);
    // On a phone the answer is further up the page.
    $("wire-title").scrollIntoView({ block: "nearest" });
  };
  $("mistakes").append(button);
}

try {
  await init();
  api = open();
  await send("GET", "/todos");
  document.body.classList.add("ready");
} catch {
  $("status").className = "bad";
  $("status").textContent = "The API didn’t load. This page needs a browser with WebAssembly.";
}
