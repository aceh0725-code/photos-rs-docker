// 화면 글자 번역기. public/assets/i18n-p35.js 의 뒷부분을 옮긴 것이다. 동작은 같다.
// 사전 데이터는 web-src/data/i18n-dict.json 으로 나눴다 (D: 문장 사전, PH: 조각 사전). 값은 [English, 简体中文, 日本語] 순서다.
import { sh } from "../core/shared.js";
export function run(dict, lang, IDX, gal) {
  var D = dict.D, GD = (gal && gal.D) || {}, GR = ((gal && gal.R) || []).map(function (r) { return [new RegExp("^(?:" + r[0] + ")$", "s"), r]; });
  var LOC = { en: "en-US", zh: "zh-CN", ja: "ja-JP" }[lang];
  var MON = function (m, d, y, wd) { var o = { month: "short", day: "numeric", timeZone: "UTC" }; if (y) o.year = "numeric"; if (wd) o.weekday = "short"; return new Intl.DateTimeFormat(LOC, o).format(new Date(Date.UTC(y || 2001, m - 1, d))); };
  var MONY = function (y, m) { return new Intl.DateTimeFormat(LOC, { year: "numeric", month: "long", timeZone: "UTC" }).format(new Date(Date.UTC(y, m - 1, 1))); };
  var T = function (a, b, c) { return [a, b, c][IDX]; };
  var NUM = "([\\d,.]+)";
  var R = [
    [/^한 번에 (\d+)장까지 공유할 수 있어요\.$/, function (m) { return T("You can share up to " + m[1] + " photos at once.", "一次最多可分享 " + m[1] + " 张。", "一度に共有できるのは " + m[1] + " 枚までです。"); }],
    [/^한 번에 최대 (\d+)장까지 선택돼요$/, function (m) { return T("Up to " + m[1] + " photos can be selected at once", "一次最多可选择 " + m[1] + " 张", "一度に最大 " + m[1] + " 枚まで選択できます"); }],
    [/^(\d{4})년 (\d{1,2})월 (\d{1,2})일 ([월화수목금토일])요일$/, function (m) { return MON(+m[2], +m[3], +m[1], m[4]); }],
    [/^(?:(\d{4})년 )?(\d{1,2})월 (\d{1,2})일 \(([월화수목금토일])\)$/, function (m) { var y = +m[1] || new Date().getFullYear(), o = { month: "short", day: "numeric", weekday: "short", timeZone: "UTC" }; if (m[1]) o.year = "numeric"; return new Intl.DateTimeFormat(LOC, o).format(new Date(Date.UTC(y, +m[2] - 1, +m[3]))); }],   // 0.87.1: 타임라인 날짜 줄
    [/^(오전|오후) (\d{1,2}):(\d{2})$/, function (m) { var h = +m[2] % 12 + (m[1] === "오후" ? 12 : 0); return new Intl.DateTimeFormat(LOC, { hour: "numeric", minute: "2-digit", timeZone: "UTC" }).format(new Date(Date.UTC(2001, 0, 1, h, +m[3]))); }],
    [/^새 사진 (\d+)장$/, function (m) { return T(m[1] + (m[1] === "1" ? " new photo" : " new photos"), m[1] + " 张新照片", "新しい写真 " + m[1] + " 枚"); }],
    [/^([\d,]+)장 선택됨$/, function (m) { return T(m[1] + " selected", "已选 " + m[1] + " 张", m[1] + " 枚選択中"); }],
    [/^더 보기 \(([\d,]+) \/ ([\d,]+)\)$/, function (m) { return T("Show more (" + m[1] + " / " + m[2] + ")", "查看更多 (" + m[1] + " / " + m[2] + ")", "もっと見る (" + m[1] + " / " + m[2] + ")"); }],
    [/^링크를 받은 사람은 로그인 없이 "(.+)" 앨범을 볼 수 있어요\. 앨범에 사진을 더하거나 빼면 바로 반영돼요\.$/, function (m) { return T('Anyone with the link can view the album "' + m[1] + '" without signing in. Adding or removing photos is reflected right away.', "收到链接的人无需登录即可查看相册“" + m[1] + "”。添加或移除照片会立即生效。", "リンクを受け取った人はログインなしでアルバム「" + m[1] + "」を見られます。写真を追加・削除するとすぐに反映されます。"); }],
    [/^링크를 받은 사람은 로그인 없이 선택한 사진 ([\d,]+)장만 볼 수 있어요\.(?: \((\d+)장까지만 담겨요\))?$/, function (m) { var cap = m[2] ? T(" (only up to " + m[2] + " are included)", "(最多只包含 " + m[2] + " 张)", "(" + m[2] + " 枚までしか入りません)") : ""; return T("Anyone with the link can view only the " + m[1] + " selected photos without signing in." + cap, "收到链接的人无需登录,只能查看所选的 " + m[1] + " 张照片。" + cap, "リンクを受け取った人はログインなしで、選択した写真 " + m[1] + " 枚だけを見られます。" + cap); }],
    [/^(\d+)일 연속$/, function (m) { return T(m[1] + "-day streak", "连续 " + m[1] + " 天", m[1] + " 日連続"); }],
    [/^(\d+)일차$/, function (m) { return T("Day " + m[1], "第" + m[1] + "天", m[1] + "日目"); }],   // 0.88.12: 여행 경로 칩 (앱 0.21.23)
    [/^사진 ([\d,]+)장 · ([\d,]+)일$/, function (m) { return T(m[1] + (m[1] === "1" ? " photo" : " photos") + " · " + m[2] + (m[2] === "1" ? " day" : " days"), m[1] + "张照片 · " + m[2] + "天", "写真" + m[1] + "枚 · " + m[2] + "日間"); }],
    [/^(.+) 여행 사진$/, function (m) { return T(m[1] + " trip photos", m[1] + "旅行照片", m[1] + "旅行の写真"); }],   // 0.88.12: 여행 보기 단추·격자 제목 (앱 0.21.25)
    [/^(.+) 여행 (\d+)일차 사진$/, function (m) { return T(m[1] + " trip · Day " + m[2] + " photos", m[1] + "旅行第" + m[2] + "天照片", m[1] + "旅行" + m[2] + "日目の写真"); }],
    [/^여행 사진 ([\d,]+)장$/, function (m) { return T("trip · " + m[1] + " photos", "旅行照片" + m[1] + "张", "旅行の写真" + m[1] + "枚"); }],
    [/^여행 (\d+)일차 사진 ([\d,]+)장$/, function (m) { return T("trip · Day " + m[1] + " · " + m[2] + " photos", "旅行第" + m[1] + "天照片" + m[2] + "张", "旅行" + m[1] + "日目の写真" + m[2] + "枚"); }],
    [/^(.+) 외 (\d+)곳$/, function (m) { return T(m[1] + " +" + m[2] + " more", m[1] + "等" + m[2] + "处", m[1] + "ほか" + m[2] + "か所"); }],
    [/^여행을 찾는 중이에요$/, function () { return T("Looking for your trips", "正在查找你的旅行", "旅行を探しています"); }],
    [/^해외에서 머문 여행을 찾지 못했어요$/, function () { return T("Couldn't find any trips abroad", "没有找到出国旅行", "海外の旅行が見つかりませんでした"); }],
    [/^아래에서 여행을 골라 보세요$/, function () { return T("Pick a trip below", "请在下方选择一次旅行", "下から旅行を選んでください"); }],
    [/^([\d.]+)시간$/, function (m) { return T(m[1] + " h", m[1] + " 小时", m[1] + " 時間"); }],
    [/^(\d+)시간 (\d+)분$/, function (m) { return T(m[1] + " h " + m[2] + " min", m[1] + " 小时 " + m[2] + " 分", m[1] + " 時間 " + m[2] + " 分"); }],
    [/^(북위|남위) ([\d.]+)°$/, function (m) { var n = m[1] === "북위"; return T(m[2] + "° " + (n ? "N" : "S"), (n ? "北纬 " : "南纬 ") + m[2] + "°", (n ? "北緯 " : "南緯 ") + m[2] + "°"); }],
    [/^(새벽|오전|오후|저녁|밤) (\d+)시 (\d+)분$/, function (m) { var w = { "새벽": ["dawn", "凌晨", "明け方"], "오전": ["AM", "上午", "午前"], "오후": ["PM", "下午", "午後"], "저녁": ["evening", "傍晚", "夕方"], "밤": ["night", "夜晚", "夜"] }[m[1]][IDX]; return IDX === 0 ? m[2] + ":" + m[3] + " " + w : w + " " + m[2] + (IDX === 1 ? " 点 " : " 時 ") + m[3] + (IDX === 1 ? " 分" : " 分"); }],
    [/^(\d+)번의 해에 찍은 ([\d,]+)장$/, function (m) { return T(m[2] + " photos across " + m[1] + " year(s)", m[1] + " 个年份共 " + m[2] + " 张", m[1] + " 年分 " + m[2] + " 枚"); }],
    [/^지금 고도 ([\d,]+)m — 기록\(([\d,]+)m\)을 넘었어요$/, function (m) { return T("Altitude " + m[1] + " m — beats your record (" + m[2] + " m)", "当前海拔 " + m[1] + " 米 — 超过记录(" + m[2] + " 米)", "現在の標高 " + m[1] + " m — 記録(" + m[2] + " m)を超えました"); }],
    [/^집에서 ([\d,]+)km — 가장 멀리 온 기록\(([\d,]+)km\)을 넘었어요$/, function (m) { return T(m[1] + " km from home — beats your farthest record (" + m[2] + " km)", "距家 " + m[1] + " 公里 — 超过最远记录(" + m[2] + " 公里)", "自宅から " + m[1] + " km — 最遠記録(" + m[2] + " km)を超えました"); }],
    [new RegExp("^" + NUM + "장$"), function (m) { return T(m[1] + (m[1] === "1" ? " photo" : " photos"), m[1] + "张", m[1] + "枚"); }],
    [new RegExp("^" + NUM + "개$"), function (m) { return T(m[1] + (m[1] === "1" ? " item" : " items"), m[1] + "个", m[1] + "件"); }],
    [new RegExp("^" + NUM + "곳$"), function (m) { return T(m[1] + " places", m[1] + "处", m[1] + "か所"); }],
    [new RegExp("^사진 " + NUM + "$"), function (m) { return T(m[1] + " photos", m[1] + " 张照片", "写真 " + m[1]); }],
    [new RegExp("^동영상 " + NUM + "$"), function (m) { return T(m[1] + " videos", m[1] + " 个视频", "動画 " + m[1]); }],
    [new RegExp("^폴더 " + NUM + "$"), function (m) { return T(m[1] + " folders", m[1] + " 个文件夹", "フォルダ " + m[1]); }],
    [new RegExp("^도시 " + NUM + "곳$"), function (m) { return T(m[1] + " cities", m[1] + " 座城市", "都市 " + m[1]); }],
    [new RegExp("^가 본 나라 " + NUM + "곳$"), function (m) { return T(m[1] + " countries visited", "到访 " + m[1] + " 个国家", "訪問 " + m[1] + " か国"); }],
    [new RegExp("^가 본 도시 " + NUM + "곳$"), function (m) { return T(m[1] + " cities visited", "到访 " + m[1] + " 座城市", "訪問 " + m[1] + " 都市"); }],
    [new RegExp("^" + NUM + "개국 중 " + NUM + "개국$"), function (m) { return T(m[2] + " of " + m[1] + " countries", m[1] + " 个国家中的 " + m[2] + " 个", m[1] + " か国中 " + m[2] + " か国"); }],
    [new RegExp("^전 세계 $"), function () { return T("Worldwide ", "全球 ", "世界 "); }],
    [new RegExp("^하위 포함 " + NUM + "개$"), function (m) { return T("Incl. subfolders " + m[1], "含子文件夹 " + m[1] + " 个", "サブフォルダ含む " + m[1] + " 件"); }],
    [new RegExp("^" + NUM + "개 선택$"), function (m) { return T(m[1] + " selected", "已选 " + m[1] + " 个", m[1] + " 件選択"); }],
    [new RegExp("^" + NUM + "개의 기록$"), function (m) { return T(m[1] + " records", m[1] + " 条记录", m[1] + " 件の記録"); }],
    [/^(\d+)년 전 오늘$/, function (m) { return T(m[1] + " years ago today", m[1] + " 年前的今天", m[1] + " 年前の今日"); }],
    [/^(\d{4})년 (\d{1,2})월 (\d{1,2})일(?: ([월화수목금토일]))?$/, function (m) { return MON(+m[2], +m[3], +m[1], m[4]); }],
    [/^(\d{4})년 (\d{1,2})월$/, function (m) { return MONY(+m[1], +m[2]); }],
    [/^(\d{1,2})월 (\d{1,2})일$/, function (m) { return MON(+m[1], +m[2]); }],
    [/^(\d{4})년$/, function (m) { return m[1]; }],
    [/^(\d{4})년 방문$/, function (m) { return T("Visited " + m[1], m[1] + " 年到访", m[1] + " 年に訪問"); }],
    [/^처음 (.+)$/, function (m) { return T("First: ", "首次: ", "初訪問: ") + tr(m[1]); }],
    [/^발자취 (.+)$/, function (m) { return T("Footprint ", "足迹 ", "足跡 ") + m[1]; }],
    [/^폴더 (\d+) • 파일 (\d+)$/, function (m) { return T("Folders ", "文件夹 ", "フォルダ ") + m[1] + " \u2022 " + T("Files ", "文件 ", "ファイル ") + m[2]; }],
    [/^직접 (.+)$/, function (m) { return T("Direct ", "直属 ", "直下 ") + tr(m[1]); }],
    [/^(.+)님의 앨범$/, function (m) { return T(m[1] + "'s album", m[1] + " 的相册", m[1] + " さんのアルバム"); }],
    [/^버전 (.+)$/, function (m) { return T("Version ", "版本 ", "バージョン ") + m[1]; }],
    [/^'(.+)'에 맞는 폴더나 파일이 없어요$/, function (m) { return T("No folders or files match '" + m[1] + "'", "没有与“" + m[1] + "”匹配的文件夹或文件", "「" + m[1] + "」に一致するフォルダやファイルはありません"); }],
    [/^앨범에서 (\d+)개를 뺐어요\. 원본 파일은 그대로예요$/, function (m) { return T("Removed " + m[1] + " from the album. Originals are untouched", "已从相册移除 " + m[1] + " 个,原文件保持不变", "アルバムから " + m[1] + " 件を外しました。元のファイルはそのままです"); }],
    [/^'(.+)' 앨범에 추가했어요$/, function (m) { return T("Added to '" + m[1] + "'", "已添加到“" + m[1] + "”相册", "「" + m[1] + "」アルバムに追加しました"); }],
    [new RegExp("^" + NUM + "장을 '(.+)' 앨범에 추가했어요$"), function (m) { return T("Added " + m[1] + " photos to '" + m[2] + "'", "已将 " + m[1] + " 张添加到“" + m[2] + "”相册", m[1] + " 枚を「" + m[2] + "」アルバムに追加しました"); }],
    [/^도시 경계 받는 중 (\d+)\/(\d+)…$/, function (m) { return T("Getting city boundaries " + m[1] + "/" + m[2] + "…", "正在获取城市边界 " + m[1] + "/" + m[2] + "…", "都市の境界を取得中 " + m[1] + "/" + m[2] + "…"); }],
    [/^(\d+)초$/, function (m) { return T(m[1] + " s", m[1] + " 秒", m[1] + " 秒"); }],
    [/^(\d+)분$/, function (m) { return T(m[1] + " min", m[1] + " 分钟", m[1] + " 分"); }],
    [/^(\d+)분 (\d+)초$/, function (m) { return T(m[1] + " min " + m[2] + " s", m[1] + " 分 " + m[2] + " 秒", m[1] + " 分 " + m[2] + " 秒"); }],
    [/^생성 중 • (\d+)%$/, function (m) { return T("Generating • " + m[1] + "%", "生成中 • " + m[1] + "%", "作成中 • " + m[1] + "%"); }],
    [new RegExp("^남은 사진 " + NUM + "장$"), function (m) { return T(m[1] + " photos left", "剩余 " + m[1] + " 张", "残り " + m[1] + " 枚"); }],
    [new RegExp("^" + NUM + " / " + NUM + "장$"), function (m) { return T(m[1] + " / " + m[2], m[1] + " / " + m[2] + " 张", m[1] + " / " + m[2] + " 枚"); }]
  ];
  var PH = dict.PH, PK = Object.keys(PH).sort(function (a, b) { return b.length - a.length; });
  function fb(t) {
    var o = t.replace(/(\d[\d,]*)\s?(장|개|회|번째)(?:을|를|은|는|만)?/g, function (_, n, u) {
      return " " + (u === "장" ? T(n + (n === "1" ? " photo" : " photos"), n + " 张", n + " 枚") : u === "개" ? T(n + (n === "1" ? " item" : " items"), n + " 个", n + " 件") : u === "회" ? T(n + (n === "1" ? " view" : " views"), n + " 次", n + " 回") : T("#" + n, "第 " + n, n + " 番目")) + " ";
    });
    var ch = o !== t;
    for (var i = 0; i < PK.length; i++) { if (o.indexOf(PK[i]) >= 0) { o = o.split(PK[i]).join(" " + PH[PK[i]][IDX] + " "); ch = true; } }
    if (!ch || /[가-힣]/.test(o)) return null;
    return o.replace(/\s+/g, " ").replace(/ ([,.)·:])/g, "$1").replace(/\( /g, "(").trim();
  }
  var SKIP = ".fx-name,.fx-path,.ax-ttl b,[data-nt],script,style,textarea,input";
  function tr(s) {
    var t = s.trim(); if (!t || !/[가-힣]/.test(t)) return s;
    var m = GD[t] || D[t]; if (m && m[IDX]) return s.replace(t, m[IDX]);   // 앱처럼 앱 전용 사전이 먼저
    if (t.indexOf(" · ") > 0) { var parts = t.split(" · "), out = [], ch = false; for (var i = 0; i < parts.length; i++) { var q = tr(parts[i]); if (q !== parts[i]) ch = true; out.push(q); } if (ch) return s.replace(t, out.join(" · ")); }
    if (t.indexOf(" ~ ") > 0) { var p2 = t.split(" ~ "), o2 = p2.map(tr); if (o2.join() !== p2.join()) return s.replace(t, o2.join(" ~ ")); }
    for (var k = 0; k < R.length; k++) { var r = R[k][0].exec(t); if (r) return s.replace(t, R[k][1](r)); }
    var half = null;   // 한글이 남는 번역은 더 맞는 규칙이 뒤에 있을 수 있어 미뤄 둔다
    for (var g = 0; g < GR.length; g++) { var gm = GR[g][0].exec(t); if (!gm) continue; var go = GR[g][1][IDX + 1].replace(/\$(\d)/g, function (_, d) { return tr(gm[+d] || ""); }); if (!/[가-힣]/.test(go)) return s.replace(t, go); half = half || go; }
    if (half) return s.replace(t, half);
    var f = fb(t); if (f) return s.replace(t, f);
    return s;
  }
  sh.gxTr = tr;
  var ATT = ["aria-label", "title", "placeholder", "alt"];
  function skip(el) { return el && el.closest && el.closest(SKIP); }
  function skipA(el) { return el && el.closest && el.closest("[data-nt],.fx-name,.fx-path"); }
  function node(n) {
    if (n.nodeType === 3) { var p = n.parentNode; if (p && !skip(p)) { var v = n.nodeValue, w = tr(v); if (w !== v) n.nodeValue = w; } return; }
    if (n.nodeType !== 1) return;
    if (!skipA(n)) for (var i = 0; i < ATT.length; i++) { var a = n.getAttribute && n.getAttribute(ATT[i]); if (a && /[가-힣]/.test(a)) { var b = tr(a); if (b !== a) n.setAttribute(ATT[i], b); } }
    if (skip(n)) return;
    for (var c = n.firstChild; c; c = c.nextSibling) node(c);
  }
  var mo = new MutationObserver(function (ms) {
    for (var i = 0; i < ms.length; i++) {
      var m = ms[i];
      if (m.type === "characterData") node(m.target);
      else if (m.type === "attributes") { var a = m.target.getAttribute(m.attributeName); if (a && /[가-힣]/.test(a)) { var b = tr(a); if (b !== a) m.target.setAttribute(m.attributeName, b); } }
      else for (var j = 0; j < m.addedNodes.length; j++) node(m.addedNodes[j]);
    }
  });
  function start() { node(document.body); mo.observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ATT }); document.title = tr(document.title); }
  if (document.body) start(); else document.addEventListener("DOMContentLoaded", start);
}
