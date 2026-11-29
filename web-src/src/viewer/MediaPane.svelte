<script>
  // One photo / video inside the viewer: thumbnail -> mid -> preview,
  // motion photo / video playback with codec fallback messages.
  import { onDestroy } from "svelte";
  import { gxAb, gxXm, previewUrl, thumbUrl } from "../lib/core/media.js";
  import { RetrySrc } from "../lib/retry.svelte.js";
  import { watch } from "../lib/hooks.svelte.js";
  import { loadMC, fitMC, gxGo } from "./mc.js";
  let { item: i, ph: gph, cur: gcur, mo: gmo, onPlay: gon, mp: gmp, onMEnd: gme } = $props();
  const m2 = new RetrySrc(gxXm(i.id)),
    u = new RetrySrc(previewUrl(i.id));
  const fits = new Set();
  let swT = 0;
  onDestroy(() => {
    m2.dispose();
    u.dispose();
    clearTimeout(swT);
    fits.forEach((f) => window.removeEventListener("resize", f));
    fits.clear();
  });
  // 로드가 끝난 뒤 decode() 까지 기다렸다가 보여 준다 (지원하지 않거나 실패하면 로드 완료 시점에 바로). 위층이 확정되면 아래층은 전환 시간(200/260ms) 뒤 치운다.
  const settle = (el, done) => {
    if (el && el.decode) el.decode().then(done, done);
    else done();
  };
  const onMid = (e) => settle(e.currentTarget, () => {
    l2 = true;
    clearTimeout(swT);
    swT = setTimeout(() => (l2x = true), 220);
  });
  const onPrev = (e) => settle(e.currentTarget, () => {
    l = true;
    setTimeout(() => (lx = true), 260);
  });
  // 0.64.0: l2/l = 그 층이 "디코딩까지" 끝나 보이는 상태. l2x/lx = 그 위층이 완전히 불투명해져서 아래층을 치워도 되는 상태
  let l2 = $state(false),
    l2x = $state(false),
    lx = $state(false),
    go = $state(false),
    l = $state(false),
    gp2 = $state(false),
    gerr = $state(null),
    gslow = $state(false),
    gblob = $state(null),
    gbusy = $state(false);
  const isV = i.type === "video";
  const src = $derived(isV ? `${gxAb(i.id)}/video` : i.motion || (gmo && gmo.available) ? `${gxAb(i.id)}/motion` : null);
  watch(
    () => [gmp],
    () => {
      if (!isV) {
        gp2 = !!gmp;
        gmp && (gerr = null);
      }
    },
  );
  watch(
    () => [l2, m2.failed],
    () => {
      if (l2 || m2.failed) {
        go = true;
        return;
      }
      const t = setTimeout(() => (go = true), 900);
      return () => clearTimeout(t);
    },
  );
  watch(
    () => [gcur],
    () => {
      if (!gcur) {
        gp2 = false;
        gerr = null;
      }
    },
  );
  watch(
    () => [],
    () => {
      gp2 = false;
      gerr = null;
      gslow = false;
      gblob = null;
    },
  );
  watch(
    () => [gcur],
    () => {
      if (gcur && isV && src) gp2 = true;
    },
  );
  watch(
    () => [gp2, gblob],
    () => {
      if (!gp2 || !isV) return;
      const t = setTimeout(() => {
        const v = document.querySelector(".gx-vid");
        if (v && v.paused && !v.ended && !v.seeking) {
          const p = v.play();
          p &&
            p.catch &&
            p.catch(() => {
              v.muted = true;
              v.play().catch(() => { /* 의도: 자동 재생이 막히면 멈춘 채로 둔다 */ });
            });
        }
      }, 700);
      return () => clearTimeout(t);
    },
  );
  watch(
    () => [gblob],
    () => {
      const b = gblob;
      return () => b && URL.revokeObjectURL(b);
    },
  );
  watch(
    () => [gp2, gblob],
    () => {
      if (!gp2 || gblob) return;
      const t = setTimeout(() => {
        const v = document.querySelector(".gx-vid");
        if (v && v.readyState === 0) {
          gslow = true;
          gdiagS("timeout", v);
        }
      }, 7e3);
      return () => clearTimeout(t);
    },
  );
  function gxFitVid(v) {
    try {
      if (!v.isConnected) return;
      const p = v.parentElement,
        W = p.clientWidth,
        H = p.clientHeight,
        vw = v.videoWidth,
        vh2 = v.videoHeight;
      if (!W || !H || !vw || !vh2) return;
      const k = Math.min(W / vw, H / vh2);
      v.style.width = Math.round(vw * k) + "px";
      v.style.height = Math.round(vh2 * k) + "px";
      v.style.margin = "auto";
      if (!v.__fit) {
        v.__fit = () => gxFitVid(v);
        fits.add(v.__fit);
        window.addEventListener("resize", v.__fit);
      }
    } catch { /* 의도: 영상이 이미 떼어진 뒤의 크기 계산은 무시 */ }
  }
  const can = (x) =>
    "hevc=" + (x.canPlayType('video/mp4; codecs="hvc1.1.6.L93.B0"') || "no") + ",avc=" + (x.canPlayType('video/mp4; codecs="avc1.64001F"') || "no");
  function gdiagS(step, v) {
    try {
      const x = document.createElement("video");
      fetch("/api/diag/video", {
        method: "POST",
        credentials: "same-origin",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          id: i.id,
          kind: isV ? "video" : "motion",
          step,
          code: v && v.error ? v.error.code : "-",
          w: v ? v.videoWidth : "-",
          rs: v ? v.readyState : "-",
          ns: v ? v.networkState : "-",
          can: can(x),
        }),
      }).catch(() => { /* 의도: 진단 기록을 보내지 못해도 화면에는 영향이 없다 */ });
    } catch { /* 의도: 깨진 값이면 기본값을 쓴다 */ }
  }
  function gblobPlay() {
    gbusy = true;
    fetch(src, { credentials: "same-origin" })
      .then((r) => {
        if (!r.ok) throw 0;
        const n = +r.headers.get("content-length") || 0;
        if (n > 6e8) throw 1;
        return r.blob();
      })
      .then((bl2) => {
        gblob = URL.createObjectURL(new Blob([bl2], { type: "video/mp4" }));
        gerr = null;
        gslow = false;
        gp2 = true;
      })
      .catch((e) => (gerr = e === 1 ? "파일이 커서 이 방법으로는 재생할 수 없어요. 내려받아 재생해 주세요" : "파일을 받지 못했어요"))
      .finally(() => (gbusy = false));
  }
  function gdiag(code, vw) {
    try {
      const v = document.createElement("video");
      fetch("/api/diag/video", {
        method: "POST",
        credentials: "same-origin",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: i.id, kind: isV ? "video" : "motion", code: code == null ? "-" : code, w: vw == null ? "-" : vw, can: can(v) }),
      }).catch(() => { /* 의도: 진단 기록을 보내지 못해도 화면에는 영향이 없다 */ });
    } catch { /* 의도: 깨진 값이면 기본값을 쓴다 */ }
  }
  function gfail(code, vw) {
    gp2 = false;
    gdiag(code, vw);
    fetch(src, { headers: { Range: "bytes=0-0" }, credentials: "same-origin" })
      .then(
        (r) =>
          (gerr = r.ok
            ? "이 기기 또는 브라우저가 이 영상의 코덱을 재생하지 못해요 (원본은 변환하지 않고 그대로 보냅니다)"
            : "동영상 파일을 읽지 못했어요"),
      )
      .catch(() => (gerr = "동영상을 불러오지 못했어요"));
    gme && gme();
  }
  const C = "absolute inset-0 h-full w-full object-contain";
  // 0.55.13: 동영상 컨트롤은 Media Chrome (영상 요소를 옮기지 않고 위에 버튼만 얹는다). 라이브·모션 포토는 컨트롤 없이.
  let mcOk = $state(false);
  isV && loadMC().then(() => (mcOk = true));
</script>

<div class="relative h-full w-full">
  {#if gph && !l2x}<img src={gph} alt="" class={C} draggable="false" />{/if}
  {#if !l2x}<img src={thumbUrl(i.id, 480)} alt="" class={C} draggable="false" />{/if}
  {#if !m2.failed && !lx}
    <img src={m2.src} alt="" onload={onMid} onerror={m2.onError} draggable="false" class="{C} transition-opacity duration-150 {l2 ? 'opacity-100' : 'opacity-0'}" />
  {/if}
  {#if (gcur || l) && go && !u.failed}
    <img src={u.src} alt="사진" onload={onPrev} onerror={u.onError} draggable="false" class="{C} transition-opacity duration-200 {l ? 'opacity-100' : 'opacity-0'}" />
  {/if}
  {#if gcur && !isV && !l && !u.failed}<i class="gx-ospin" role="status" aria-label="원본을 불러오는 중"></i>{/if}
  {#if gp2 && src}
    {#key gblob || "s"}
      {#if isV}
        <!-- svelte-ignore a11y_media_has_caption -->
        <media-controller class="gx-mc" nohotkeys autohide="3" defaultduration={i.duration || undefined} {@attach (el) => fitMC(el)}>
          <video
            slot="media"
            class="gx-vid gx-mcv"
            src={gblob || src}
            poster={gxXm(i.id)}
            autoplay
            playsinline
            preload="auto"
            disableremoteplayback
            aria-label="동영상"
            onloadedmetadata={(e) => {
              gslow = false;
              const mc = e.target.closest("media-controller");
              mc && fitMC(mc);
              gdiagS("meta", e.target);
              e.target.videoWidth === 0 && e.target.readyState > 0 && gfail("novideo", 0);
            }}
            onerror={(e) => gfail(e.target.error && e.target.error.code, e.target.videoWidth)}
          ></video>
          {#if mcOk}
            <media-play-button slot="centered-chrome" class="gx-mc-big" aria-label="재생"></media-play-button>
            <button type="button" class="gx-vnav gx-vnav-l" slot="centered-chrome" aria-label="이전 사진·영상" {@attach (el) => { const pa = el.closest(".bx-pane"); el.hidden = !!pa && !pa.previousElementSibling; }} onclick={(e) => (e.stopPropagation(), gxGo(-1))}
              ><svg viewBox="0 0 24 24" width="26" height="26" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg></button
            >
            <button type="button" class="gx-vnav gx-vnav-r" slot="centered-chrome" aria-label="다음 사진·영상" {@attach (el) => { const pa = el.closest(".bx-pane"); el.hidden = !!pa && !pa.nextElementSibling; }} onclick={(e) => (e.stopPropagation(), gxGo(1))}
              ><svg viewBox="0 0 24 24" width="26" height="26" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 5l7 7-7 7" /></svg></button
            >
            <media-control-bar class="gx-mcbar">
              <media-play-button></media-play-button>
              <media-time-display showduration></media-time-display>
              <media-time-range></media-time-range>
              <media-mute-button></media-mute-button>
              <media-volume-range class="gx-mc-vol"></media-volume-range>
              <media-playback-rate-button rates="0.5 1 1.5 2"></media-playback-rate-button>
              <media-fullscreen-button></media-fullscreen-button>
            </media-control-bar>
          {/if}
        </media-controller>
      {:else}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video
          class="{C} gx-vid"
          src={gblob || src}
          poster={gxXm(i.id)}
          controls={isV}
          playsinline
          {@attach (v) => {
            // 0.55.15 (사용자 요청): 라이브 포토는 소리와 함께. 누르기·길게 누르기로 시작하니 보통 소리가 허용된다.
            // 브라우저가 막으면(자동 재생 등) 소리 없이라도 재생한다.
            const p = v.play();
            p && p.catch && p.catch(() => {
              v.muted = true;
              v.play().catch(() => { /* 의도: 자동 재생이 막히면 멈춘 채로 둔다 */ });
            });
          }}
          preload="auto"
          aria-label={isV ? "동영상" : "모션 사진 동영상"}
          data-live={isV ? undefined : ""}
          onended={(e) => {
            // 0.62.0: 반복 재생도 소리와 함께. 브라우저가 막으면 소리 없이라도 반복한다.
            const v = e.currentTarget;
            v.currentTime = 0;
            v.play().catch(() => {
              v.muted = true;
              v.play().catch(() => { /* 의도: 자동 재생이 막히면 멈춘 채로 둔다 */ });
            });
          }}
          onloadedmetadata={(e) => {
            gslow = false;
            gxFitVid(e.target);
            gdiagS("meta", e.target);
            isV && e.target.videoWidth === 0 && e.target.readyState > 0 && gfail("novideo", 0);
          }}
          onerror={(e) => gfail(e.target.error && e.target.error.code, e.target.videoWidth)}
        ></video>
      {/if}
    {/key}
  {/if}
  {#if isV && src && !gp2 && gcur}
    <button
      type="button"
      class="gx-play"
      aria-label="동영상 재생"
      onclick={(e) => {
        e.stopPropagation();
        gerr = null;
        gslow = false;
        gp2 = true;
        gon && gon();
        gdiagS("tap");
      }}
    >
      <svg viewBox="0 0 24 24" width="28" height="28" fill="currentColor" aria-hidden="true"><path d="M8 5v14l11-7z" /></svg>
    </button>
  {/if}
  {#if gerr || gslow}
    <div class="gx-verr" role="alert">
      <span>{gerr || "영상을 아직 받지 못했어요. 이 기기가 영상 형식(HEVC 등)을 재생하지 못하거나 연결이 느릴 수 있어요"}</span>
      <div class="gx-vact">
        <a class="gx-vopen" href={src} target="_blank" rel="noopener" onclick={(e) => e.stopPropagation()}>원본 열기</a>
        <a class="gx-vopen" href={src + "?dl=1"} download="" onclick={(e) => e.stopPropagation()}>내려받기</a>
        {#if isV && !gblob}
          <button
            type="button"
            class="gx-vopen"
            disabled={gbusy}
            onclick={(e) => {
              e.stopPropagation();
              gblobPlay();
            }}>{gbusy ? "받는 중…" : "파일로 받아 재생"}</button
          >
        {/if}
      </div>
    </div>
  {/if}
</div>
