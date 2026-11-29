// 0.55.13: 동영상 컨트롤 = Media Chrome (MIT, https://github.com/muxinc/media-chrome).
// Plyr 와 달리 <video> 를 다른 곳으로 옮겨 감싸지 않는다: <media-controller> 안에 우리가 직접 그린 <video slot="media"> 위에 버튼만 얹는다.
// 처음 동영상을 열 때만 불러온다 (사진만 보는 동안에는 받지 않음).
let p = null;
const KO = {
  Play: "재생", Pause: "일시정지", play: "재생", pause: "일시정지",
  Mute: "음소거", Unmute: "음소거 해제", mute: "음소거", unmute: "음소거 해제",
  "Enter fullscreen mode": "전체 화면", "Exit fullscreen mode": "전체 화면 끝내기",
  "enter fullscreen mode": "전체 화면", "exit fullscreen mode": "전체 화면 끝내기",
  "Playback rate": "재생 속도", "Playback rate {playbackRate}": "재생 속도 {playbackRate}", "current playback rate": "현재 재생 속도",
  seek: "재생 위치", volume: "볼륨", "playback time": "재생 시간", "media loading": "불러오는 중", "video player": "동영상 플레이어",
  "Seek backward": "뒤로", "Seek forward": "앞으로",
  "seek back {seekOffset} seconds": "{seekOffset}초 뒤로", "seek forward {seekOffset} seconds": "{seekOffset}초 앞으로",
};
export function loadMC() {
  return (p ||= Promise.all([import("media-chrome"), import("media-chrome/dist/utils/i18n.js")]).then(([, i]) => {
    try {
      i.addTranslation("ko", KO);
    } catch { /* 의도: 이미 등록된 번역이면 건너뜀 */ }
  }));
}
// 컨트롤 틀을 영상 크기에 맞춘다: 버튼이 화면 끝이 아니라 영상 위에 오게 (예전 Plyr fit 과 같은 계산).
// 크기는 transform(열리는 애니메이션) 영향을 받지 않는 레이아웃 크기(clientWidth)와 영상 비율로 정한다.
export function fitMC(mc) {
  const go = () => {
    const pa = mc.parentElement,
      v = mc.querySelector("video");
    if (!pa || !v) return;
    const vw = v.videoWidth,
      vh = v.videoHeight,
      pw = pa.clientWidth,
      ph = pa.clientHeight;
    if (!vw || !vh || !pw || !ph) {
      mc.style.width = mc.style.height = "";
      return;
    }
    const k = Math.min(pw / vw, ph / vh);
    mc.style.width = Math.round(vw * k) + "px";
    mc.style.height = Math.round(vh * k) + "px";
  };
  go();
  if (mc.__fitRO) return;
  const ro = window.ResizeObserver ? new ResizeObserver(go) : null;
  ro && mc.parentElement && ro.observe(mc.parentElement);
  window.addEventListener("resize", go);
  mc.__fitRO = 1;
  return () => {
    ro && ro.disconnect();
    window.removeEventListener("resize", go);
    mc.__fitRO = 0;
  };
}
// 이전/다음 버튼: 뷰어의 ←/→ 키 처리와 같은 경로
export function gxGo(dir) {
  window.dispatchEvent(new KeyboardEvent("keydown", { key: dir < 0 ? "ArrowLeft" : "ArrowRight" }));
}
