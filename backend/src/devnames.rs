//! 기기 판매 이름 (0.88.19, 앱 요청): 모델 코드(SM-S911N, ILCE-7M4, FC3582)를 사람이 아는 이름(Galaxy S23, α7 IV, DJI Mini 3 Pro)으로.
//! - 휴대폰: Google Play 지원 기기 목록(공개 CSV, 매일 갱신)을 받아 "모델 → 판매 이름" 표로 줄여 DB(device_names)에 둔다.
//!   정기 폴링·크론은 없다: 사진 정보·검색 추천을 부를 때 표가 7일보다 오래됐으면 그때 한 번 뒤에서 받는다(실패하면 하루 뒤에 다시).
//!   보내는 것은 없다(공개 파일을 받기만 한다).
//! - 카메라: 구글 목록에 없는 코드형(소니·DJI)은 `worker::vdevice` 의 작은 표.
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};
use std::time::{Duration, Instant};

use crate::api::AppState;
use crate::db::RowExt;
use crate::worker::vdevice;

const URL: &str = "https://storage.googleapis.com/play_public/supported_devices.csv";
const MAX_AGE_DAYS: i64 = 7;
const RETRY: Duration = Duration::from_secs(24 * 3600);
const MAX_BYTES: usize = 32 << 20;

#[derive(Default)]
struct Table {
    names: HashMap<String, String>, // 대문자 모델 → 판매 이름
    loaded: bool,
    fresh: bool,
    busy: bool,
    tried: Option<Instant>,
}

static T: LazyLock<RwLock<Table>> = LazyLock::new(|| RwLock::new(Table::default()));

/// 표를 처음 쓸 때 DB 에서 읽고, 오래됐으면 뒤에서 새로 받는다. 응답을 기다리게 하지 않는다(처음 한 번의 DB 읽기만).
pub async fn ensure(st: &Arc<AppState>) {
    let (loaded, need) = {
        let t = T.read().unwrap();
        (t.loaded, !t.fresh && !t.busy && t.tried.map(|x| x.elapsed() > RETRY).unwrap_or(true))
    };
    if !loaded {
        let mut fresh = false;
        let mut names = HashMap::new();
        if let Ok(conn) = crate::db::get(&st.pool).await {
            if let Ok(Some(r)) = conn
                .q1(
                    "SELECT data, fetched_at > now() - make_interval(days => %s::int) FROM device_names WHERE id = 1",
                    crate::args![MAX_AGE_DAYS],
                )
                .await
            {
                names = parse_tsv(&r.s(0));
                fresh = r.bool(1);
            }
        }
        let mut t = T.write().unwrap();
        if !t.loaded {
            t.names = names;
            t.fresh = fresh;
            t.loaded = true;
        }
    }
    if !need || T.read().unwrap().fresh {
        return;
    }
    {
        let mut t = T.write().unwrap();
        if t.busy {
            return;
        }
        t.busy = true;
        t.tried = Some(Instant::now());
    }
    let st = st.clone();
    tokio::spawn(async move {
        let res = refresh(&st).await;
        let mut t = T.write().unwrap();
        t.busy = false;
        match res {
            Ok(names) => {
                tracing::info!(models = names.len(), "device names updated");
                t.names = names;
                t.fresh = true;
            }
            Err(e) => tracing::warn!("device names fetch failed: {e:#}"),
        }
    });
}

async fn refresh(st: &AppState) -> anyhow::Result<HashMap<String, String>> {
    let r = st.http.get(URL).timeout(Duration::from_secs(120)).send().await?.error_for_status()?;
    let b = r.bytes().await?;
    anyhow::ensure!(b.len() <= MAX_BYTES, "too large");
    let names = reduce(&decode_utf16(&b));
    anyhow::ensure!(names.len() > 1000, "too few rows: {}", names.len());
    let tsv = to_tsv(&names);
    let conn = crate::db::get(&st.pool).await?;
    conn.exec(
        "INSERT INTO device_names (id, fetched_at, data) VALUES (1, now(), %s) ON CONFLICT (id) DO UPDATE SET fetched_at = now(), data = EXCLUDED.data",
        crate::args![tsv],
    )
    .await?;
    Ok(names)
}

fn decode_utf16(b: &[u8]) -> String {
    let b = b.strip_prefix(&[0xFF, 0xFE]).unwrap_or(b);
    let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&u)
}

/// CSV 한 줄 (따옴표·"" 처리)
fn csv_fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut q = false;
    let mut it = line.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if q && it.peek() == Some(&'"') => {
                cur.push('"');
                it.next();
            }
            '"' => q = !q,
            ',' if !q => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// 열: Retail Branding, Marketing Name, Device, Model. 같은 모델에 이름이 여럿이면 가장 흔한 것. 이름이 없거나 모델과 같으면 뺀다.
fn reduce(text: &str) -> HashMap<String, String> {
    let mut cnt: HashMap<String, HashMap<String, u32>> = HashMap::new();
    for line in text.lines().skip(1) {
        let f = csv_fields(line);
        if f.len() != 4 {
            continue;
        }
        let (name, model) = (clean(&f[1]), clean(&f[3]).to_uppercase());
        if name.is_empty() || model.is_empty() || name.to_uppercase() == model || model.len() > 64 || name.len() > 80 {
            continue;
        }
        *cnt.entry(model).or_default().entry(name).or_default() += 1;
    }
    cnt.into_iter()
        .filter_map(|(m, c)| c.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0))).map(|(n, _)| (m, n)))
        .collect()
}

fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn to_tsv(m: &HashMap<String, String>) -> String {
    let mut v: Vec<_> = m.iter().collect();
    v.sort();
    v.into_iter().map(|(a, b)| format!("{a}\t{b}\n")).collect()
}

fn parse_tsv(s: &str) -> HashMap<String, String> {
    s.lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// 판매 이름. 모르면 None (그때는 코드를 그대로 보인다). 이미 읽을 수 있는 이름(iPhone 15 Pro, Canon EOS R6)은 None.
pub fn name(make: Option<&str>, model: Option<&str>) -> Option<String> {
    let model = model.map(str::trim).filter(|m| !m.is_empty())?;
    let up = model.to_uppercase();
    let mk = vdevice::norm_make(make).unwrap_or_default();
    let n = vdevice::camera_code_name(&mk, &up).map(|s| s.to_string()).or_else(|| T.read().unwrap().names.get(&up).cloned())?;
    (n.to_uppercase() != up).then_some(n)
}

/// 한글 제품 이름을 영문으로 (소문자, 띄어쓰기는 그대로): "갤럭시 S26" → "galaxy s26"
pub fn translate(q: &str) -> String {
    let mut s = q.to_lowercase();
    for (k, v) in [("갤럭시", "galaxy"), ("아이폰", "iphone"), ("아이패드", "ipad"), ("픽셀", "pixel"), ("알파", "α"), ("폴드", "fold"), ("플립", "flip"), ("울트라", "ultra"), ("미니", "mini"), ("프로", "pro")] {
        s = s.replace(k, v);
    }
    s
}

/// 검색어 정규화: translate 뒤 띄어쓰기 없앰
pub fn norm_query(q: &str) -> String {
    translate(q).chars().filter(|c| !c.is_whitespace()).collect()
}

/// 판매 이름에 검색어가 들어간 모델 코드들 (대문자, 최대 n개). 짧은 검색어(2글자 미만)는 너무 많이 걸려 쓰지 않는다.
pub fn codes_for(q: &str, n: usize) -> Vec<String> {
    let qn = norm_query(q);
    if qn.chars().count() < 2 {
        return vec![];
    }
    let hit = |name: &str| norm_query(name).contains(&qn);
    let mut out: Vec<String> = vdevice::camera_codes().into_iter().filter(|(_, nm)| hit(nm)).map(|(c, _)| c.to_string()).collect();
    let t = T.read().unwrap();
    out.extend(t.names.iter().filter(|(_, nm)| hit(nm)).map(|(c, _)| c.clone()).take(n));
    out.truncate(n);
    out
}

/// 한글 브랜드 이름이 들어 있으면 그 제조사 이름들 (camera_make 와 ILIKE 로 맞춘다)
pub fn brand_makes(q: &str) -> Vec<&'static str> {
    const B: &[(&str, &[&str])] = &[
        ("삼성", &["samsung"]),
        ("소니", &["sony"]),
        ("캐논", &["canon"]),
        ("니콘", &["nikon"]),
        ("후지", &["fuji"]),
        ("디제이아이", &["dji"]),
        ("고프로", &["gopro"]),
        ("애플", &["apple"]),
        ("샤오미", &["xiaomi"]),
        ("구글", &["google"]),
        ("파나소닉", &["panasonic"]),
        ("올림푸스", &["olympus", "om digital"]),
        ("라이카", &["leica"]),
        ("리코", &["ricoh"]),
        ("펜탁스", &["pentax"]),
        ("엘지", &["lg"]),
        ("화웨이", &["huawei"]),
        ("인스타360", &["insta360"]),
        ("하셀블라드", &["hasselblad"]),
    ];
    B.iter().filter(|(k, _)| q.contains(k)).flat_map(|(_, v)| v.iter().copied()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reduce_csv() {
        let text = "Retail Branding,Marketing Name,Device,Model\n\"Samsung\",\"Galaxy S23\",\"dm1q\",\"SM-S911N\"\n\"Samsung\",\"Galaxy S23\",\"dm1q\",\"SM-S911N\"\n\"Samsung\",\"Galaxy S23 5G\",\"dm1q\",\"SM-S911N\"\n\"\",\"\",\"FJL21\",\"FJL21\"\n\"X\",\"Say \"\"hi\"\"\",\"d\",\"M1\"\n";
        let m = reduce(text);
        assert_eq!(m.get("SM-S911N").map(|s| s.as_str()), Some("Galaxy S23"));
        assert_eq!(m.get("M1").map(|s| s.as_str()), Some("Say \"hi\""));
        assert!(!m.contains_key("FJL21"));
        assert_eq!(parse_tsv(&to_tsv(&m)), m);
        let mut u16b = vec![0xFF, 0xFE];
        for c in "a,b".encode_utf16() {
            u16b.extend(c.to_le_bytes());
        }
        assert_eq!(decode_utf16(&u16b), "a,b");
    }
    #[test]
    fn names_and_search() {
        T.write().unwrap().names.insert("SM-S911N".into(), "Galaxy S23".into());
        assert_eq!(name(Some("samsung"), Some("SM-S911N")).as_deref(), Some("Galaxy S23"));
        assert_eq!(name(Some("SONY"), Some("ILCE-7M4")).as_deref(), Some("\u{3b1}7 IV"));
        assert_eq!(name(Some("DJI"), Some("FC3582")).as_deref(), Some("DJI Mini 3 Pro"));
        assert_eq!(name(Some("Apple"), Some("iPhone 15 Pro")), None);
        assert!(codes_for("갤럭시 S23", 100).contains(&"SM-S911N".to_string()));
        assert!(codes_for("s23", 100).contains(&"SM-S911N".to_string()));
        assert!(codes_for("α7 IV", 100).contains(&"ILCE-7M4".to_string()));
        assert!(codes_for("s", 100).is_empty());
        assert_eq!(brand_makes("소니 카메라"), vec!["sony"]);
        assert_eq!(translate("갤럭시 S26 울트라"), "galaxy s26 ultra");
    }
}
