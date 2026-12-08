// 0.88.0: 계정별 용량 한도 화면에서 함께 쓰는 크기 표기 (서버 저장공간 화면과 같은 10진 단위)
export const qfb = (n) => (n >= 1e12 ? (n / 1e12).toFixed(2) + " TB" : n >= 1e9 ? (n / 1e9).toFixed(1) + " GB" : n >= 1e6 ? Math.round(n / 1e6) + " MB" : Math.round((n || 0) / 1e3) + " KB");
