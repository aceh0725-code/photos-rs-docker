(function () {
  var token = location.pathname.split("/").filter(Boolean).pop(), api = "/api/u/" + encodeURIComponent(token), pw = "", S = null;
  var $ = function (id) { return document.getElementById(id); }, EXT = /\.(jpe?g|png|gif|webp|heic|heif|avif|bmp|tiff?|dng|mp4|mov|m4v|mkv|avi|webm|3gp)$/i;
  var items = [], running = 0, toastT = 0;
  function toast(t) { var e = $("toast"); e.textContent = t; e.classList.add("on"); clearTimeout(toastT); toastT = setTimeout(function () { e.classList.remove("on"); }, 3400); }
  function fmt(n) { return n >= 1073741824 ? (n / 1073741824).toFixed(1) + " GB" : n >= 1048576 ? (n / 1048576).toFixed(1) + " MB" : Math.max(1, Math.round(n / 1024)) + " KB"; }
  function hdr(x) { if (pw) x.setRequestHeader("X-Upload-Password", pw); }
  function load() {
    var x = new XMLHttpRequest(); x.open("GET", api); hdr(x);
    x.onload = function () {
      if (x.status !== 200) { $("gone").hidden = false; $("gate").hidden = true; $("up").hidden = true; return; }
      S = JSON.parse(x.responseText);
      if (!S.unlocked) { $("gate").hidden = false; $("up").hidden = true; return; }
      $("gate").hidden = true; $("up").hidden = false;
      $("t").textContent = S.title || "사진 올리기"; document.title = $("t").textContent;
      $("sub").textContent = "“" + S.album + "” 앨범에 올려요";
      var d = new Date(S.expires_at), l = "파일당 최대 " + fmt(S.max_file_bytes) + " · 남은 용량 " + fmt(S.remaining_bytes) + (S.remaining_files != null ? " · 남은 개수 " + S.remaining_files + "개" : "") + " · " + d.getFullYear() + "." + (d.getMonth() + 1) + "." + d.getDate() + " 까지";
      $("lim").textContent = l; $("nostore").hidden = S.storage_ready !== false ? true : false;
    };
    x.onerror = function () { toast("연결할 수 없어요"); };
    x.send();
  }
  $("pwgo").onclick = function () {
    var v = $("pw").value; var x = new XMLHttpRequest(); x.open("POST", api + "/unlock"); x.setRequestHeader("Content-Type", "application/json");
    x.onload = function () { if (x.status === 200) { pw = v; $("pwerr").hidden = true; load(); } else { $("pwerr").hidden = false; if (x.status === 429) $("pwerr").textContent = "잠시 뒤에 다시 시도해 주세요"; else $("pwerr").textContent = "비밀번호가 맞지 않아요"; } };
    x.send(JSON.stringify({ password: v }));
  };
  $("pw").onkeydown = function (e) { if (e.key === "Enter") $("pwgo").click(); };
  function add(files) {
    var bad = [];
    Array.prototype.forEach.call(files, function (f) {
      if (!EXT.test(f.name)) { bad.push(f.name); return; }
      if (S && f.size > S.max_file_bytes) { bad.push(f.name + " (너무 커요)"); return; }
      items.push({ f: f, st: "wait", p: 0, msg: "" });
    });
    if (bad.length) toast(bad.length === 1 ? "올릴 수 없어서 제외했어요: " + bad[0] : "올릴 수 없는 파일 " + bad.length + "개는 제외했어요 (" + bad[0] + " 등)");
    draw(); pump();
  }
  function draw() {
    var ul = $("list"); ul.textContent = "";
    items.forEach(function (it) {
      var li = document.createElement("li"), n = document.createElement("span"), s = document.createElement("span"), st = document.createElement("span"), b = document.createElement("div");
      n.className = "n"; n.textContent = it.f.name; s.className = "s"; s.textContent = fmt(it.f.size);
      st.className = "st " + (it.st === "ok" ? "ok" : it.st === "fail" ? "err" : "");
      if (it.st === "fail") { st.textContent = it.msg + " "; var r = document.createElement("button"); r.className = "retry"; r.type = "button"; r.textContent = "다시"; r.onclick = function () { it.st = "wait"; it.p = 0; draw(); pump(); }; st.appendChild(r); }
      else st.textContent = it.st === "ok" ? "완료" : it.st === "run" ? Math.round(it.p * 100) + "%" : "대기";
      b.className = "bar"; var i = document.createElement("i"); i.style.width = (it.st === "ok" ? 100 : it.p * 100) + "%"; b.appendChild(i);
      li.appendChild(n); li.appendChild(st); li.appendChild(s); if (it.st === "run") li.appendChild(b); ul.appendChild(li);
    });
  }
  function pump() {
    while (running < 2) {
      var it = items.filter(function (x) { return x.st === "wait"; })[0]; if (!it) return;
      send(it);
    }
  }
  var MSG = { 413: "용량 초과", 415: "사진·동영상이 아니에요", 429: "잠시 뒤 다시", 403: "비밀번호 오류", 404: "링크 종료", 503: "아직 받을 수 없어요" };
  function send(it) {
    it.st = "run"; running++; draw();
    var x = new XMLHttpRequest(); x.open("PUT", api + "/file?name=" + encodeURIComponent(it.f.name)); hdr(x);
    x.upload.onprogress = function (e) { if (e.lengthComputable) { it.p = e.loaded / e.total; draw(); } };
    x.onload = function () {
      running--;
      if (x.status >= 200 && x.status < 300) { it.st = "ok"; it.p = 1; if (S) { S.remaining_bytes -= it.f.size; $("lim").textContent = $("lim").textContent.replace(/남은 용량 [^·]*/, "남은 용량 " + fmt(Math.max(0, S.remaining_bytes)) + " "); } }
      else { it.st = "fail"; it.msg = MSG[x.status] || "실패"; if (x.status === 503) $("nostore").hidden = false; if (x.status === 404) load(); }
      draw(); pump();
    };
    x.onerror = function () { running--; it.st = "fail"; it.msg = "연결 끊김"; draw(); pump(); };
    x.send(it.f);
  }
  var d = $("drop"), f = $("f");
  /* 0.79.0: 안드로이드 사진 선택 도구는 파일 이름을 번호로 바꾸고 모션포토를 잃을 수 있어 파일 선택 창을 쓴다. iOS 는 HEIC 를 그대로 받게 한다. */
  f.accept = /Android/i.test(navigator.userAgent || "") ? "*/*" : "image/*,video/*,image/heic,image/heif,.heic,.heif";
  d.onclick = function () { f.click(); }; d.onkeydown = function (e) { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); f.click(); } };
  f.onchange = function () { add(f.files); f.value = ""; };
  ["dragenter", "dragover"].forEach(function (n) { d.addEventListener(n, function (e) { e.preventDefault(); d.classList.add("on"); }); });
  ["dragleave", "drop"].forEach(function (n) { d.addEventListener(n, function (e) { e.preventDefault(); d.classList.remove("on"); }); });
  d.addEventListener("drop", function (e) { if (e.dataTransfer && e.dataTransfer.files) add(e.dataTransfer.files); });
  load();
})();
