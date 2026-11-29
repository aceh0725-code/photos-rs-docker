(async function () {
  var m = document.getElementById("m"), all = /[?&]all=1/.test(location.search);
  try { var rs = await navigator.serviceWorker.getRegistrations(); await Promise.all(rs.map(function (x) { return x.unregister(); })); } catch (e) {}
  try { var ks = await caches.keys(); await Promise.all(ks.filter(function (k) { return all || k !== "gallery-thumbs"; }).map(function (k) { return caches.delete(k); })); } catch (e) {}
  m.innerHTML = "끝났습니다. 잠시 뒤 앱으로 이동합니다. 이동하지 않으면 <a href=\"/?_u=" + Date.now() + "\">여기</a>를 누르세요.";
  setTimeout(function () { location.replace("/?_u=" + Date.now()); }, 1200);
})();
