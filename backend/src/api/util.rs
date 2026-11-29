//! API 모듈끼리 쓰는 작은 도구: 시간 제한이 있는 메모리 캐시.
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::sync::Mutex;
use std::time::Instant;

/// 넣은 순서대로 오래된 것을 버리는 작은 캐시 (파이썬 dict + pop(next(iter())) 와 같다)
pub struct TtlCache<K, V> {
    inner: Mutex<(HashMap<K, (Instant, V)>, VecDeque<K>)>,
    cap: usize,
}

impl<K: Eq + Hash + Clone, V: Clone> TtlCache<K, V> {
    pub fn new(cap: usize) -> Self {
        TtlCache { inner: Mutex::new((HashMap::new(), VecDeque::new())), cap }
    }
    /// (넣은 시각, 값)
    pub fn get_raw(&self, k: &K) -> Option<(Instant, V)> {
        self.inner.lock().unwrap().0.get(k).cloned()
    }
    pub fn get(&self, k: &K, ttl_secs: f64) -> Option<V> {
        let g = self.inner.lock().unwrap();
        g.0.get(k).filter(|(t, _)| t.elapsed().as_secs_f64() < ttl_secs).map(|(_, v)| v.clone())
    }
    pub fn put(&self, k: K, v: V) {
        let mut g = self.inner.lock().unwrap();
        if g.0.insert(k.clone(), (Instant::now(), v)).is_none() {
            g.1.push_back(k);
        }
        while g.0.len() > self.cap {
            match g.1.pop_front() {
                Some(old) => {
                    g.0.remove(&old);
                }
                None => break,
            }
        }
    }
    pub fn remove(&self, k: &K) {
        let mut g = self.inner.lock().unwrap();
        if g.0.remove(k).is_some() {
            g.1.retain(|x| x != k);
        }
    }
    pub fn clear(&self) {
        let mut g = self.inner.lock().unwrap();
        g.0.clear();
        g.1.clear();
    }
    pub fn retain(&self, f: impl Fn(&K) -> bool) {
        let mut g = self.inner.lock().unwrap();
        g.0.retain(|k, _| f(k));
        let keep: std::collections::HashSet<K> = g.0.keys().cloned().collect();
        g.1.retain(|k| keep.contains(k));
    }
}

/// 사용자별 한 번에 하나만 도는 작업 표시
pub struct Busy<K>(Mutex<std::collections::HashSet<K>>);

impl<K: Eq + Hash + Clone> Busy<K> {
    pub fn new() -> Self {
        Busy(Mutex::new(Default::default()))
    }
    /// 이미 돌고 있으면 false
    pub fn start(&self, k: K) -> bool {
        self.0.lock().unwrap().insert(k)
    }
    pub fn done(&self, k: &K) {
        self.0.lock().unwrap().remove(k);
    }
}

impl<K: Eq + Hash + Clone> Default for Busy<K> {
    fn default() -> Self {
        Self::new()
    }
}

pub const NO_STORE_PRIVATE: &str = "private, no-store";
