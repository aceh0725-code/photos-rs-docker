// 위쪽 떠 있는 알약(펼치기·돋보기·프로필)과 하단 바가 함께 쓰는 상태.
//  - hide: 내려 읽는 동안 둘 다 숨김. 멈추거나 위로 올리면 다시 (NavTabs 가 정한다)
//  - s: 지금 메뉴의 도구 버튼 (snippet). 펼치기를 누르면 알약 왼쪽으로 펼쳐진다 (지도는 펼치기 없이 바로 보인다)
//  - f: 지금 메뉴의 돋보기 (snippet). 없으면 타임라인 기본 돋보기
//  - t: 알약 안에 들어가는 탭 줄 (발견). expanding label 로 그린다
//  - title·back: 하위 화면(앨범 안)의 "← 이름" 머리글. 있으면 검색·만들기·프로필과 아래 탭바를 숨긴다 (0.87.3, 앱과 같게)
//  - x: 펼친 상태, q: 검색창이 펼쳐진 상태, openQ: 폴더 검색을 열어 달라는 신호, keep: 펼친 채로 둬야 할 때(앨범 선택 중)
export const bar = $state({ hide: false, s: null, f: null, t: null, x: false, q: false, openQ: false, keep: false, title: null, back: null });

const slot = (k) => (sn) => {
  bar[k] = sn;
  return () => {
    if (bar[k] === sn) bar[k] = null;
  };
};
// 컴포넌트에서: $effect(() => pillSet(snippet)) — 화면이 사라지면 자동으로 뺀다
export const pillSet = slot("s");
export const pillSearch = slot("f");
export const pillTabs = slot("t");
