//! 폴더 감시 (예전 watcher 컨테이너). 이제 worker 프로세스 안의 스레드 하나로 돈다.
//!
//! inotify 로 소스 트리의 디렉터리만 감시하고, 이벤트를 두 종류로 단순화해 debounce 뒤 작업으로 등록한다.
//!   file: 이 파일 경로를 다시 확인 (sync_path)   dir: 이 디렉터리 하위를 다시 확인 (sync_dir)
//! 실제로 무엇이 바뀌었는지는 작업이 판단한다. 파일 내용은 읽지 않는다. 큐가 넘치면 모든 소스를 다시 훑는다.
use std::collections::HashMap;
use std::os::unix::io::AsRawFd;
use std::sync::Arc;
use std::time::{Duration, Instant};

use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask};
use serde_json::json;

use crate::config::{Settings, Source};
use crate::filters::{is_ignored, is_media};
use crate::worker::Stop;

const DB_RETRY: Duration = Duration::from_secs(5);
const MAX_WAIT_MS: i64 = 1000;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    File,
    Dir,
}

#[derive(Debug)]
enum Change {
    Item(Kind, String, String),
    Overflow,
}

/// 같은 키의 이벤트를 합친다. 마지막 이벤트 뒤 delay 동안 조용하면 준비 완료.
pub struct Coalescer {
    delay: Duration,
    due: HashMap<(Kind, String, String), Instant>,
}

impl Coalescer {
    pub fn new(delay: f64) -> Self {
        Coalescer { delay: Duration::from_secs_f64(delay.max(0.0)), due: HashMap::new() }
    }
    pub fn touch(&mut self, key: (Kind, String, String), now: Instant, delay: Option<Duration>) {
        self.due.insert(key, now + delay.unwrap_or(self.delay));
    }
    pub fn pop_ready(&mut self, now: Instant) -> Vec<(Kind, String, String)> {
        let ready: Vec<_> = self.due.iter().filter(|(_, d)| **d <= now).map(|(k, _)| k.clone()).collect();
        for k in &ready {
            self.due.remove(k);
        }
        ready
    }
    pub fn next_due(&self) -> Option<Instant> {
        self.due.values().min().copied()
    }
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() { name.to_string() } else { format!("{parent}/{name}") }
}

fn file_events() -> EventMask {
    EventMask::CLOSE_WRITE | EventMask::MOVED_TO | EventMask::MOVED_FROM | EventMask::DELETE
}

struct Tree {
    ino: Inotify,
    sources: HashMap<String, Source>,
    wd_loc: HashMap<WatchDescriptor, (String, String)>,
    pending: Vec<Change>,
    unwatched: usize,
}

impl Tree {
    fn new(sources: &[Source]) -> std::io::Result<Self> {
        Ok(Tree {
            ino: Inotify::init()?,
            sources: sources.iter().map(|s| (s.key.clone(), s.clone())).collect(),
            wd_loc: HashMap::new(),
            pending: Vec::new(),
            unwatched: 0,
        })
    }

    fn abs(&self, key: &str, rel: &str) -> String {
        let root = &self.sources[key].root;
        if rel.is_empty() { root.clone() } else { format!("{root}/{rel}") }
    }

    fn add_tree(&mut self, key: &str, rel: &str) {
        let mut stack = vec![rel.to_string()];
        while let Some(cur) = stack.pop() {
            let path = self.abs(key, &cur);
            if !self.watch(key, &cur, &path) {
                continue;
            }
            let Ok(rd) = std::fs::read_dir(&path) else { continue };
            for e in rd.flatten() {
                let Ok(ft) = e.file_type() else { continue };
                if !ft.is_dir() {
                    continue;
                }
                let Some(name) = e.file_name().to_str().map(|s| s.to_string()) else { continue };
                let child = join(&cur, &name);
                if !is_ignored(&child) && self.sources[key].allows_dir(&child) {
                    stack.push(child);
                }
            }
        }
    }

    fn watch(&mut self, key: &str, rel: &str, path: &str) -> bool {
        let mask = WatchMask::CLOSE_WRITE
            | WatchMask::MOVED_TO
            | WatchMask::MOVED_FROM
            | WatchMask::DELETE
            | WatchMask::CREATE
            | WatchMask::DONT_FOLLOW
            | WatchMask::ONLYDIR;
        match self.ino.watches().add(path, mask) {
            Ok(wd) => {
                self.wd_loc.insert(wd, (key.to_string(), rel.to_string()));
                true
            }
            Err(e) if e.raw_os_error() == Some(libc::ENOSPC) => {
                self.unwatched += 1;
                tracing::error!("inotify watch limit reached (fs.inotify.max_user_watches); source={key}");
                // 실시간 감시는 못 하지만 한 번은 확인되게 한다. 이후는 주기적 보정이 맡는다.
                self.pending.push(Change::Item(Kind::Dir, key.to_string(), rel.to_string()));
                false
            }
            Err(_) => false,
        }
    }

    fn drop_under(&mut self, key: &str, rel: &str) {
        let prefix = format!("{rel}/");
        let gone: Vec<WatchDescriptor> = self
            .wd_loc
            .iter()
            .filter(|(_, (k, r))| k == key && (r == rel || r.starts_with(&prefix)))
            .map(|(wd, _)| wd.clone())
            .collect();
        for wd in gone {
            self.wd_loc.remove(&wd);
            let _ = self.ino.watches().remove(wd);
        }
    }

    fn read(&mut self, timeout_ms: i64) -> Vec<Change> {
        let mut changes = std::mem::take(&mut self.pending);
        let mut pfd = libc::pollfd { fd: self.ino.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let n = unsafe { libc::poll(&mut pfd, 1, timeout_ms.clamp(0, i32::MAX as i64) as i32) };
        if n <= 0 {
            return changes;
        }
        let mut buf = vec![0u8; 64 * 1024];
        let events: Vec<(WatchDescriptor, EventMask, Option<std::ffi::OsString>)> = match self.ino.read_events(&mut buf) {
            Ok(evs) => evs.map(|e| (e.wd.clone(), e.mask, e.name.map(|n| n.to_os_string()))).collect(),
            Err(_) => vec![],
        };
        for (wd, mask, name) in events {
            if mask.contains(EventMask::Q_OVERFLOW) {
                changes.push(Change::Overflow);
                continue;
            }
            if mask.contains(EventMask::IGNORED) {
                self.wd_loc.remove(&wd);
                continue;
            }
            let Some((key, parent)) = self.wd_loc.get(&wd).cloned() else { continue };
            let Some(name) = name else { continue };
            // UTF-8 이 아닌 이름은 DB 에 넣을 수 없다
            let Some(name) = name.to_str().map(|s| s.to_string()) else { continue };
            if name.is_empty() {
                continue;
            }
            let rel = join(&parent, &name);
            if is_ignored(&rel) {
                continue;
            }
            let (allows_dir, allows_file) = {
                let s = &self.sources[&key];
                (s.allows_dir(&rel), s.allows_file(&rel))
            };
            if mask.contains(EventMask::ISDIR) {
                if !allows_dir {
                    continue;
                }
                if mask.intersects(EventMask::CREATE | EventMask::MOVED_TO) {
                    self.add_tree(&key, &rel);
                }
                if mask.intersects(EventMask::MOVED_FROM | EventMask::DELETE) {
                    self.drop_under(&key, &rel);
                }
                changes.push(Change::Item(Kind::Dir, key, rel));
            } else if mask.intersects(file_events()) && is_media(&rel) && allows_file {
                changes.push(Change::Item(Kind::File, key, rel));
            }
        }
        changes.append(&mut self.pending);
        changes
    }
}

async fn enqueue(pool: &deadpool_postgres::Pool, kind: &Kind, source_key: &str, rel: &str) -> Result<(), crate::db::DbError> {
    let conn = crate::db::get(pool).await?;
    let jt = match kind {
        Kind::File => "sync_path",
        Kind::Dir => "sync_dir",
    };
    crate::jobs::enqueue_simple(&conn, jt, &format!("{jt}:{source_key}:{rel}"), json!({"source_key": source_key, "relative_path": rel})).await?;
    Ok(())
}

/// 감시를 돌린다 (블로킹: 전용 스레드에서 부른다). stop 이 켜지면 끝난다.
pub fn run(settings: Arc<Settings>, pool: deadpool_postgres::Pool, stop: Stop, rt: tokio::runtime::Handle) -> anyhow::Result<()> {
    let mut tree = Tree::new(&settings.sources)?;
    for s in &settings.sources {
        tree.add_tree(&s.key, "");
    }
    tracing::info!("watching sources={} directories={} unwatched={}", settings.sources.len(), tree.wd_loc.len(), tree.unwatched);
    let mut co = Coalescer::new(settings.watch_debounce_seconds);
    while !stop.is_set() {
        let wait = match co.next_due() {
            None => MAX_WAIT_MS,
            Some(d) => (d.saturating_duration_since(Instant::now()).as_millis() as i64).min(MAX_WAIT_MS),
        };
        for ch in tree.read(wait) {
            let now = Instant::now();
            match ch {
                Change::Overflow => {
                    tracing::warn!("inotify queue overflow; rescanning all sources");
                    for s in &settings.sources {
                        co.touch((Kind::Dir, s.key.clone(), String::new()), now, None);
                    }
                }
                Change::Item(k, s, r) => co.touch((k, s, r), now, None),
            }
        }
        let ready = co.pop_ready(Instant::now());
        for (i, item) in ready.iter().enumerate() {
            if let Err(e) = rt.block_on(enqueue(&pool, &item.0, &item.1, &item.2)) {
                // 이벤트를 잃지 않도록 남은 항목을 잠시 뒤 다시 시도한다
                tracing::warn!("db unavailable ({e}); retrying in {}s", DB_RETRY.as_secs());
                let now = Instant::now();
                for rest in &ready[i..] {
                    co.touch(rest.clone(), now, Some(DB_RETRY));
                }
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesce() {
        let mut c = Coalescer::new(1.0);
        let t = Instant::now();
        c.touch((Kind::File, "a".into(), "x.jpg".into()), t, None);
        c.touch((Kind::File, "a".into(), "x.jpg".into()), t + Duration::from_millis(500), None);
        assert!(c.pop_ready(t + Duration::from_millis(1200)).is_empty());
        assert_eq!(c.pop_ready(t + Duration::from_millis(1600)).len(), 1);
        assert!(c.next_due().is_none());
    }
}
