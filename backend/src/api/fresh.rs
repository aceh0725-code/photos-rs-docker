//! 발견 > 기록의 "새 기록" (예전 api/fresh.py): 사진 자료에서 그때그때 다른 이야기를 뽑아 카드로 만든다.
//! fx 값이 같으면 같은 결과. 카드의 사진 묶음은 g(range/place/cam/dates)로 나타내고, kind 는 g 를 담은 토큰이다.
use std::io::{Read, Write};

use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use serde_json::{json, Map, Value as J};

use super::discover::{cover_of, runq};
use super::envstats::Scope;
use crate::db::{Arg, Db, RowExt};
use crate::util::{commas_f, commas_i};

const WD: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];
const N_CARDS: usize = 6;

pub fn token(g: &J) -> String {
    let raw = crate::util::py_json_dumps(g, true, true);
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = e.write_all(raw.as_bytes());
    let z = e.finish().unwrap_or_default();
    format!("fx-{}", crate::util::b64url_nopad(&z))
}

pub fn untoken(kind: &str) -> Option<J> {
    if !kind.starts_with("fx-") || kind.len() > 1500 {
        return None;
    }
    let z = crate::util::b64url_decode(&kind[3..])?;
    let mut d = flate2::read::ZlibDecoder::new(&z[..]).take(20000);
    let mut s = Vec::new();
    d.read_to_end(&mut s).ok()?;
    let g: J = serde_json::from_slice(&s).ok()?;
    match g.get("m")?.as_str()? {
        "range" => {
            crate::web::parse_dt(g.get("f")?.as_str()?)?;
            crate::web::parse_dt(g.get("t")?.as_str()?)?;
        }
        "place" => {
            g.get("la")?.as_f64()?;
            g.get("lo")?.as_f64()?;
        }
        "cam" => {
            g.get("c")?;
        }
        "dates" => {
            let a = g.get("d")?.as_array()?;
            if a.is_empty() || a.len() > 60 {
                return None;
            }
            for x in a {
                NaiveDate::parse_from_str(x.as_str()?, "%Y-%m-%d").ok()?;
            }
        }
        _ => return None,
    }
    Some(g)
}

/// 사진 묶음 g -> (조건 식, 더할 파라미터)
pub fn g_cond(g: &J) -> Option<(&'static str, Vec<(&'static str, Arg)>)> {
    match g.get("m")?.as_str()? {
        "range" => {
            let f = crate::web::parse_dt(g.get("f")?.as_str()?)?.0;
            let t = crate::web::parse_dt(g.get("t")?.as_str()?)?.0;
            Some(("v.t >= %(gf)s AND v.t < %(gt)s", vec![("gf", f.into()), ("gt", t.into())]))
        }
        "place" => {
            let la = g.get("la")?.as_f64()?;
            let lo = g.get("lo")?.as_f64()?;
            Some((
                "m.gps_latitude >= %(la0)s AND m.gps_latitude < %(la1)s AND m.gps_longitude >= %(lo0)s AND m.gps_longitude < %(lo1)s",
                vec![("la0", (la - 0.005).into()), ("la1", (la + 0.005).into()), ("lo0", (lo - 0.005).into()), ("lo1", (lo + 0.005).into())],
            ))
        }
        "cam" => {
            let c = match g.get("c")? {
                J::String(s) => s.clone(),
                other => other.to_string(),
            };
            Some(("m.camera_model = %(cam)s", vec![("cam", c.into())]))
        }
        "dates" => {
            let d: Vec<String> = g.get("d")?.as_array()?.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
            Some(("(v.t AT TIME ZONE %(tz)s)::date = ANY(%(dates)s::date[])", vec![("dates", d.into())]))
        }
        _ => None,
    }
}

pub fn day_txt(d: NaiveDate) -> String {
    format!("{}년 {}월 {}일 {}요일", d.year(), d.month(), d.day(), WD[d.weekday().num_days_from_monday() as usize])
}

pub fn local_midnight(d: NaiveDate, tz: &Tz) -> DateTime<Tz> {
    let n = d.and_hms_opt(0, 0, 0).unwrap();
    tz.from_local_datetime(&n).earliest().or_else(|| tz.from_local_datetime(&(n + chrono::Duration::hours(1))).earliest()).unwrap_or_else(|| tz.from_utc_datetime(&n))
}

fn range_day(d: NaiveDate, tz: &Tz, d2: Option<NaiveDate>) -> J {
    let a = local_midnight(d, tz);
    let b = local_midnight(d2.unwrap_or(d) + chrono::Duration::days(1), tz);
    json!({"m": "range", "f": crate::util::py_isoformat_fixed(&a), "t": crate::util::py_isoformat_fixed(&b)})
}

struct Gen {
    title: String,
    headline: String,
    sub: String,
    g: J,
    n: Option<i64>,
    geo: Option<J>,
}

type Day = (NaiveDate, i64, DateTime<Utc>, DateTime<Utc>);

struct C<'a> {
    conn: &'a mut Db,
    sc: &'a Scope,
    p: Vec<(&'static str, Arg)>,
    tz: Tz,
    rng: crate::util::PyRandom,
    today: NaiveDate,
    days: Option<Vec<Day>>,
}

impl C<'_> {
    async fn q(&mut self, sql: &str, extra: Vec<(&'static str, Arg)>) -> anyhow::Result<Vec<tokio_postgres::Row>> {
        let mut p = self.p.clone();
        p.extend(extra);
        runq(self.conn, &self.sc.fill(sql), p).await
    }
    async fn days(&mut self) -> anyhow::Result<Vec<Day>> {
        if self.days.is_none() {
            let rows = self.q("{with_}\nSELECT (v.t AT TIME ZONE %(tz)s)::date, count(*), min(v.t), max(v.t) FROM {base} WHERE {where} GROUP BY 1 ORDER BY 1", vec![]).await?;
            self.days = Some(rows.iter().filter_map(|r| Some((r.odate(0)?, r.i64(1), r.ts(2), r.ts(3)))).collect());
        }
        Ok(self.days.clone().unwrap())
    }
    fn pick<T: Clone>(&mut self, v: &[T]) -> T {
        v[self.rng.below(v.len())].clone()
    }
}

fn gen_of(title: String, headline: String, sub: String, g: J, n: Option<i64>) -> Option<Gen> {
    Some(Gen { title, headline, sub, g, n, geo: None })
}

async fn g_busy(c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    let mut ds = c.days().await?;
    ds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let ds: Vec<Day> = ds.into_iter().filter(|r| r.1 >= 6).collect();
    if ds.len() < 4 {
        return Ok(None);
    }
    let k = c.rng.randrange(1, ds.len().min(25));
    let (d, n) = (ds[k].0, ds[k].1);
    Ok(gen_of(format!("사진을 많이 남긴 날 {}위", k + 1), format!("하루 {}장", commas_i(n)), day_txt(d), range_day(d, &c.tz, None), Some(n)))
}

async fn g_gap(c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    let ds = c.days().await?;
    let mut gaps: Vec<(i64, NaiveDate, NaiveDate)> = (1..ds.len()).map(|i| ((ds[i].0 - ds[i - 1].0).num_days(), ds[i].0, ds[i - 1].0)).collect();
    gaps.sort();
    let gaps: Vec<_> = gaps.into_iter().filter(|x| x.0 >= 14).collect();
    if gaps.is_empty() {
        return Ok(None);
    }
    let tail = &gaps[gaps.len().saturating_sub(8)..];
    let (n, after, before) = c.pick(tail);
    Ok(gen_of("오랜 쉼 뒤 다시 찍은 날".into(), format!("{}일 만에", commas_i(n)), format!("{} 다음, {}", day_txt(before), day_txt(after)), range_day(after, &c.tz, None), None))
}

async fn g_streak(c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    let ds: Vec<NaiveDate> = c.days().await?.iter().map(|r| r.0).collect();
    let mut runs = Vec::new();
    let mut s = 0usize;
    for i in 1..=ds.len() {
        if i == ds.len() || (ds[i] - ds[i - 1]).num_days() != 1 {
            if i - s >= 3 {
                runs.push((ds[s], ds[i - 1], i - s));
            }
            s = i;
        }
    }
    if runs.is_empty() {
        return Ok(None);
    }
    let (a, b, n) = c.pick(&runs);
    Ok(gen_of(
        "쉬지 않고 이어 찍은 날들".into(),
        format!("{n}일 연속"),
        format!("{}월 {}일부터 {}월 {}일까지 ({}년)", a.month(), a.day(), b.month(), b.day(), a.year()),
        range_day(a, &c.tz, Some(b)),
        None,
    ))
}

async fn g_month(c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    let ds = c.days().await?;
    let mut keys: Vec<(i32, u32)> = Vec::new();
    let mut by: std::collections::HashMap<(i32, u32), (i64, i64)> = std::collections::HashMap::new();
    for (d, n, _, _) in &ds {
        let k = (d.year(), d.month());
        if !by.contains_key(&k) {
            keys.push(k);
        }
        let e = by.entry(k).or_insert((0, 0));
        e.0 += n;
        e.1 += 1;
    }
    let cand: Vec<((i32, u32), (i64, i64))> = keys.iter().map(|k| (*k, by[k])).filter(|(_, v)| v.0 >= 10).collect();
    if cand.len() < 3 {
        return Ok(None);
    }
    let ((y, mo), (n, nd)) = c.pick(&cand);
    let a = NaiveDate::from_ymd_opt(y, mo, 1).unwrap();
    let b = NaiveDate::from_ymd_opt(y + if mo == 12 { 1 } else { 0 }, mo % 12 + 1, 1).unwrap() - chrono::Duration::days(1);
    Ok(gen_of("그 달의 이야기".into(), format!("{y}년 {mo}월"), format!("{nd}일 동안 {}장", commas_i(n)), range_day(a, &c.tz, Some(b)), Some(n)))
}

async fn g_sameday(c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    let ds = c.days().await?;
    let mut keys: Vec<(u32, u32)> = Vec::new();
    let mut by: std::collections::HashMap<(u32, u32), Vec<NaiveDate>> = std::collections::HashMap::new();
    for (d, _, _, _) in &ds {
        let k = (d.month(), d.day());
        if !by.contains_key(&k) {
            keys.push(k);
        }
        by.entry(k).or_default().push(*d);
    }
    let today = (c.today.month(), c.today.day());
    let cand: Vec<((u32, u32), Vec<NaiveDate>)> = keys.iter().filter(|k| by[*k].len() >= 2 && **k != today).map(|k| (*k, by[k].clone())).collect();
    if cand.is_empty() {
        return Ok(None);
    }
    let ((m, d), mut v) = c.pick(&cand);
    v.sort();
    let v: Vec<NaiveDate> = v[v.len().saturating_sub(20)..].to_vec();
    Ok(gen_of(
        "해마다 이 날".into(),
        format!("{m}월 {d}일"),
        format!("{}년부터 {}번의 해에 사진이 있어요", v[0].year(), v.len()),
        json!({"m": "dates", "d": v.iter().map(|x| x.format("%Y-%m-%d").to_string()).collect::<Vec<_>>()}),
        None,
    ))
}

async fn g_longday(c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    let mut ds: Vec<Day> = c.days().await?.into_iter().filter(|r| r.1 >= 5).collect();
    ds.sort_by(|a, b| (b.3 - b.2).num_microseconds().cmp(&(a.3 - a.2).num_microseconds()));
    ds.truncate(15);
    if ds.is_empty() {
        return Ok(None);
    }
    let (d, n, a, b) = c.pick(&ds);
    let h = (b - a).num_microseconds().unwrap_or(0) as f64 / 1e6 / 3600.0;
    Ok(gen_of("하루를 길게 쓴 날".into(), format!("{h:.0}시간 동안"), format!("{} · {}장", day_txt(d), commas_i(n)), range_day(d, &c.tz, None), Some(n)))
}

async fn g_year_first(c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    let ds = c.days().await?;
    let mut ys: Vec<i32> = ds.iter().map(|r| r.0.year()).collect();
    ys.sort();
    ys.dedup();
    if ys.len() < 2 {
        return Ok(None);
    }
    let y = c.pick(&ys);
    let Some(first) = ds.iter().find(|r| r.0.year() == y) else { return Ok(None) };
    Ok(gen_of(
        format!("{y}년의 첫 사진"),
        format!("{y}년 {}월 {}일", first.0.month(), first.0.day()),
        format!("그 해 처음 남긴 날 · {}장", commas_i(first.1)),
        range_day(first.0, &c.tz, None),
        Some(first.1),
    ))
}

async fn g_milestone(c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    let tot = c.q("{with_}\nSELECT count(*) FROM {base} WHERE {where}", vec![]).await?.first().map(|r| r.i64(0)).unwrap_or(0);
    let marks: Vec<i64> = [100, 500, 1000, 2000, 5000, 10000, 20000, 30000, 50000, 100000].into_iter().filter(|m| *m <= tot).collect();
    if marks.is_empty() {
        return Ok(None);
    }
    let k = c.pick(&marks);
    let r = c.q("{with_}\nSELECT (v.t AT TIME ZONE %(tz)s)::date FROM {base} WHERE {where} ORDER BY v.t, v.asset_id OFFSET %(off)s LIMIT 1", vec![("off", (k - 1).into())]).await?;
    let Some(d) = r.first().and_then(|r| r.odate(0)) else { return Ok(None) };
    Ok(gen_of("사진 모음의 이정표".into(), format!("{}번째 사진", commas_i(k)), format!("{}에 찍었어요", day_txt(d)), range_day(d, &c.tz, None), None))
}

fn span(a: i32, b: i32) -> String {
    if a == b {
        format!("{a}년")
    } else {
        format!("{a}~{b}년")
    }
}

async fn g_place_many(c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    let rows = c
        .q(
            "{with_}\nSELECT round(m.gps_latitude::numeric, 2), round(m.gps_longitude::numeric, 2), count(*), count(DISTINCT (v.t AT TIME ZONE %(tz)s)::date), \
             min(v.t AT TIME ZONE %(tz)s), max(v.t AT TIME ZONE %(tz)s) FROM {base} WHERE {where} AND m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL \
             GROUP BY 1, 2 HAVING count(DISTINCT (v.t AT TIME ZONE %(tz)s)::date) >= 3 ORDER BY 4 DESC LIMIT 40",
            vec![],
        )
        .await?;
    if rows.len() < 3 {
        return Ok(None);
    }
    let i = c.rng.randrange(2, rows.len());
    let r = &rows[i];
    let (la, lo, n, nd) = (r.f64(0), r.f64(1), r.i64(2), r.i64(3));
    let (a, b) = (r.ts(4).year(), r.ts(5).year());
    Ok(Some(Gen {
        title: "자꾸 가게 되는 곳".into(),
        headline: format!("{nd}번 찾아간 곳"),
        sub: format!("{} · 사진 {}장", span(a, b), commas_i(n)),
        g: json!({"m": "place", "la": la, "lo": lo}),
        n: Some(n),
        geo: Some(json!([la, lo])),
    }))
}

async fn g_place_oneday(c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    let rows = c
        .q(
            "{with_}\nSELECT round(m.gps_latitude::numeric, 2), round(m.gps_longitude::numeric, 2), count(*), min((v.t AT TIME ZONE %(tz)s)::date) FROM {base} \
             WHERE {where} AND m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL GROUP BY 1, 2 \
             HAVING count(DISTINCT (v.t AT TIME ZONE %(tz)s)::date) = 1 AND count(*) >= 8 ORDER BY 3 DESC LIMIT 40",
            vec![],
        )
        .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let i = c.rng.below(rows.len());
    let r = &rows[i];
    let (la, lo, n) = (r.f64(0), r.f64(1), r.i64(2));
    let Some(d) = r.odate(3) else { return Ok(None) };
    Ok(Some(Gen {
        title: "딱 하루, 한 곳".into(),
        headline: format!("{}장을 한 번에", commas_i(n)),
        sub: format!("{} 이후 다시 가지 않은 곳", day_txt(d)),
        g: json!({"m": "place", "la": la, "lo": lo}),
        n: Some(n),
        geo: Some(json!([la, lo])),
    }))
}

async fn g_camera(c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    let rows = c
        .q(
            "{with_}\nSELECT m.camera_model, count(*), min(v.t AT TIME ZONE %(tz)s), max(v.t AT TIME ZONE %(tz)s) FROM {base} \
             WHERE {where} AND m.camera_model IS NOT NULL AND m.camera_model <> '' GROUP BY 1 HAVING count(*) >= 20 ORDER BY 2 DESC",
            vec![],
        )
        .await?;
    if rows.len() < 2 {
        return Ok(None);
    }
    let i = c.rng.below(rows.len());
    let r = &rows[i];
    let (cam, n) = (r.s(0), r.i64(1));
    Ok(gen_of("이 카메라의 시간".into(), cam.clone(), format!("{} · {}장", span(r.ts(2).year(), r.ts(3).year()), commas_i(n)), json!({"m": "cam", "c": cam}), Some(n)))
}

async fn g_far_day(c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    let home = c
        .q(
            "{with_}\nSELECT avg(m.gps_latitude), avg(m.gps_longitude) FROM {base} WHERE {where} AND m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL \
             GROUP BY round(m.gps_latitude::numeric, 1), round(m.gps_longitude::numeric, 1) ORDER BY count(*) DESC LIMIT 1",
            vec![],
        )
        .await?;
    let Some(h) = home.first() else { return Ok(None) };
    let (hl, ho) = (h.f64(0), h.f64(1));
    let rows = c
        .q(
            "{with_}\nSELECT d, max(km), count(*) FROM (SELECT (v.t AT TIME ZONE %(tz)s)::date AS d, 6371 * 2 * asin(sqrt(least(1, power(sin(radians(m.gps_latitude - %(hl)s) / 2), 2) \
             + cos(radians(%(hl)s)) * cos(radians(m.gps_latitude)) * power(sin(radians(m.gps_longitude - %(ho)s) / 2), 2)))) AS km FROM {base} \
             WHERE {where} AND m.gps_latitude IS NOT NULL AND m.gps_longitude IS NOT NULL) z GROUP BY d HAVING max(km) >= 30 ORDER BY 2 DESC LIMIT 30",
            vec![("hl", hl.into()), ("ho", ho.into())],
        )
        .await?;
    if rows.len() < 2 {
        return Ok(None);
    }
    let i = c.rng.randrange(1, rows.len());
    let r = &rows[i];
    let Some(d) = r.odate(0) else { return Ok(None) };
    let (km, n) = (r.f64(1), r.i64(2));
    Ok(gen_of(
        "멀리 떠난 날".into(),
        format!("집에서 {}km", commas_f(km, 0)),
        format!("{} · 사진이 가장 많은 동네에서 직선거리", day_txt(d)),
        range_day(d, &c.tz, None),
        Some(n),
    ))
}

async fn run_gen(i: usize, c: &mut C<'_>) -> anyhow::Result<Option<Gen>> {
    match i {
        0 => g_busy(c).await,
        1 => g_gap(c).await,
        2 => g_streak(c).await,
        3 => g_month(c).await,
        4 => g_sameday(c).await,
        5 => g_longday(c).await,
        6 => g_year_first(c).await,
        7 => g_milestone(c).await,
        8 => g_place_many(c).await,
        9 => g_place_oneday(c).await,
        10 => g_camera(c).await,
        _ => g_far_day(c).await,
    }
}

/// 무작위 순서로 만드는 법을 돌려 카드를 N_CARDS 장 모은다. (카드, 표지 사진 id)
pub async fn make(conn: &mut Db, sc: &Scope, p: Vec<(&'static str, Arg)>, tz: Tz, seed: &str) -> Vec<(Map<String, J>, uuid::Uuid)> {
    let mut rng = crate::util::PyRandom::from_str(seed);
    let mut gens: Vec<usize> = (0..12).collect();
    rng.shuffle(&mut gens);
    let today = Utc::now().with_timezone(&tz).date_naive();
    let mut c = C { conn, sc, p, tz, rng, today, days: None };
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for gi in gens {
        if out.len() >= N_CARDS {
            break;
        }
        let r = match run_gen(gi, &mut c).await {
            Ok(Some(r)) => r,
            Ok(None) => continue,
            Err(e) => {
                tracing::warn!("fresh gen {gi} failed ({e})");
                continue;
            }
        };
        let k = token(&r.g);
        if !seen.insert(k.clone()) {
            continue;
        }
        let cv = match cover_of(c.conn, sc, &c.p, &r.g).await {
            Ok(Some(cv)) => cv,
            _ => continue,
        };
        let mut m = Map::new();
        m.insert("kind".into(), J::String(k));
        m.insert("title".into(), J::String(r.title));
        m.insert("headline".into(), J::String(r.headline));
        m.insert("sub".into(), J::String(r.sub));
        m.insert("g".into(), r.g);
        m.insert("n".into(), r.n.map(J::from).unwrap_or(J::Null));
        m.insert("v".into(), J::Null);
        m.insert("d".into(), J::Null);
        m.insert("geo".into(), r.geo.unwrap_or(J::Null));
        m.insert("asset".into(), J::Null);
        m.insert("fresh".into(), J::Bool(true));
        out.push((m, cv));
    }
    out
}
