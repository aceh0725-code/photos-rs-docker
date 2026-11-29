// 화면 조각끼리 주고받는 값·함수를 두는 곳.
// 예전에는 `__gxGoMap` 같은 이름으로 window 전역에 달았다. 이 객체에 같은 이름(앞의 `__` 만 뺌)으로 둔다: `sh.gxGoMap`.
// 예전 덧붙임 스크립트에서 옮겨 온 값(GxFt, gxLog, gxLy …)도 여기 있다. window 에 남은 5종과 그 이유는 docs/frontend-legacy.md.
export const sh = {};
