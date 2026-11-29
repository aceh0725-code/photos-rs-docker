// 제목줄 접기: 폴더·앨범·발견도 아래로 내리면 위 제목줄을 접고 올리면 다시 보인다.
// public/assets/hs-p35.js 를 모듈로 옮긴 것이다. 동작은 같고, 불러오는 순서만 boot.js 가 정한다.
/* 0.40.7: 타임라인 말고 다른 메뉴(발견·폴더·앨범)도 아래로 내리면 위 제목줄을 접고, 올리면 다시 보인다.
   스크롤할 수 없을 만큼 짧은 화면에서는 아무것도 하지 않는다. html.gx-hidden 한 줄로 켜고 끈다 (CSS 는 skin-p35.css). */
var de = document.documentElement, last = new WeakMap();
/* 제목줄이 접히고 펴질 때 .fx-root 의 위 여백이 바뀌어 스크롤 영역 윗변이 움직인다. 그만큼 scrollTop 을 맞춰 내용이 튀지 않게 한다. */
function set(on, el, root) {
  if (de.classList.contains("gx-hidden") === on) return;
  if (!el || !root) { de.classList.toggle("gx-hidden", on); return; }
  var t = root.style.transition, b = el.getBoundingClientRect().top, y = el.scrollTop, k = el.firstElementChild, kb = k && k.getBoundingClientRect().top;
  root.style.transition = "none"; de.classList.toggle("gx-hidden", on);
  var d = el.getBoundingClientRect().top - b;
  if (d) { el.scrollTop = Math.max(0, y + d); last.set(el, el.scrollTop); }
  void root.offsetHeight; root.style.transition = t;
  /* 맨 위 근처에서는 scrollTop 을 못 맞춰 내용이 제목줄 높이만큼 순간이동했다. 남은 만큼을 제목줄과 같은 곡선·시간으로 transform 만 써서 이어 붙인다. */
  var r = k && kb - k.getBoundingClientRect().top;
  if (r && Math.abs(r) > 1 && k.animate && !matchMedia("(prefers-reduced-motion: reduce)").matches)
    k.animate([{ transform: "translateY(" + r + "px)" }, { transform: "none" }], { duration: 280, easing: "cubic-bezier(.2,.8,.2,1)" });
}
document.addEventListener("scroll", function (e) {
  var el = e.target; if (!el || el.nodeType !== 1 || !el.closest) return;
  if (el.closest(".rc-detail")) return;
  var root = el.closest(".fx-root,.ax-root"); if (!root || !el.matches("[data-fx-body],.fx-body,.ax-body,.fx-files")) return;
  if (el.scrollHeight - el.clientHeight < 140) { set(false, el, root); return; }
  var y = el.scrollTop, p = last.get(el); last.set(el, y);
  if (p == null) return;
  if (y < 24) set(false, el, root); else if (y - p > 10) set(true, el, root); else if (y - p < -10) set(false, el, root);
}, true);
document.addEventListener("click", function (e) { if (e.target.closest && e.target.closest(".gx-tab,.gx-brand")) { if (!document.querySelector(".rc-detail")) set(false); } }, true);
