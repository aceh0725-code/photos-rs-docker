// 크게 보기를 닫을 때 사진이 돌아갈 칸을 찾는 공통 모듈 (0.70.3).
// 사진 칸을 가진 화면(앨범·폴더·기록·즐겨찾기/태그 결과 …)이 열려 있는 동안 등록해 두면, 뷰어가 닫힐 때 그 화면 안의 칸으로 줄어들며 돌아간다.
// 등록하지 않으면 문서 전체에서 같은 사진을 찾아, 아래에 깔린 다른 화면의 칸으로 잘못 돌아갈 수 있었다.
import { sh } from "./core/shared.js";

/**
 * @param {() => (Element|null)} getRoot 이 화면의 바깥 요소 (칸을 이 안에서만 찾는다)
 * @param {(ix:number)=>void} [reveal] 뷰어에서 넘긴 사진 번호의 칸이 화면 밖이면 보이게 스크롤
 * @returns {() => void} 화면이 사라질 때 부르는 정리 함수 (앞에 등록돼 있던 것을 되돌린다)
 */
export function viewerReturn(getRoot, reveal) {
  const pr = sh.gxReveal,
    pc = sh.gxCellRect;
  sh.gxCellRect = (id) => {
    const r = getRoot();
    const e = r && r.querySelector(`[data-gxid="${id}"]`);
    return e ? e.getBoundingClientRect() : null;
  };
  sh.gxReveal = reveal || null;
  return () => {
    sh.gxReveal = pr;
    sh.gxCellRect = pc;
  };
}
