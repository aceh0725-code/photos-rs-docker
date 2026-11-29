<script>
  // 360° photo / video viewer. 0.55.12: 360° 동영상도 같은 구에 매 프레임 영상을 입혀 보여 준다.
  import { closeOnBack } from "../lib/hooks.svelte.js";
  import { gxAb } from "../lib/core/media.js";
  import { clockText } from "../lib/core/geometry.js";
  let { item, onClose } = $props();
  const isV = item.type === "video";
  let cv = $state(null),
    st = $state("load"),
    vEl = null,
    playing = $state(false),
    muted = $state(false),
    pos = $state(0),
    dur = $state(0);
  closeOnBack(
    () => true,
    () => onClose(),
  );
  $effect(() => {
    if (!cv) return;
    const gl = cv.getContext("webgl", { antialias: true });
    if (!gl) {
      st = "nogl";
      return;
    }
    let stopV = null;
    let yaw = 0,
      pitch = 0,
      fov = (80 * Math.PI) / 180,
      raf = 0,
      dead = false,
      ready = false;
    const sh2 = (t, s) => {
      const o = gl.createShader(t);
      gl.shaderSource(o, s);
      gl.compileShader(o);
      return o;
    };
    const pr = gl.createProgram();
    gl.attachShader(pr, sh2(gl.VERTEX_SHADER, "attribute vec2 p;varying vec2 v;void main(){v=p;gl_Position=vec4(p,0.,1.);}"));
    gl.attachShader(
      pr,
      sh2(
        0x8b30, // WebGL 프래그먼트 셰이더 상수
        "precision highp float;varying vec2 v;uniform float yaw,pitch,tf,asp;uniform sampler2D t;void main(){vec3 d=normalize(vec3(v.x*tf*asp,v.y*tf,-1.));float cp=cos(pitch),sp=sin(pitch);d=vec3(d.x,d.y*cp+d.z*sp,-d.y*sp+d.z*cp);float cy=cos(yaw),sy=sin(yaw);d=vec3(d.x*cy+d.z*sy,d.y,-d.x*sy+d.z*cy);float lon=atan(d.x,-d.z),lat=asin(clamp(d.y,-1.,1.));gl_FragColor=texture2D(t,vec2(lon/6.2831853+.5,.5-lat/3.14159265));}",
      ),
    );
    gl.linkProgram(pr);
    gl.useProgram(pr);
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    const loc = gl.getAttribLocation(pr, "p");
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
    const U = (n) => gl.getUniformLocation(pr, n);
    const draw = () => {
      raf = 0;
      if (dead || !ready) return;
      const r = Math.min(2, window.devicePixelRatio || 1),
        w = Math.round(cv.clientWidth * r),
        hh2 = Math.round(cv.clientHeight * r);
      if (cv.width !== w || cv.height !== hh2) {
        cv.width = w;
        cv.height = hh2;
      }
      gl.viewport(0, 0, w, hh2);
      gl.uniform1f(U("yaw"), yaw);
      gl.uniform1f(U("pitch"), pitch);
      gl.uniform1f(U("tf"), Math.tan(fov / 2));
      gl.uniform1f(U("asp"), w / hh2);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    };
    const ask = () => {
      raf || (raf = requestAnimationFrame(draw));
    };
    const maxT = gl.getParameter(gl.MAX_TEXTURE_SIZE) || 4096;
    let vt = null,
      vcv = null,
      vctx = null;
    const vidFrame = () => {
      // 영상은 크기가 2의 거듭제곱이 아니어서 밉맵 없이(CLAMP) 올린다. 기기 한도보다 크면 캔버스로 줄여서 올린다.
      const v = vEl;
      if (!v || v.readyState < 2) return;
      gl.bindTexture(gl.TEXTURE_2D, vt);
      let srcEl = v;
      if (v.videoWidth > maxT) {
        if (!vcv) {
          vcv = document.createElement("canvas");
          vcv.width = maxT;
          vcv.height = maxT / 2;
          vctx = vcv.getContext("2d");
        }
        vctx.drawImage(v, 0, 0, vcv.width, vcv.height);
        srcEl = vcv;
      }
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, srcEl);
    };
    if (isV) {
      vt = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, vt);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      // 크게보기에서 평면으로 재생 중이던 같은 영상은 멈춘다
      document.querySelectorAll(".bx-root video").forEach((x) => {
        try {
          x.pause();
        } catch { /* 의도: 이미 멈췄거나 떼어진 동영상이면 건너뜀 */ }
      });
      const v = document.createElement("video");
      v.crossOrigin = "anonymous";
      v.playsInline = true;
      v.setAttribute("playsinline", "");
      v.loop = true;
      v.preload = "auto";
      v.src = `${gxAb(item.id)}/video`;
      vEl = v;
      const loop = () => {
        if (dead) return;
        if (!v.paused || !ready) {
          vidFrame();
          if (v.readyState >= 2 && !ready) {
            ready = true;
            st = "ok";
          }
          draw();
        }
        pos = v.currentTime || 0;
        vraf = requestAnimationFrame(loop);
      };
      let vraf = requestAnimationFrame(loop);
      v.addEventListener("loadedmetadata", () => (dur = v.duration || 0));
      v.addEventListener("play", () => (playing = true));
      v.addEventListener("pause", () => (playing = false));
      v.addEventListener("seeked", () => {
        vidFrame();
        draw();
      });
      v.addEventListener("error", () => !dead && (st = "fail"));
      // 여는 탭이 사용자 동작이라 소리와 함께 시작해 본다. 막히면 소리 없이 재생한다
      v.play().catch(() => {
        v.muted = true;
        muted = true;
        v.play().catch(() => { /* 의도: 자동 재생이 막히면 멈춘 채로 둔다 */ });
      });
      stopV = () => {
        cancelAnimationFrame(vraf);
        try {
          v.pause();
          v.removeAttribute("src");
          v.load();
        } catch { /* 의도: 브라우저가 그 기능을 지원하지 않거나 허용하지 않으면 건너뜀 */ }
      };
    }
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      if (isV) return;
      if (dead) return;
      const c = document.createElement("canvas");
      c.width = 2048;
      c.height = 1024;
      c.getContext("2d").drawImage(img, 0, 0, 2048, 1024);
      const t = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, c);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      ready = true;
      st = "ok";
      ask();
    };
    img.onerror = () => !dead && !isV && (st = "fail");
    if (!isV) img.src = `/api/assets/${item.id}/preview`;
    const P = new Map();
    const down = (e) => {
      cv.setPointerCapture(e.pointerId);
      P.set(e.pointerId, [e.clientX, e.clientY]);
    };
    const move = (e) => {
      if (!P.has(e.pointerId)) return;
      const o = P.get(e.pointerId),
        n = [e.clientX, e.clientY];
      if (P.size === 2) {
        const a = [...P.values()],
          d0 = Math.hypot(a[0][0] - a[1][0], a[0][1] - a[1][1]);
        P.set(e.pointerId, n);
        const b2 = [...P.values()],
          d1 = Math.hypot(b2[0][0] - b2[1][0], b2[0][1] - b2[1][1]);
        if (d0 > 0) {
          fov = Math.max(0.35, Math.min(2, (fov * d0) / d1));
          ask();
        }
        return;
      }
      P.set(e.pointerId, n);
      const k = fov / Math.max(300, cv.clientHeight);
      yaw += (n[0] - o[0]) * k;
      pitch = Math.max(-1.5, Math.min(1.5, pitch - (n[1] - o[1]) * k));
      ask();
    };
    const up2 = (e) => P.delete(e.pointerId);
    const wheel = (e) => {
      e.preventDefault();
      fov = Math.max(0.35, Math.min(2, fov * (1 + e.deltaY * 0.001)));
      ask();
    };
    cv.addEventListener("pointerdown", down);
    cv.addEventListener("pointermove", move);
    cv.addEventListener("pointerup", up2);
    cv.addEventListener("pointercancel", up2);
    cv.addEventListener("wheel", wheel, { passive: false });
    const rs = () => ask();
    window.addEventListener("resize", rs);
    return () => {
      dead = true;
      stopV && stopV();
      cancelAnimationFrame(raf);
      window.removeEventListener("resize", rs);
      try {
        gl.getExtension("WEBGL_lose_context") && gl.getExtension("WEBGL_lose_context").loseContext();
      } catch { /* 의도: 지도·WebGL 객체가 이미 정리된 뒤에 불려도 무시 */ }
    };
  });
</script>

<div class="gx-pano" role="dialog" aria-label={isV ? "360° 동영상" : "360° 보기"}>
  <canvas bind:this={cv} class="gx-pano-c"></canvas>
  {#if st !== "ok"}
    <p class="gx-pano-m" role="status">{st === "load" ? `360° ${isV ? "동영상" : "사진"}을 불러오는 중…` : st === "nogl" ? "이 기기에서는 360° 보기를 쓸 수 없어요" : isV ? "360° 동영상을 재생하지 못했어요 (이 기기가 영상 형식을 지원하지 않을 수 있어요)" : "360° 사진을 불러오지 못했어요"}</p>
  {:else if !isV}
    <p class="gx-pano-h">드래그해서 둘러보세요 · 두 손가락으로 확대</p>
  {/if}
  {#if isV && st !== "nogl"}
    <div class="gx-pano-bar">
      <button type="button" class="gx-pano-b" aria-label={playing ? "일시정지" : "재생"} onclick={() => vEl && (vEl.paused ? vEl.play().catch(() => { /* 의도: 자동 재생이 막히면 멈춘 채로 둔다 */ }) : vEl.pause())}>
        <svg viewBox="0 0 24 24" width="22" height="22" fill="currentColor" aria-hidden="true"><path d={playing ? "M7 5h3.5v14H7zM13.5 5H17v14h-3.5z" : "M8 5v14l11-7z"} /></svg>
      </button>
      <span class="gx-pano-t">{clockText(Math.floor(pos))}</span>
      <input
        class="gx-pano-r"
        type="range"
        min="0"
        max={dur || 0}
        step="0.1"
        value={pos}
        aria-label="재생 위치"
        oninput={(e) => vEl && (vEl.currentTime = +e.currentTarget.value)}
      />
      <span class="gx-pano-t">{clockText(Math.floor(dur))}</span>
      <button type="button" class="gx-pano-b" aria-label={muted ? "소리 켜기" : "소리 끄기"} onclick={() => vEl && ((vEl.muted = !vEl.muted), (muted = vEl.muted))}>
        <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"
          ><path d="M4 9h4l5-4v14l-5-4H4z" />{#if muted}<path d="M17 9l5 6M22 9l-5 6" />{:else}<path d="M17 8.5a5 5 0 010 7M19.5 6a8.5 8.5 0 010 12" />{/if}</svg
        >
      </button>
    </div>
  {/if}
  <button type="button" class="gx-pano-x" aria-label="닫기" onclick={onClose}><svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button>
</div>
