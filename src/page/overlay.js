// Shows what Aaru draws, at the size of this page.
"use strict";

const overlay = document.getElementById("overlay");
const RETRY = 1000;
let socket;
let lost = false;

function connect() {
  const { innerWidth: width, innerHeight: height } = window;
  const mine = new WebSocket(`ws://${location.host}/frames?w=${width}&h=${height}`);
  socket = mine;
  mine.onopen = () => {
    // Aaru is back, maybe in a newer version.
    if (lost) location.reload();
  };
  mine.onmessage = ({ data }) => {
    if (socket !== mine) return;
    const next = document.createElement("template");
    next.innerHTML = data;
    follow(overlay, next.content);
  };
  mine.onclose = () => {
    if (socket !== mine) return;
    lost = true;
    overlay.replaceChildren();
    setTimeout(connect, RETRY);
  };
}

// Changes only what differs: an image put again would flicker.
function follow(now, next) {
  const wanted = [...next.childNodes];
  wanted.forEach((child, i) => {
    const current = now.childNodes[i];
    if (!current) {
      now.append(child);
    } else if (current.nodeName !== child.nodeName) {
      current.replaceWith(child);
    } else if (child.nodeType === Node.TEXT_NODE) {
      if (current.data !== child.data) current.data = child.data;
    } else {
      for (const name of ["style", "src"]) {
        const value = child.getAttribute(name);
        if (value !== null && current.getAttribute(name) !== value) {
          current.setAttribute(name, value);
        }
      }
      follow(current, child);
    }
  });
  while (now.childNodes.length > wanted.length) now.lastChild.remove();
}

let resized;
window.addEventListener("resize", () => {
  clearTimeout(resized);
  resized = setTimeout(() => {
    const old = socket;
    // While Aaru is away, the next attempt takes the new size anyway.
    if (old.readyState >= WebSocket.CLOSING) return;
    connect();
    old.close();
  }, 200);
});

connect();
