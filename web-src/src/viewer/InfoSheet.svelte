<script>
  import { sh } from "../lib/core/shared.js";
  // Photo / video info sheet (the bottom sheet of the full-screen viewer).
  import Icon from "../ui/Icon.svelte";
  import MxMini from "../map/MxMini.svelte";
  import RegionName from "../ui/RegionName.svelte";
  import { axApi } from "../lib/core/albums.js";
  import { BX_TSRC, dateTimeText, bxBps, bxChan, bxCodec, bxDevSrc, bxDur, bxFps, bxPhone, bxSize, bxShutter } from "../lib/core/info.js";
  import { gxAb } from "../lib/core/media.js";

  let { it, cur2, nbw, l, info, tick, sheet, tall, mapOn, rawOpen, ic, shRef, sbRef, onClose, onRaw, refresh, say } = $props();

  const I = $derived.by(() => {
    const I0 = info || {};
    return (I0.width && I0.height) || !it.width || !it.height ? I0 : { ...I0, width: it.width, height: it.height };
  });
  const isVideo = $derived(it.type === "video");
  const V0 = $derived((isVideo && I.video && I.video.data) || {});
  const la = $derived(I.lat != null ? I.lat : V0.latitude);
  const lo2 = $derived(I.lon != null ? I.lon : V0.longitude);
  const ext = $derived((I.filename || "").split(".").pop().toUpperCase());
  const sz = $derived(bxSize(I.size)[0]);
  const mp2 = $derived(I.width && I.height ? ((I.width * I.height) / 1e6).toFixed(1) : null);
  const hasExp = $derived(I.iso || I.aperture || I.shutter || I.focal);
  const hasCam = $derived(I.camera || I.lens || hasExp);
  const hasGps = $derived(la != null && lo2 != null);
  const parts = $derived(dateTimeText(I.taken_at || it.taken_at, l).split(" "));
  const showMap = $derived(hasGps && (cur2 || nbw) && mapOn);
  const coText = $derived(hasGps ? `${la.toFixed(5)}, ${lo2.toFixed(5)}` : "");

  function openMap() {
    sh.gxGoMap ? sh.gxGoMap(la, lo2) : say("지도를 열 수 없어요");
  }
  function copyCo() {
    try {
      navigator.clipboard.writeText(coText), say("좌표를 복사했어요");
    } catch {
      say("복사하지 못했어요");
    }
  }

  // 클릭하면 폴더 보기로 이동하는 폴더 경로
  const folderText = $derived((I.folder || "").split("/").join(" / "));
  const folderLink = $derived(!!(I.folder_id && sh.gxGoFolder));

  // 태그 칩 (사진 파일에 들어 있는 태그 포함)
  const tagList = $derived.by(() => {
    tick;
    return (sh.gxTg && sh.gxTg[it.id]) || I.tags || [];
  });
  const embTags = $derived((I.embedded_tags || []).filter((n) => !tagList.includes(n)));

  // 동영상 정보 카드 아이콘 (0.71.0)
  const VP = {
    film: "M4 4h16v16H4zM8 4v16M16 4v16M4 8h4M4 12h4M4 16h4M16 8h4M16 12h4M16 16h4",
    clock: "M12 7v5l3 2M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z",
    fps: "M3 12a9 9 0 0 1 18 0M12 12l4-4M7 17h10",
    chip: "M7 7h10v10H7zM9 3v4M15 3v4M9 17v4M15 17v4M3 9h4M3 15h4M17 9h4M17 15h4",
    audio: "M4 10v4h4l5 4V6L8 10zM16 9a4 4 0 0 1 0 6M18.5 6.5a8 8 0 0 1 0 11",
  };
  // 동영상 상세
  const VS = $derived.by(() => {
    if (!isVideo) return null;
    const V = I.video || { status: "pending" },
      D = V.data || {},
      vd = D.video || {},
      au = D.audio || {},
      dv = D.device || {},
      st = D.settings || {},
      ct = D.container || {},
      ok = V.status === "completed" || V.status === "partial",
      vsz = bxSize(I.size || D.size_bytes)[0],
      dw = vd.display_width || I.width,
      dh2 = vd.display_height || I.height,
      vmp = dw && dh2 ? ((dw * dh2) / 1e6).toFixed(1) : null;
    let when = null;
    if (D.captured_at) {
      when = dateTimeText(D.captured_at, l);
      D.timezone_status === "offset" && (when += " (촬영지 시간대 기준 UTC로 환산)");
    } else if (D.captured_at_raw) when = D.captured_at_raw.replace("T", " ") + " (시간대 정보가 없어 확정할 수 없음)";
    const note = {
      pending: "동영상 상세 정보를 분석하는 중이에요. 잠시 뒤 다시 열어 보세요.",
      failed: "이 동영상은 분석하지 못했어요" + (V.error ? ` (${V.error})` : ""),
      unsupported: "이 동영상 형식은 분석할 수 없어요" + (V.error ? ` (${V.error})` : ""),
      processing: "동영상 상세 정보를 분석하는 중이에요.",
    }[V.status];
    const rk = V.rawTags
      ? [
          ...Object.entries(V.rawTags.format || {}).map(([k, v]) => ["format \xB7 " + k, v]),
          ...(V.rawTags.streams || []).flatMap((s) => Object.entries(s.tags || {}).map(([k, v]) => [`${s.type || "stream"} #${s.index} \xB7 ${k}`, v])),
          ...((V.rawTags.device_probe || {}).boxes || []).map((x) => ["파일 구조", x]),
          ...((V.rawTags.device_probe || {}).strings || []).map((x) => ["파일 안 문자열", x]),
        ]
      : [];
    const hasExpV = st.iso != null || st.aperture != null || st.shutter || st.focal_length_35mm != null,
      hdrV = vd.dolby_vision ? "Dolby Vision" : vd.hdr && vd.hdr !== "SDR" ? vd.hdr : null,
      codecV = (vd.codec && (vd.codec.display || vd.codec.name)) || null,
      wV = Math.max(dw || 0, dh2 || 0),
      qV = wV >= 3800 ? "4K" : wV >= 2500 ? "QHD" : wV >= 1900 ? "FHD" : wV >= 1200 ? "HD" : null,
      fpsV = vd.frame_rate != null ? Math.round(vd.frame_rate) + "fps" : null;
    const camName = bxPhone(dv) || I.camera || (V.guess && bxPhone(V.guess)) || "카메라 정보 없음";
    const lens = dv.lens_model ? dv.lens_model : null;
    const guess = !dv.lens_model && !bxPhone(dv) && !I.camera && V.guess && bxPhone(V.guess) ? `추정: 같은 폴더·같은 시간대 사진 ${V.guess.photos || ""}장의 카메라` : null;
    const dur2 = bxDur(D.duration_seconds != null ? D.duration_seconds : I.duration) || "-";
    const audioC = au.codec && (au.codec.display || au.codec.name) ? au.codec.display || au.codec.name : null;
    // 자세히 보기 칸: [제목, [[이름, 값], ...] (값이 비면 "정보 없음", 이름이 null 이면 건너뜀)]
    const boxes = [
      [
        "촬영 상세",
        [
          ["촬영 시각", when],
          ["시각 출처", D.captured_at_source ? BX_TSRC[D.captured_at_source] || D.captured_at_source : null],
          ["기기 정보 출처", bxDevSrc(dv)],
          ["펌웨어", dv.firmware],
          ["촬영 앱·소프트웨어", dv.recording_software],
          ["인코더", dv.encoder],
          ["노출 보정", st.exposure_bias != null ? (st.exposure_bias > 0 ? "+" : "") + +st.exposure_bias.toFixed(2) + " EV" : null],
          ["색온도", st.color_temperature != null ? st.color_temperature + " K" : null],
          ...(st.source ? [["촬영 설정 출처", st.source]] : []),
          ...(D.location_source ? [["위치 출처", D.location_source]] : []),
          ["고도", D.altitude != null ? Math.round(D.altitude) + " m" : null],
        ],
      ],
      [
        "영상 상세",
        [
          ["비디오 코덱", bxCodec(vd.codec)],
          ["프레임률", bxFps(vd.frame_rate)],
          ["HDR", vd.dolby_vision ? "Dolby Vision" : vd.hdr || (vd.color_transfer ? "SDR" : null)],
          ["회전", vd.rotation != null ? vd.rotation + "\xB0" : null],
          ["소리", D.has_audio === false ? "없음 (무음 영상)" : D.has_audio === true ? "있음" : null],
        ],
      ],
      [
        "오디오 정보",
        D.has_audio === false
          ? [["오디오", "없음 (무음 영상)"]]
          : [
              ["오디오 코덱", bxCodec(au.codec)],
              ["샘플레이트", au.sample_rate != null ? au.sample_rate / 1e3 + " kHz" : null],
              ["채널", bxChan(au.channels, au.channel_layout)],
              ["비트레이트", bxBps(au.bit_rate)],
              ["언어", au.language],
              ["오디오 스트림", D.audio_stream_count != null && ok ? D.audio_stream_count + "개" : null],
            ],
      ],
      [
        "파일 상세",
        [
          ["컨테이너", ct.label ? ct.label + (ct.brand ? ` (${String(ct.brand).trim()})` : "") : null],
          ["전체 비트레이트", bxBps(D.bit_rate)],
          ["파일 수정 시각", I.modified_at ? dateTimeText(I.modified_at, l) : null],
          [
            "메타데이터",
            { completed: "분석 완료", partial: "일부만 분석됨", pending: "분석 대기", failed: "분석 실패", unsupported: "분석 불가" }[V.status] || V.status,
          ],
        ],
      ],
    ];
    return {
      note, st, hasExpV, camName, lens, guess, dw, dh2, vmp, qV, fpsV, dur2, vsz, hdrV, codecV, audioC,
      mute: D.has_audio === false,
      boxes, rk,
    };
  });

  // 동영상: 있는 값만 그룹에 보인다 (해상도·재생 시간·프레임레이트·코덱은 서로 독립)
  const hasRes = $derived(!!(VS && VS.dw && VS.dh2));
  const hasDur = $derived(!!(VS && VS.dur2 && VS.dur2 !== "-"));
  const nPlay = $derived(VS ? (hasRes ? 1 : 0) + (hasDur ? 1 : 0) + (VS.fpsV ? 1 : 0) + (VS.codecV ? 1 : 0) : 0);
  const camReal = $derived(!!VS && VS.camName !== "카메라 정보 없음");

  const asideRef = (el) => {
    if (!cur2) return;
    shRef.current = el;
    return () => shRef.current === el && (shRef.current = null);
  };
  const bodyRef = (el) => {
    if (!cur2) return;
    sbRef.current = el;
    return () => sbRef.current === el && (sbRef.current = null);
  };
  const envRef = (el) => {
    sh.gxEnv && sh.gxEnv(el, gxAb(it.id), !!(cur2 && sheet));
  };
</script>

{#snippet folderVal()}
  {#if folderLink}
    <button
      type="button"
      class="bx-folderlink"
      aria-label="이 폴더를 폴더 보기에서 열기"
      onclick={(e) => {
        e.stopPropagation();
        sh.gxGoFolder(I.folder_id);
      }}>{folderText}</button
    >
  {:else}{folderText}{/if}
{/snippet}


{#snippet gpsTile()}
  {#if showMap}
    <div class="bx-sec ix-gt">촬영 위치</div>
    <div class="bx-tile bx-w2 bx-mapt">
      <MxMini lat={la} lon={lo2} wait={0} onOpen={openMap} />
      <div class="bx-ovt">
        <span class="bx-ovpin"><Icon b="pin" size={20} w={1.8} /></span>
        <b class="bx-ovn"><RegionName lat={la} lon={lo2} /></b>
      </div>
      <button type="button" class="bx-ov bx-ov-b bx-ovb" onclick={openMap}>지도에서 보기</button>
      <button type="button" class="bx-ov bx-ov-c bx-ovb" onclick={copyCo}>{coText}</button>
    </div>
  {/if}
{/snippet}

{#snippet envTile()}
  <div class="bx-tile bx-w2 bx-env" style="display: none" {@attach envRef}></div>
{/snippet}

{#snippet spec(ic2, lab, val, sub)}
  <div class="ix-s" aria-label="{lab} {val}{sub ? ' ' + sub : ''}">
    <span class="ix-si"><Icon b={ic2} size={15} w={1.9} /></span>
    <b class="ix-v">{val}</b>
    {#if sub}<span class="ix-sub">{sub}</span>{/if}
  </div>
{/snippet}

{#snippet specD(path, lab, val)}
  <div class="ix-s" aria-label="{lab} {val}">
    <span class="ix-si"><Icon d={path} size={15} w={1.9} /></span>
    <b class="ix-v">{val}</b>
  </div>
{/snippet}

{#snippet fr(k, v)}
  <div class="ix-fr"><span class="ix-fk">{k}</span><span class="ix-fv">{v}</span></div>
{/snippet}

{#snippet line(lab, val)}
  <div class="bx-line">
    <span class="bx-k">{lab}</span><span class="bx-v">{#if val == null || val === ""}<span class="bx-na">정보 없음</span>{:else}{val}{/if}</span>
  </div>
{/snippet}

{#snippet tagChips()}
  {#each tagList as n, i (i)}<span class="bx-chip tg">#{n}</span>{/each}
  {#each embTags as n, i (i)}<span class="bx-chip tg tg-e" title="사진 파일에 들어 있는 태그">#{n}</span>{/each}
{/snippet}

{#snippet statV(a, v)}
  <div class="bx-stat"><span class="bx-k">{a}</span><b class="bx-n">{v}</b></div>
{/snippet}

<aside
  {@attach asideRef}
  class="bx-sheet{sheet ? ' bx-sheet-open' : ''}{sheet && tall ? ' bx-sheet-tall' : ''}"
  aria-hidden={!sheet}
>
  <button type="button" class="bx-grab-h" aria-label="정보 닫기" onclick={onClose}><span class="bx-grab"></span></button>
  <div {@attach bodyRef} class="bx-sheet-body">
    <div class="bx-head ix-head">
      <h2 class="bx-date ix-date">{parts.slice(0, 4).join(" ")} <span class="bx-time ix-time">{parts.slice(4).join(" ")}</span></h2>
    </div>
    {#if isVideo && VS}
      <div class="ix-body">
        {#if VS.note}<div class="ix-note" role="status">{VS.note}</div>{/if}
        {#if camReal || VS.lens || VS.hasExpV}
          <div class="ix-gt">촬영 정보</div>
          <section class="ix-card">
            {#if camReal || VS.lens}
              <div class="ix-cam">
                <span class="ix-cam-i"><Icon b="cam" size={18} w={1.8} /></span>
                <div class="ix-col">
                  <b class="ix-camn">{camReal ? VS.camName : VS.lens}</b>
                  {#if camReal && VS.lens}<span class="ix-lens">{VS.lens}</span>{:else if camReal && VS.guess}<span class="ix-lens">{VS.guess}</span>{/if}
                </div>
              </div>
            {/if}
            {#if VS.hasExpV}
              <div class="ix-exp{camReal || VS.lens ? '' : ' ix-exp-only'}">
                {#if VS.st.aperture != null}{@render spec("ap", "조리개", "ƒ/" + +VS.st.aperture.toFixed(1))}{/if}
                {#if VS.st.shutter}{@render spec("sh", "셔터", VS.st.shutter)}{/if}
                {#if VS.st.focal_length_35mm != null}{@render spec("fo", "초점거리", Math.round(VS.st.focal_length_35mm) + "mm")}{/if}
                {#if VS.st.iso != null}{@render spec("iso", "ISO", "ISO " + VS.st.iso)}{/if}
              </div>
            {/if}
          </section>
        {/if}
        {#if nPlay}
          <div class="ix-gt">영상 정보</div>
          <section class="ix-card">
            {#if hasRes}
              <div class="ix-cam">
                <span class="ix-cam-i"><Icon d={VP.film} size={18} w={1.8} /></span>
                <div class="ix-col">
                  <b class="ix-camn">{VS.qV ? VS.qV + " · " : ""}{`${VS.dw}\xD7${VS.dh2}`}{#if VS.hdrV}<span class="ix-hdr">{VS.hdrV}</span>{/if}</b>
                  {#if VS.vmp}<span class="ix-lens ix-lens-g">{VS.vmp} MP</span>{/if}
                </div>
              </div>
            {/if}
            <div class="ix-exp{hasRes ? '' : ' ix-exp-only'}">
              {#if hasDur}{@render specD(VP.clock, "재생 시간", VS.dur2)}{/if}
              {#if VS.fpsV}{@render specD(VP.fps, "프레임레이트", VS.fpsV)}{/if}
              {#if VS.codecV}{@render specD(VP.chip, "코덱", VS.codecV.split(" ")[0])}{/if}
              {#if VS.audioC}{@render specD(VP.audio, "오디오", VS.audioC)}{/if}
            </div>
          </section>
        {/if}
        {@render gpsTile()}
        {#if I.filename || ext || (VS.vsz && VS.vsz !== "-")}
          <div class="ix-gt ix-gt-f">파일 정보</div>
          <section class="ix-card ix-fcard">
            {#if I.filename}{@render fr("파일명", I.filename)}{/if}
            {#if ext}{@render fr("형식", ext + (VS.mute ? " · 무음" : ""))}{/if}
            {#if VS.vsz && VS.vsz !== "-"}{@render fr("크기", VS.vsz)}{/if}
          </section>
        {/if}
        {@render envTile()}
        <section class="ix-list">
          <div class="ix-row">
            <span class="ix-rk"><Icon b="folder" size={16} w={1.9} />폴더</span>
            <div class="bx-path ix-rv">{#if I.folder}{@render folderVal()}{:else}-{/if}</div>
          </div>
          <div class="ix-row">
            <span class="ix-rk"><Icon b="alb" size={16} w={1.9} />앨범</span>
            <div class="bx-albs ix-rv">{#each I.albums || [] as a (a.id)}<span class="bx-alb">{a.name}</span>{/each}<button type="button" class="ix-add" aria-label="앨범에 추가" onclick={() => (sh.axAdd ? sh.axAdd(it) : say && say("앨범을 아직 불러오지 못했어요"))}><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>{(I.albums || []).length ? "" : "앨범에 추가"}</button></div>
          </div>
          <div class="ix-row ix-tags bx-chiprow">{@render tagChips()}<button type="button" class="ix-add" aria-label="태그 추가" onclick={() => (sh.GxFt ? sh.GxFt.tags(it, tagList, refresh) : say && say("태그를 아직 불러오지 못했어요"))}><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>{tagList.length || embTags.length ? "" : "태그 추가"}</button></div>
        </section>
        {#if rawOpen}
          {#each VS.boxes as bx (bx[0])}
            <div class="bx-sec">{bx[0]}</div>
            <div class="bx-tile bx-w2 bx-rows">
              {#each bx[1] as r (r[0])}{@render line(r[0], r[1])}{/each}
            </div>
          {/each}
          <div class="bx-sec">분류 정보</div>
        {/if}
        <button type="button" class="bx-chip bx-rawb" onclick={() => onRaw(!rawOpen)}>{rawOpen ? "간단히 보기" : "자세한 정보 보기"}</button>
        {#if rawOpen && VS.rk.length}
          <div class="bx-tile bx-w2 bx-raw">
            {#each VS.rk as x, i (i)}<div class="bx-rawl"><span>{x[0]}</span><b>{x[1]}</b></div>{/each}
          </div>
        {/if}
      </div>
    {:else}
      <div class="ix-body">
        {#if hasCam}
          <div class="ix-gt">촬영 정보</div>
          <section class="ix-card">
            {#if I.camera || I.lens}
              <div class="ix-cam">
                <span class="ix-cam-i"><Icon b="cam" size={18} w={1.8} /></span>
                <div class="ix-col">
                  <b class="ix-camn">{I.camera || I.lens}</b>
                  {#if I.camera && I.lens}<span class="ix-lens">{I.lens}</span>{/if}
                </div>
              </div>
            {/if}
            {#if hasExp}
              <div class="ix-exp{I.camera || I.lens ? '' : ' ix-exp-only'}">
                {#if I.aperture}{@render spec("ap", "조리개", "ƒ/" + +I.aperture.toFixed(1))}{/if}
                {#if I.shutter}{@render spec("sh", "셔터", bxShutter(I.shutter))}{/if}
                {#if I.focal}{@render spec("fo", "초점거리", Math.round(I.focal) + "mm")}{/if}
                {#if I.iso}{@render spec("iso", "ISO", "ISO " + I.iso)}{/if}
              </div>
            {/if}
          </section>
        {/if}
        {@render gpsTile()}
        {#if I.filename || ext || I.motion || (sz && sz !== "-") || (I.width && I.height) || I._err}
        <div class="ix-gt ix-gt-f">파일 정보</div>
        <section class="ix-card ix-fcard">
          {#if I.filename}{@render fr("파일명", I.filename)}{/if}
          {@render fr("형식", (I.motion ? (I.motion.kind === "live_photo" ? "라이브 포토 · " : "모션 포토 · ") : "") + (ext || "사진"))}
          {#if sz && sz !== "-"}{@render fr("크기", sz)}{/if}
          {#if I.width && I.height}{@render fr("해상도", `${I.width}\xD7${I.height}` + (mp2 ? ` · ${mp2} MP` : ""))}{/if}
          {#if I._err}{@render fr("상태", `정보를 불러오지 못했어요 (${I._err})`)}{/if}
        </section>
        {/if}
        {@render envTile()}
        <section class="ix-list">
          <div class="ix-row">
            <span class="ix-rk"><Icon b="folder" size={16} w={1.9} />폴더</span>
            <div class="bx-path ix-rv">{#if I.folder}{@render folderVal()}{:else}-{/if}</div>
          </div>
          <div class="ix-row">
            <span class="ix-rk"><Icon b="alb" size={16} w={1.9} />앨범</span>
            <div class="bx-albs ix-rv">{#each I.albums || [] as a (a.id)}<span class="bx-alb">{a.name}</span>{/each}<button type="button" class="ix-add" aria-label="앨범에 추가" onclick={() => (sh.axAdd ? sh.axAdd(it) : say && say("앨범을 아직 불러오지 못했어요"))}><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>{(I.albums || []).length ? "" : "앨범에 추가"}</button></div>
          </div>
          <div class="ix-row ix-tags bx-chiprow">{@render tagChips()}<button type="button" class="ix-add" aria-label="태그 추가" onclick={() => (sh.GxFt ? sh.GxFt.tags(it, tagList, refresh) : say && say("태그를 아직 불러오지 못했어요"))}><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>{tagList.length || embTags.length ? "" : "태그 추가"}</button></div>
        </section>
      </div>
    {/if}
  </div>
</aside>
