import { mount } from "svelte";
import "./lib/core/boot.js";
import App from "./App.svelte";
import { startGridAnchor } from "./lib/anchor.js";
import { needsDict, loadDict } from "./lib/i18n/lang.js";

function start() {
  mount(App, { target: document.getElementById("root") });
  startGridAnchor();
}
// 한국어가 아니면 번역 사전을 받은 뒤 화면을 띄운다 (예전과 같은 순서)
const w = needsDict() ? loadDict() : null;
w ? w.then(start) : start();
