<script>
  import { sh } from "../lib/core/shared.js";
  // Photo / video info sheet (the bottom sheet of the full-screen viewer).
  import Icon from "../ui/Icon.svelte";
  import MxMini from "../map/MxMini.svelte";
  import RegionName from "../ui/RegionName.svelte";
  import { axApi } from "../lib/core/albums.js";
  import { BXI, BX_TSRC, dateTimeText, bxBps, bxChan, bxCodec, bxDevSrc, bxFps, bxPhone, bxShutter } from "../lib/core/info.js";
  import { gxAb, groupKey, groupLabel } from "../lib/core/media.js";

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
  const hasGps = $derived(la != null && lo2 != null);
  // 0.87.2: 앱 정보창과 같은 구성 (날짜 · "2026년 · 오후 8:28" · 세부정보 · 위치 · 폴더 · 앨범 · 태그)
  const when = $derived(I.taken_at || it.taken_at);
  const dTitle = $derived(when ? groupLabel(groupKey(when, l, "day"), "day") : "");
  const dSub = $derived.by(() => {
    if (!when) return "";
    try {
      return `${groupKey(when, l, "year")}년 · ${new Intl.DateTimeFormat("ko-KR", { timeZone: l, hour: "numeric", minute: "2-digit" }).format(new Date(when))}`;
    } catch {
      return "";
    }
  });
  const short = (v) => String(Math.round(v * 10) / 10);
  const bytes = (n) => (n >= 1e9 ? (n / 1e9).toFixed(1) + " GB" : n >= 1e6 ? Math.round(n / 1e6) + " MB" : Math.max(1, Math.round(n / 1e3)) + " KB");
  const specs = $derived(
    [I.aperture > 0 && "ƒ/" + short(I.aperture), I.shutter > 0 && bxShutter(I.shutter), I.focal > 0 && short(I.focal) + "mm", I.iso > 0 && "ISO " + I.iso].filter(Boolean).join(" · "),
  );
  const camReal = $derived(!!VS && VS.camName !== "카메라 정보 없음");
  // 0.88.19: 서버가 주는 판매 이름이 있으면 "Galaxy S23 (SM-S911N)" (앱과 같게)
  const named = $derived(I.camera_name && I.camera_model ? `${I.camera_name} (${I.camera_model})` : null);
  const camT = $derived(named || I.camera || (camReal ? VS.camName : null) || I.lens || (VS && VS.lens) || null);
  const lensT = $derived(I.lens || (VS && VS.lens) || null);
  const camSub = $derived([lensT !== camT && lensT, specs, camReal && !VS.lens && VS.guess].filter(Boolean).join(" · "));
  const RAWX = ["DNG", "ARW", "NEF", "CR2", "CR3", "RAF", "ORF", "RW2", "PEF", "SRW", "RAW", "NRW", "IIQ", "3FR"];
  const kind = $derived.by(() => {
    if (I.motion || it.motion) return [ICO.motion, I.motion && I.motion.kind === "motion_photo" ? "모션 포토" : "라이브 포토"];
    if (RAWX.includes(ext)) return [ICO.raw, "RAW"];
    if (isVideo) return ((V0.video || {}).frame_rate || 0) >= 100 ? [ICO.slow, "슬로우 모션"] : [ICO.video, null];
    return [BXI.alb, null];
  });
  const fileSub = $derived(
    [kind[1], I.width && I.height ? `${((I.width * I.height) / 1e6).toFixed(1)} MP · ${I.width}×${I.height}` : null, I.size > 0 ? bytes(I.size) : null, I.mime ? I.mime.split("/").pop().toUpperCase() : ext || null]
      .filter(Boolean)
      .join(" · "),
  );
  const ICO = {
    motion: "M12 7.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9zM12 3a9 9 0 0 1 0 18M12 21a9 9 0 0 1 0-18",
    raw: "M4 5h16v14H4zM8 15V9h2.5a1.5 1.5 0 0 1 0 3H8M10.5 12l1.5 3M14 15l1-6 1 4 1-4 1 6",
    slow: "M12 3a9 9 0 1 1-9 9M10 9v6l5-3z",
    video: "M4 7h11v10H4zM15 10l5-3v10l-5-3",
    copy: "M9 9h11v11H9zM5 15H4V4h11v1",
    alt: "M3 20l6-10 4 6 3-4 5 8z",
  };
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
      ok = V.status === "completed" || V.status === "partial";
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
    const camName = named || bxPhone(dv) || I.camera || (V.guess && bxPhone(V.guess)) || "카메라 정보 없음";
    const lens = dv.lens_model ? dv.lens_model : null;
    const guess = !dv.lens_model && !bxPhone(dv) && !I.camera && V.guess && bxPhone(V.guess) ? `추정: 같은 폴더·같은 시간대 사진 ${V.guess.photos || ""}장의 카메라` : null;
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
      note, camName, lens, guess, boxes, rk,
    };
  });

  // 0.87.2: 앱의 "영상 상세" 줄
  const vRows = $derived.by(() => {
    if (!isVideo || !I.video || !I.video.data) return null;
    const D = I.video.data,
      vd = D.video || {},
      au = D.audio || {},
      t = D.duration_seconds != null ? D.duration_seconds : I.duration,
      p2 = (n) => String(n).padStart(2, "0"),
      tt = t != null ? Math.round(t) : null;
    return [
      ["길이", tt != null ? `${p2(Math.floor(tt / 3600))}:${p2(Math.floor((tt % 3600) / 60))}:${p2(tt % 60)}` : null],
      ["비디오 코덱", bxCodec(vd.codec)],
      ["프레임률", vd.frame_rate != null ? short(vd.frame_rate) + " fps" : null],
      ["HDR", vd.dolby_vision ? "Dolby Vision" : vd.hdr || null],
      ["소리", D.has_audio == null ? null : D.has_audio ? "있음" : "없음"],
      ["오디오", [bxCodec(au.codec), au.sample_rate != null ? short(au.sample_rate / 1e3) + " kHz" : null, au.channels != null ? au.channels + "채널" : null].filter(Boolean).join(" · ") || null],
      ["컨테이너", (D.container || {}).label || null],
      ["전체 비트레이트", bxBps(D.bit_rate)],
    ].filter((r) => r[1]);
  });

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

{#snippet ln(path, title, sub, onclick, trail)}
  {#if onclick}
    <div class="ia-ln ia-click" role="button" tabindex="0" {onclick} onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), onclick())}>
      <span class="ia-i"><Icon d={path} size={24} w={1.7} /></span>
      <span class="ia-tx"><b>{title}</b>{#if sub}<small>{sub}</small>{/if}</span>
      {#if trail}{@render trail()}{/if}
    </div>
  {:else}
    <div class="ia-ln">
      <span class="ia-i">{#if path}<Icon d={path} size={24} w={1.7} />{/if}</span>
      <span class="ia-tx"><b>{title}</b>{#if sub}<small>{sub}</small>{/if}</span>
    </div>
  {/if}
{/snippet}

{#snippet field(k, v)}
  <div class="ia-f"><span>{k}</span><b>{v == null || v === "" ? "정보 없음" : v}</b></div>
{/snippet}

{#snippet copyBtn()}
  <button type="button" class="ia-tb" aria-label="좌표 복사" onclick={(e) => (e.stopPropagation(), copyCo())}><Icon d={ICO.copy} size={22} w={1.7} /></button>
{/snippet}

<aside
  {@attach asideRef}
  class="bx-sheet ia{sheet ? ' bx-sheet-open' : ''}{sheet && tall ? ' bx-sheet-tall' : ''}"
  aria-hidden={!sheet}
>
  <button type="button" class="bx-grab-h" aria-label="정보 닫기" onclick={onClose}><span class="bx-grab"></span></button>
  <div {@attach bodyRef} class="bx-sheet-body">
    <div class="ia-head">
      <h2>{dTitle}</h2>
      {#if dSub}<p>{dSub}</p>{/if}
    </div>
    {#if VS && VS.note}<div class="ix-note" role="status">{VS.note}</div>{/if}
    <div class="ia-sec">세부정보</div>
    {#if camT || specs}{@render ln(BXI.cam, camT || "촬영 정보", camSub)}{/if}
    {@render ln(kind[0], I.filename || "파일", I._err ? `정보를 불러오지 못했어요 (${I._err})` : fileSub)}
    {#if hasGps}
      <div class="ia-sec">위치</div>
      {#if showMap}<div class="ia-map"><MxMini lat={la} lon={lo2} wait={0} onOpen={openMap} /></div>{/if}
      <div class="ia-ln ia-click" role="button" tabindex="0" onclick={openMap} onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), openMap())}>
        <span class="ia-i"><Icon d={BXI.pin} size={24} w={1.7} /></span>
        <span class="ia-tx"><b><RegionName lat={la} lon={lo2} /></b><small>{coText}</small></span>
        {@render copyBtn()}
      </div>
    {/if}
    <div class="bx-env ia-env" style="display: none" {@attach envRef}></div>
    {#if I.folder}{@render ln(BXI.folder, folderText, "폴더", folderLink ? () => sh.gxGoFolder(I.folder_id) : null)}{/if}
    {#if vRows}
      <div class="ia-sec">영상 상세</div>
      {#each vRows as r (r[0])}{@render field(r[0], r[1])}{/each}
      <button type="button" class="ia-tbtn" onclick={() => onRaw(!rawOpen)}>{rawOpen ? "간단히 보기" : "자세한 정보 보기"}</button>
      {#if rawOpen && VS}
        {#each VS.boxes as bx (bx[0])}{#each bx[1] as r (r[0])}{#if r[1] != null && r[1] !== ""}{@render field(r[0], r[1])}{/if}{/each}{/each}
        {#each VS.rk as x, i (i)}{@render field(x[0], x[1])}{/each}
      {/if}
    {:else if isVideo && VS}
      <div class="ia-sec">영상 상세</div>
      {@render ln(null, I.video && (I.video.status === "failed" || I.video.status === "unsupported") ? "이 동영상은 분석할 수 없어요" : "분석하는 중이에요. 잠시 뒤 다시 열어 보세요", null)}
    {/if}
    <div class="ia-sec">앨범<button type="button" class="ia-tbtn" onclick={() => (sh.axAdd ? sh.axAdd(it) : say && say("앨범을 아직 불러오지 못했어요"))}>앨범에 추가</button></div>
    {#each I.albums || [] as a (a.id)}{@render ln(BXI.alb, a.name, null)}{/each}
    <div class="ia-sec">태그<button type="button" class="ia-tbtn" onclick={() => (sh.GxFt ? sh.GxFt.tags(it, tagList, refresh) : say && say("태그를 아직 불러오지 못했어요"))}>태그 편집</button></div>
    {#if tagList.length || embTags.length}<p class="ia-tags">{[...tagList, ...embTags].map((n) => "#" + n).join("  ")}</p>{/if}
  </div>
</aside>
