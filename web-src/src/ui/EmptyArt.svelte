<script>
  // 빈 화면: 화면 정중앙에 그림 + 회색 글씨. 모든 빈 화면(타임라인·폴더·앨범·즐겨찾기·태그·검색 결과 …)이 이것을 쓴다 (0.62.0)
  let { kind = "fav", text = "", sub = "" } = $props();
  const D = {
    fav: "M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z",
    new: "M6 3h12a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3z M9 7.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 1 0 0-3z M21 15l-5-5L5 21",
    tag: "M3 12V4h8l10 10-8 8L3 12z M7.5 7.3a1.2 1.2 0 1 0 0 2.4 1.2 1.2 0 1 0 0-2.4z",
    photo: "M6 3h12a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3z M9 7.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 1 0 0-3z M21 15l-5-5L5 21",
    folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
    album: "M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3z M5 17a3 3 0 0 1 3-3h11",
    search: "M11 4a7 7 0 1 0 0 14 7 7 0 1 0 0-14zM21 21l-4.3-4.3",
    rec: "M3 12a9 9 0 1 0 3-6.7L3 8 M3 3v5h5M12 7v5l3 2",
  };
</script>

<div class="gx-empty" role="status">
  <svg viewBox="0 0 24 24" width="72" height="72" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={D[kind] || D.fav} /></svg>
  <p>{text}</p>
  {#if sub}<small>{sub}</small>{/if}
</div>
