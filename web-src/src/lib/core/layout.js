export const gxW0 = Math.max(window.innerWidth || 0, 0),
  gridColumnSteps = gxW0 >= 1000 ? [5, 7, 9, 12] : gxW0 >= 700 ? [4, 5, 7, 9] : [3, 4, 5, 7],
  gxDC = gxW0 >= 1000 ? 7 : gxW0 >= 700 ? 5 : 3; // 0.87.8: 폰은 앱처럼 3열로 시작
