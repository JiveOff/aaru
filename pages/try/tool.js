// A whole tool for Aaru: asks for access, checks that it is the same Aaru, then reads.
// Protocol: docs/http.md and docs/websocket.md.

const port = Number(new URLSearchParams(location.search).get("port")) || 22780;
const AARU = `http://127.0.0.1:${port}`;
const TOOL = {
  name: "Aaru's test page",
  description: "Shows what a tool gets once you allow it.",
};
const PATHS = ["/", "/state", "/fight", "/fights", "/characters", "/items", "/wishes", "/achievements", "/exploration"];
const SAVED = "aaru-access";

const $ = (id) => document.getElementById(id);
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const say = (text) => ($("status").textContent = text);

/** What the player can do about it. */
class Problem extends Error {}

/** "granted", "denied", "prompt", or undefined where the browser does not tell. */
async function permission() {
  for (const name of ["loopback-network", "local-network-access"]) {
    try {
      return (await navigator.permissions.query({ name })).state;
    } catch {
      // Not known by this browser.
    }
  }
}

async function ask(path, options) {
  try {
    return await fetch(AARU + path, options);
  } catch {
    // Still "prompt" when the question was closed without an answer.
    if (["denied", "prompt"].includes(await permission())) {
      throw new Problem("Your browser has not let this page reach your computer. Allow it when it asks, or from the icon beside the address, then try again.");
    }
    throw new Problem("No answer. Is Aaru open, with its tools on (Settings, Tools)? Safari cannot reach it: use Chrome, Edge or Firefox.");
  }
}

const bearer = (token) => ({ headers: { Authorization: `Bearer ${token}` } });

async function askAccess() {
  const answer = await ask("/access", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(TOOL),
  });
  if (answer.status === 405 || answer.status === 401) {
    throw new Problem("This version of Aaru is too old: 0.1.7 is needed.");
  }
  const asked = await answer.json();
  if (answer.status === 429) {
    throw new Problem(`Aaru does not take requests for now. Try again in ${Math.ceil(asked.retry_after / 60)} min.`);
  }
  if (!answer.ok) {
    throw new Problem(`Aaru refused the request: ${asked.error}.`);
  }
  say("Open Aaru, check that the code is the same, and allow the access.");
  $("code").textContent = asked.code;
  $("code").hidden = false;
  for (;;) {
    await wait(1000);
    const answer = await ask("/access", bearer(asked.request));
    if (answer.status === 404) {
      throw new Problem("The request has expired.");
    }
    const { status, key, identity } = await answer.json();
    if (status === "denied") {
      throw new Problem("You refused the access in Aaru.");
    }
    if (status === "allowed") {
      return { key, identity };
    }
  }
}

const bytes = (text) =>
  Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));

/** Before giving the key: another program could answer while Aaru is closed. */
async function isSame({ identity }) {
  if (!identity) {
    return true;
  }
  const challenge = crypto.randomUUID();
  const answer = await ask(`/identity?id=${identity}&challenge=${challenge}`);
  if (!answer.ok) {
    return false;
  }
  const { signature } = await answer.json();
  const key = await crypto.subtle.importKey("raw", bytes(identity), "Ed25519", false, ["verify"]);
  const signed = new TextEncoder().encode(`aaru-identity-v1\n${identity}\n${challenge}`);
  return crypto.subtle.verify("Ed25519", key, bytes(signature), signed);
}

function row(table, name, result, kind = "") {
  const line = table.insertRow();
  line.insertCell().textContent = name;
  const cell = line.insertCell();
  cell.textContent = result;
  cell.className = kind;
}

const round = (number) => Math.round(number).toLocaleString("en");

function show(message) {
  if (message.type === "state") {
    const place = message.place ? [message.place.name, message.place.area].filter(Boolean).join(", ") : "";
    $("place").textContent = place || `The game is not connected (${message.status}).`;
  }
  if (message.type === "fight") {
    $("dps").textContent = `${round(message.dps)} DPS`;
    const team = message.characters.map((character) => {
      const line = document.createElement("li");
      for (const text of [character.name, round(character.damage)]) {
        line.append(Object.assign(document.createElement("span"), { textContent: text }));
      }
      return line;
    });
    $("team").replaceChildren(...team);
  }
}

/** How much there is, without showing the account on a screen that may be shared. */
function summary(path, data) {
  if (path === "/") {
    return `Aaru ${data.app_version}`;
  }
  const list = Object.values(data).find(Array.isArray);
  return ["/state", "/fight"].includes(path) || !list ? "received" : `${list.length} received`;
}

async function read(key) {
  $("answers").replaceChildren();
  $("asked").hidden = false;
  for (const path of PATHS) {
    const answer = await ask(path, bearer(key));
    if (answer.status === 401) {
      return false;
    }
    const text = answer.ok ? summary(path, await answer.json()) : "not known yet";
    row($("answers"), path, text, answer.ok ? "good" : "");
  }
  return true;
}

let socket;

function listen(key) {
  socket = new WebSocket(`ws://127.0.0.1:${port}/?key=${key}`);
  socket.onopen = () => ($("live").hidden = false);
  socket.onmessage = ({ data }) => show(JSON.parse(data));
  socket.onclose = () => stop("Aaru closed the connection: it was closed, or the access was taken back.");
}

function stop(why) {
  if (socket) {
    socket.onclose = null;
    socket.close();
    socket = undefined;
  }
  $("live").hidden = $("asked").hidden = $("code").hidden = true;
  $("ask").hidden = false;
  $("ask").disabled = false;
  $("forget").hidden = !localStorage.getItem(SAVED);
  say(why);
}

async function connect() {
  $("ask").disabled = true;
  say("Looking for Aaru. Your browser may ask whether this page can reach your computer: allow it.");
  try {
    let access = JSON.parse(localStorage.getItem(SAVED));
    if (access && !(await isSame(access))) {
      localStorage.removeItem(SAVED);
      throw new Problem("The access was taken back, or this is not the same Aaru. Connect again to ask for a new one.");
    }
    if (!access) {
      access = await askAccess();
      localStorage.setItem(SAVED, JSON.stringify(access));
    }
    $("code").hidden = true;
    if (!(await read(access.key))) {
      localStorage.removeItem(SAVED);
      throw new Problem("The access was taken back. Connect again to ask for a new one.");
    }
    listen(access.key);
    say("Connected. You can take the access back in Aaru: Settings, Tools.");
    $("ask").hidden = true;
    $("forget").hidden = false;
  } catch (error) {
    stop(error instanceof Problem ? error.message : `Unexpected: ${error.message}`);
  }
}

/** Whether the WebSocket opens without a key. */
const opens = (address) =>
  new Promise((done) => {
    const socket = new WebSocket(address);
    socket.onopen = () => {
      socket.close();
      done(true);
    };
    socket.onerror = () => done(false);
  });

async function check() {
  $("check").disabled = true;
  const table = $("refusals");
  table.replaceChildren();
  try {
    for (const path of PATHS) {
      const without = (await ask(path)).status;
      const wrong = (await ask(path, bearer("0".repeat(32)))).status;
      const refused = without === 401 && wrong === 401;
      row(table, path, refused ? "refused" : `answered ${without} and ${wrong}`, refused ? "good" : "bad");
    }
    const open = (await opens(`ws://127.0.0.1:${port}/`)) || (await opens(`ws://127.0.0.1:${port}/?key=${"0".repeat(32)}`));
    row(table, "WebSocket", open ? "opened" : "refused", open ? "bad" : "good");
  } catch (error) {
    row(table, error.message, "");
  }
  $("check").disabled = false;
}

$("ask").onclick = connect;
$("check").onclick = check;
$("forget").onclick = () => {
  localStorage.removeItem(SAVED);
  stop("Key forgotten by this page. Aaru still lists it, until you take it back there.");
};

// Without a click, only if the browser will not ask anything.
if (localStorage.getItem(SAVED) && (await permission()) === "granted") {
  connect();
}
