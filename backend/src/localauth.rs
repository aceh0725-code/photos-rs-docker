//! 자체 계정 방식 (AUTH_MODE=local): 시놀로지(DSM) 없이 앱이 계정·비밀번호를 직접 관리한다.
//!
//! - 계정은 local_users 표에 있고 비밀번호는 scrypt 로 섞어서만 보관한다.
//! - 폴더 권한은 소스 종류가 정한다: shared 는 모든 계정, homes/<계정>/Photos 는 그 계정만 (authz.rs 의 후보 규칙).
//!   DSM 에 한 번 더 묻던 단계는 여기서는 언제나 "허용"이다.
//! - 업로드는 DSM 에 맡기지 않고 연결된 폴더에 바로 쓴다 (폴더가 읽기 전용으로 연결돼 있으면 실패한다).
use std::path::{Path, PathBuf};

use deadpool_postgres::Pool;

use crate::args;
use crate::config::{Source, HOMES_PHOTO_DIR};
use crate::db::{self, Db, RowExt};

pub const SID_PREFIX: &str = "local:";
pub const MIN_PASSWORD_CHARS: usize = 8;

#[derive(Clone)]
pub struct LocalAuth {
    pub pool: Pool,
    pub sources: Vec<Source>,
}

/// 계정 이름: 소문자·숫자로 시작, 소문자·숫자·._- 만, 1~32자. 폴더 이름으로도 쓰이므로 좁게 잡는다.
pub fn account_ok(a: &str) -> bool {
    let n = a.len();
    (1..=32).contains(&n)
        && a.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
        && a.chars().next().map(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).unwrap_or(false)
        && !a.contains("..")
        // 앱 폴더 바로 아래의 예전 구조 폴더 이름과 겹치면 안 된다
        && !crate::config::LIBRARY_RESERVED.contains(&a)
}

/// 앱 폴더 안에서 계정 폴더 이름으로 쓸 수 있는가 (시놀로지 계정은 앱 계정보다 이름이 넓다: 대문자(소문자로 바꿔 쓴다)·@ 가능)
pub fn folder_name_ok(a: &str) -> bool {
    let n = a.chars().count();
    (1..=64).contains(&n)
        && a.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._@-".contains(c))
        && !a.starts_with('.')
        && !a.contains("..")
        && !crate::config::LIBRARY_RESERVED.contains(&a)
}

fn warn_once(msg: &str) {
    static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        tracing::warn!("{msg}");
    }
}

pub fn password_ok(p: &str) -> bool {
    let n = p.chars().count();
    (MIN_PASSWORD_CHARS..=crate::auth::MAX_PASSWORD_LENGTH).contains(&n)
}

async fn hash(pw: String) -> anyhow::Result<String> {
    let h = tokio::task::spawn_blocking(move || crate::api::links::hash_pw(&pw)).await?;
    if h.rsplit('$').next().map(|x| x.is_empty()).unwrap_or(true) {
        anyhow::bail!("password hash failed");
    }
    Ok(h)
}

async fn verify(pw: String, stored: String) -> bool {
    tokio::task::spawn_blocking(move || {
        !stored.rsplit('$').next().map(|x| x.is_empty()).unwrap_or(true) && crate::api::links::check_pw(&pw, &stored)
    })
    .await
    .unwrap_or(false)
}

/// 없는 계정에도 같은 시간이 걸리게 견줄 값 (계정이 있는지 응답 시간으로 알아내지 못하게)
const DUMMY: &str = "s1$00000000000000000000000000000000$0000000000000000000000000000000000000000000000000000000000000000";

pub struct LocalUser {
    pub account: String,
    pub is_admin: bool,
}

pub enum LocalLogin {
    Ok(LocalUser),
    /// 앱 계정은 있는데 비밀번호가 틀렸다
    Wrong,
    /// 그런 앱 계정이 없다 (hybrid 에서는 시놀로지 계정으로 이어서 확인한다)
    NoAccount,
}

impl LocalAuth {
    pub async fn login(&self, account: &str, password: &str) -> anyhow::Result<LocalLogin> {
        let account = account.trim().to_lowercase();
        let row = {
            let conn = db::get(&self.pool).await?;
            conn.q1("SELECT account, is_admin, pw_hash FROM local_users WHERE account = %s", args![account]).await?
        };
        match row {
            Some(r) => {
                if verify(password.to_string(), r.s(2)).await {
                    Ok(LocalLogin::Ok(LocalUser { account: r.s(0), is_admin: r.bool(1) }))
                } else {
                    Ok(LocalLogin::Wrong)
                }
            }
            None => {
                verify(password.to_string(), DUMMY.to_string()).await;
                Ok(LocalLogin::NoAccount)
            }
        }
    }

    /// 그 이름의 앱 계정이 있는가
    pub async fn exists(&self, account: &str) -> anyhow::Result<bool> {
        let conn = db::get(&self.pool).await?;
        Ok(conn.q1("SELECT 1 FROM local_users WHERE account = %s", args![account.trim().to_lowercase()]).await?.is_some())
    }

    pub async fn is_admin(&self, account: &str) -> bool {
        let Ok(conn) = db::get(&self.pool).await else { return false };
        matches!(conn.q1("SELECT is_admin FROM local_users WHERE account = %s", args![account.to_string()]).await, Ok(Some(r)) if r.bool(0))
    }

    pub async fn uid(&self, account: &str) -> Option<i64> {
        let conn = db::get(&self.pool).await.ok()?;
        conn.q1("SELECT uid FROM local_users WHERE account = %s", args![account.to_string()]).await.ok()?.map(|r| r.i64(0))
    }

    fn lib(&self) -> impl Iterator<Item = &Source> {
        self.sources.iter().filter(|s| s.local)
    }

    /// 앱 전용 폴더의 앱 안 경로(/@lib/<key>/...)를 실제 폴더 경로로 바꾼다. 앱 전용 소스 밖이거나 남의 개인 폴더면 None.
    pub fn real_dir(&self, account: &str, logical: &str) -> Option<PathBuf> {
        if account.is_empty() || !logical.starts_with(crate::config::LIB_PREFIX) || logical.contains('\0') || format!("{logical}/").contains("/../") {
            return None;
        }
        let rest = &logical[crate::config::LIB_PREFIX.len()..];
        let (key, rel) = rest.split_once('/').unwrap_or((rest, ""));
        let rel = rel.trim_matches('/');
        let src = self.lib().find(|s| s.key == key)?;
        // 폴더가 이 프로세스에 연결돼 있지 않으면(api 컨테이너에 붙이지 않았으면) 쓸 곳이 없다
        if !Path::new(&src.root).is_dir() {
            return None;
        }
        // 개인 폴더는 주인만, 그리고 <계정>/Photos 아래만
        if src.type_ == "homes" && src.owner_of(rel).as_deref() != Some(account.to_lowercase().as_str()) {
            return None;
        }
        let mut p = PathBuf::from(&src.root);
        if !rel.is_empty() {
            p.push(rel);
        }
        Some(p)
    }

    /// 앱 계정이 "내 폴더"로 올릴 때의 앱 안 경로: 앱 전용 개인 폴더 소스의 <계정>/<sub> (sub 예: Photos/Uploads/2026-11)
    pub fn home_dest(&self, account: &str, sub: &str) -> Option<String> {
        let src = self.lib().find(|s| s.type_ == "homes" && Path::new(&s.root).is_dir())?;
        // 계정 이름이 앱 폴더의 예약 이름과 겹치면 개인 폴더가 없다 (시놀로지 계정은 예전처럼 DSM 으로 올린다)
        if !src.allows_dir(account) {
            return None;
        }
        let sub = sub.trim_matches('/');
        // 앱 폴더(users/<계정>)에는 Photos 단계가 없다: Photos/Uploads/2026-11 → Uploads/2026-11
        let sub = if src.flat { sub.strip_prefix(&format!("{HOMES_PHOTO_DIR}/")).unwrap_or(sub) } else { sub };
        Some(format!("{}/{}/{}", src.dsm_path, account, sub))
    }

    /// 계정의 개인 폴더(앱 폴더의 <계정>)를 만든다. 폴더가 연결돼 있지 않으면 넘어가고, 만들 수 없으면 이유를 로그에 한 번 남긴다.
    /// 앱 계정은 만들 때, 시놀로지 계정은 로그인할 때와 폴더 목록을 불러올 때 부른다 (업그레이드 뒤 로그인을 유지한 기기도 폴더가 생기게).
    pub fn ensure_home(&self, account: &str) {
        let account = account.trim().to_lowercase();
        if !folder_name_ok(&account) {
            warn_once("account name cannot be used as a folder name in the app folder");
            return;
        }
        for s in self.lib().filter(|s| s.type_ == "homes" && Path::new(&s.root).is_dir()) {
            let p = if s.flat { Path::new(&s.root).join(&account) } else { Path::new(&s.root).join(&account).join(HOMES_PHOTO_DIR) };
            if p.is_dir() {
                continue;
            }
            if let Err(e) = std::fs::create_dir_all(&p) {
                warn_once(&format!("could not create the personal folder in the app folder ({}): the app folder must be writable by the api user", e.kind()));
            }
        }
    }

    /// 진단용: 이 계정의 앱 폴더 상태 (경로는 컨테이너 안 경로)
    pub fn home_state(&self, account: &str) -> serde_json::Value {
        let account = account.trim().to_lowercase();
        let w = |p: &Path| {
            std::ffi::CString::new(p.as_os_str().as_encoded_bytes()).map(|c| unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }).unwrap_or(false)
        };
        let items: Vec<_> = self
            .lib()
            .filter(|s| s.type_ == "homes")
            .map(|s| {
                let root = Path::new(&s.root);
                let home = if s.flat { root.join(&account) } else { root.join(&account).join(HOMES_PHOTO_DIR) };
                serde_json::json!({
                    "source": s.key, "root": s.root, "root_exists": root.is_dir(), "root_writable": w(root),
                    "home": home.display().to_string(), "home_exists": home.is_dir(), "home_writable": home.is_dir() && w(&home),
                    "name_ok": folder_name_ok(&account),
                })
            })
            .collect();
        serde_json::json!(items)
    }

    /// 앱 계정이 올릴 수 있는가: 앱 전용 개인 폴더가 이 프로세스에 연결돼 있어야 한다
    pub fn can_upload(sources: &[Source]) -> bool {
        sources.iter().any(|s| s.local && s.type_ == "homes" && Path::new(&s.root).is_dir())
    }

    /// 앱 계정에게 개인 폴더가 있는가 (없으면 화면에서 전체/개인/공유 고르기를 숨긴다)
    /// 앱 계정에게 전체/개인/공유 고르기가 뜻이 있는가: 개인 폴더와 공용 폴더가 둘 다 있을 때만.
    /// (0.78.0 부터 앱 폴더는 개인 전용이라, 앱 계정은 보통 개인 사진만 본다)
    pub fn has_scopes(&self) -> bool {
        self.has_personal() && self.lib().any(|s| s.type_ == "shared")
    }

    pub fn has_personal(&self) -> bool {
        self.lib().any(|s| s.type_ == "homes")
    }
}

/// 파일을 폴더에 넣는다. 같은 이름이 있으면 Ok(false). 다 쓴 뒤에 제 이름으로 바꿔서 반쯤 쓴 파일이 보이지 않게 한다.
/// 0.80.0: 앱 폴더의 사진 삭제 = 내 폴더의 #recycle/<같은 하위 경로> 로 옮긴다 (색인에서 빠지는 폴더). 같은 이름이 있으면 " (n)" 을 붙인다.
/// 0.81.0: 앱 폴더의 폴더 삭제 = 내 폴더의 #recycle/<같은 하위 경로> 로 통째로 옮긴다 (링크·내 폴더 밖은 거절, 같은 이름이면 " (n)")
pub fn dir_to_recycle(home: &Path, dir: &Path, inner_rel: &str) -> std::io::Result<()> {
    let md = std::fs::symlink_metadata(dir)?;
    if !md.file_type().is_dir() {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidData));
    }
    let rel = Path::new(inner_rel);
    if rel.as_os_str().is_empty() || rel.is_absolute() || rel.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
    }
    if dir.strip_prefix(home).map(|r| r != rel).unwrap_or(true) || inner_rel.split('/').next() == Some("#recycle") {
        return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
    }
    let mut dest = home.join("#recycle").join(rel);
    if let Some(d) = dest.parent() {
        std::fs::create_dir_all(d)?;
    }
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("folder").to_string();
    let mut k = 1;
    while dest.exists() {
        dest.set_file_name(format!("{name} ({k})"));
        k += 1;
        if k > 999 {
            return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
        }
    }
    std::fs::rename(dir, &dest)
}

pub fn to_recycle(home: &Path, from: &Path, inner_rel: &str, expect_size: u64) -> std::io::Result<()> {
    // 링크를 따라가지 않고 본다: 일반 파일이고 크기가 색인한 그대로일 때만 옮긴다 (폴더·링크·바뀐 파일은 건드리지 않는다)
    let md = match std::fs::symlink_metadata(from) {
        Ok(m) => m,
        Err(e) => return Err(e),
    };
    if !md.file_type().is_file() || md.len() != expect_size {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidData));
    }
    if !from.starts_with(home) || from.strip_prefix(home).map(|r| r != Path::new(inner_rel)).unwrap_or(true) {
        return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
    }
    let rel = Path::new(inner_rel);
    if rel.is_absolute() || rel.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
    }
    let mut dest = home.join("#recycle").join(rel);
    if let Some(d) = dest.parent() {
        std::fs::create_dir_all(d)?;
    }
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
    let mut k = 1;
    while dest.exists() {
        dest.set_file_name(crate::api::upload::numbered(&name, k));
        k += 1;
        if k > 999 {
            return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
        }
    }
    std::fs::rename(from, &dest)
}

pub fn place_file(dir: &Path, filename: &str, from: &Path) -> std::io::Result<bool> {
    std::fs::create_dir_all(dir)?;
    let dest = dir.join(filename);
    if dest.exists() {
        return Ok(false);
    }
    let part = dir.join(format!(".{filename}.{}.part", hex::encode(crate::util::rand_bytes(4))));
    let r: std::io::Result<bool> = (|| {
        std::fs::copy(from, &part)?;
        // 임시 파일의 권한(0600)이 따라오므로 보통 파일 권한으로 바꾼다: worker 가 다른 계정으로 돌아도 읽을 수 있게
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o644))?;
        }
        // 이름이 이미 있으면 덮어쓰지 않는다 (hard_link 는 있으면 실패한다)
        match std::fs::hard_link(&part, &dest) {
            Ok(()) => {
                // 하드 링크로 생긴 파일은 폴더 감시(inotify)가 "다 쓴 파일"로 알아보지 못한다 (이미 있는 폴더에 올리면 색인이 안 됐다).
                // 쓰기로 열었다 닫아 그 신호를 낸다. 내용과 수정 시각은 바뀌지 않는다.
                drop(std::fs::OpenOptions::new().append(true).open(&dest));
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(_) => {
                // 하드 링크가 안 되는 파일 시스템: 없을 때만 새로 만들어 옮겨 쓴다
                let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&dest)?;
                let mut inp = std::fs::File::open(&part)?;
                std::io::copy(&mut inp, &mut out)?;
                Ok(true)
            }
        }
    })();
    let _ = std::fs::remove_file(&part);
    match r {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        other => other,
    }
}

// ---------------- 계정 관리 (관리자 화면·첫 설정)

pub async fn count(conn: &Db) -> Result<i64, db::DbError> {
    Ok(conn.q1("SELECT count(*) FROM local_users", args![]).await?.map(|r| r.i64(0)).unwrap_or(0))
}

/// 만들었으면 true, 같은 이름이 있으면 false
pub async fn create(conn: &Db, account: &str, password: &str, is_admin: bool) -> anyhow::Result<bool> {
    let h = hash(password.to_string()).await?;
    let n = conn
        .exec(
            "INSERT INTO local_users (account, pw_hash, is_admin) VALUES (%s, %s, %s) ON CONFLICT (account) DO NOTHING",
            args![account.to_string(), h, is_admin],
        )
        .await?;
    Ok(n > 0)
}

pub async fn set_password(conn: &Db, account: &str, password: &str) -> anyhow::Result<bool> {
    let h = hash(password.to_string()).await?;
    Ok(conn.exec("UPDATE local_users SET pw_hash = %s WHERE account = %s", args![h, account.to_string()]).await? > 0)
}

pub async fn check_password(conn: &Db, account: &str, password: &str) -> anyhow::Result<bool> {
    let Some(r) = conn.q1("SELECT pw_hash FROM local_users WHERE account = %s", args![account.to_string()]).await? else {
        return Ok(false);
    };
    Ok(verify(password.to_string(), r.s(0)).await)
}

/// `photos passwd <계정>`: 비밀번호를 잊었을 때 서버에서 직접 새로 정한다 (자체 계정 방식 전용).
/// 새 비밀번호는 표준 입력 한 줄로 받는다. 없는 계정이면 관리자로 새로 만든다. 그 계정의 로그인은 모두 끊긴다.
pub async fn cli_passwd(account: Option<&str>) -> anyhow::Result<()> {
    let st = crate::config::load_settings()?;
    if !st.auth_local {
        anyhow::bail!("앱 계정을 쓰는 방식(AUTH_MODE=local 또는 hybrid)에서만 쓸 수 있다. 시놀로지 계정의 비밀번호는 DSM 에서 바꾼다");
    }
    let account = account.unwrap_or("").trim().to_lowercase();
    if !account_ok(&account) {
        anyhow::bail!("usage: photos passwd <account>  (계정: 영문 소문자·숫자·._-)");
    }
    eprintln!("{account} 의 새 비밀번호 ({MIN_PASSWORD_CHARS}자 이상) 를 입력하고 Enter:");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    let pw = line.trim_end_matches(['\r', '\n']).to_string();
    if !password_ok(&pw) {
        anyhow::bail!("비밀번호는 {MIN_PASSWORD_CHARS}자 이상이어야 한다");
    }
    crate::db::ensure_schema(&st.database_url).await?;
    let pool = db::make_pool(&st.database_url, 1, std::time::Duration::from_secs(30))?;
    let conn = db::get(&pool).await?;
    if set_password(&conn, &account, &pw).await? {
        // 실행 중인 api 는 세션을 잠깐(캐시 시간만큼) 더 기억할 수 있다
        conn.exec(
            "UPDATE sessions SET revoked_at = now() WHERE revoked_at IS NULL AND user_id IN (SELECT id FROM users WHERE dsm_account = %s)",
            args![account.clone()],
        )
        .await?;
        println!("{account} 의 비밀번호를 바꿨다. 이 계정으로 로그인한 기기는 다시 로그인해야 한다.");
    } else {
        create(&conn, &account, &pw, true).await?;
        println!("{account} 계정이 없어서 관리자로 새로 만들었다.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn la(sources: &str) -> LocalAuth {
        let st = crate::config::test_settings_local(sources);
        let pool = db::make_pool("postgres://u@127.0.0.1:1/t", 1, std::time::Duration::from_secs(1)).unwrap();
        LocalAuth { pool, sources: st.sources.clone() }
    }

    #[test]
    fn account_names() {
        for ok in ["alice", "a", "bob-2", "kim.min-su", "0x"] {
            assert!(account_ok(ok), "{ok}");
        }
        for bad in ["", "Alice", ".hidden", "a/b", "a..b", "a b", "-x", &"a".repeat(33), "한글"] {
            assert!(!account_ok(bad), "{bad}");
        }
    }

    #[tokio::test]
    async fn real_dir_maps_only_inside_library_and_own_home() {
        let d = tempfile::tempdir().unwrap();
        let (ph, hm) = (d.path().join("photo"), d.path().join("homes"));
        std::fs::create_dir_all(&ph).unwrap();
        std::fs::create_dir_all(&hm).unwrap();
        let a = la(&format!("photo:shared:{},homes:homes:{}", ph.display(), hm.display()));
        assert_eq!(a.home_dest("alice", "/Photos/Uploads/2026-11").as_deref(), Some("/@lib/homes/alice/Photos/Uploads/2026-11"));
        assert_eq!(a.real_dir("alice", "/@lib/homes/alice/Photos/Uploads/2026-11").unwrap(), hm.join("alice/Photos/Uploads/2026-11"));
        assert_eq!(a.real_dir("alice", "/@lib/photo/trip").unwrap(), ph.join("trip"));
        assert_eq!(a.real_dir("alice", "/@lib/photo").unwrap(), ph);
        // 남의 개인 폴더, Photos 밖, 소스 밖, 위로 올라가기는 안 된다
        assert!(a.real_dir("alice", "/@lib/homes/bob/Photos/x").is_none());
        assert!(a.real_dir("alice", "/@lib/homes/alice/Documents").is_none());
        assert!(a.real_dir("alice", "/@lib/homes").is_none());
        assert!(a.real_dir("alice", "/etc").is_none());
        assert!(a.real_dir("alice", "/photo/trip").is_none());
        assert!(a.real_dir("alice", "/@lib/photo/../../etc").is_none());
        assert!(a.real_dir("alice", "/@lib/nosuch/x").is_none());
        assert!(a.real_dir("", "/@lib/photo").is_none());
        assert!(a.has_personal());
        assert!(!la(&format!("photo:shared:{}", ph.display())).has_personal());
        // 연결되지 않은 폴더로는 쓰지 않는다
        assert!(la("photo:shared:/nonexistent-photo-root").real_dir("alice", "/@lib/photo").is_none());
        assert!(LocalAuth::can_upload(&a.sources));
        assert!(!LocalAuth::can_upload(&la("homes:homes:/nonexistent-homes-root").sources));
        // hybrid: 시놀로지 소스로는 직접 쓰지 않는다
        let st = crate::config::test_settings_mode("hybrid", &format!("photo:shared:{}=/photo", ph.display()), &d.path().display().to_string());
        let h = LocalAuth { pool: a.pool.clone(), sources: st.sources.clone() };
        assert!(h.real_dir("alice", "/photo").is_none());
        assert!(h.real_dir("alice", "/@lib/photo/x").is_none());
        // 앱 폴더: <계정> 이 곧 개인 폴더 (공용 폴더 없음)
        assert!(h.real_dir("alice", "/@lib/library/x").is_none());
        assert!(h.real_dir("alice", "/@lib/library-homes/shared/x").is_none());
        assert!(!h.has_scopes() && a.has_scopes());
        let us = d.path().to_path_buf();
        assert_eq!(h.real_dir("Alice", "/@lib/library-homes/alice/trip").unwrap(), us.join("alice/trip"));
        assert!(h.real_dir("alice", "/@lib/library-homes/bob/trip").is_none());
        assert_eq!(h.home_dest("alice", "/Photos/Uploads/2026-11").as_deref(), Some("/@lib/library-homes/alice/Uploads/2026-11"));
    }

    #[test]
    fn place_file_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src.bin");
        std::fs::write(&src, b"one").unwrap();
        let dir = d.path().join("a/b");
        assert!(place_file(&dir, "p.jpg", &src).unwrap());
        std::fs::write(&src, b"two").unwrap();
        assert!(!place_file(&dir, "p.jpg", &src).unwrap());
        assert_eq!(std::fs::read(dir.join("p.jpg")).unwrap(), b"one");
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join("p.jpg")).unwrap().permissions().mode() & 0o777, 0o644);
        }
        // 임시 파일이 남지 않는다
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn password_hash_round_trip() {
        let h = hash("correct horse".into()).await.unwrap();
        assert!(verify("correct horse".into(), h.clone()).await);
        assert!(!verify("wrong".into(), h).await);
        assert!(!verify("x".into(), DUMMY.into()).await);
        assert!(!verify("".into(), "s1$00$".into()).await);
    }
}

#[cfg(test)]
mod recycle_tests {
    use super::to_recycle;

    #[test]
    fn moves_only_the_exact_unchanged_file() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("mina");
        std::fs::create_dir_all(home.join("a")).unwrap();
        std::fs::write(home.join("a/x.jpg"), b"12345").unwrap();
        std::fs::write(home.join("a/y.jpg"), b"other").unwrap();
        // 크기가 다르면(바뀐 파일) 옮기지 않는다
        assert!(to_recycle(&home, &home.join("a/x.jpg"), "a/x.jpg", 4).is_err());
        // 폴더는 옮기지 않는다
        assert!(to_recycle(&home, &home.join("a"), "a", 0).is_err());
        // 경로 계산이 어긋나면 옮기지 않는다
        assert!(to_recycle(&home, &home.join("a/x.jpg"), "a/y.jpg", 5).is_err());
        assert!(to_recycle(&home, &home.join("a/x.jpg"), "../x.jpg", 5).is_err());
        // 링크는 따라가지 않는다
        std::os::unix::fs::symlink(home.join("a/y.jpg"), home.join("a/l.jpg")).unwrap();
        assert!(to_recycle(&home, &home.join("a/l.jpg"), "a/l.jpg", 5).is_err());
        // 맞으면 그 파일 하나만 #recycle 로
        to_recycle(&home, &home.join("a/x.jpg"), "a/x.jpg", 5).unwrap();
        assert!(!home.join("a/x.jpg").exists());
        assert!(home.join("#recycle/a/x.jpg").is_file());
        assert!(home.join("a/y.jpg").is_file());
        // 같은 이름이 또 지워지면 번호를 붙여 덮어쓰지 않는다
        std::fs::write(home.join("a/x.jpg"), b"abc").unwrap();
        to_recycle(&home, &home.join("a/x.jpg"), "a/x.jpg", 3).unwrap();
        assert_eq!(std::fs::read(home.join("#recycle/a/x.jpg")).unwrap(), b"12345");
        assert_eq!(std::fs::read(home.join("#recycle/a/x (1).jpg")).unwrap(), b"abc");
    }
}
