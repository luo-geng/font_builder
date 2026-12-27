//! 极简有界 LRU 缓存：达到上限时逐项淘汰最久未访问项，绝不整表清空。
//! 避免超过容量后「整表 clear」导致顺序遍历所有字时每一帧 0 命中的缓存抖动。

use std::collections::HashMap;
use std::hash::Hash;

pub struct LruMap<K, V> {
    cap: usize,
    map: HashMap<K, V>,
    last_used: HashMap<K, u64>,
    tick: u64,
}

impl<K: Eq + Hash + Clone, V: Clone> LruMap<K, V> {
    pub fn new(cap: usize) -> Self {
        Self { cap: cap.max(1), map: HashMap::new(), last_used: HashMap::new(), tick: 0 }
    }

    pub fn get(&mut self, key: &K) -> Option<V> {
        if !self.map.contains_key(key) { return None; }
        self.tick += 1;
        self.last_used.insert(key.clone(), self.tick);
        self.map.get(key).cloned()
    }

    pub fn insert(&mut self, key: K, value: V) {
        self.tick += 1;
        if self.map.contains_key(&key) {
            self.map.insert(key.clone(), value);
            self.last_used.insert(key, self.tick);
            return;
        }
        if self.map.len() >= self.cap {
            // 淘汰 last_used 最小的那一项（只淘汰一个，保持缓存整体温热）
            if let Some(oldest) = self.last_used.iter().min_by_key(|(_, t)| *t).map(|(k, _)| k.clone()) {
                self.map.remove(&oldest);
                self.last_used.remove(&oldest);
            }
        }
        self.map.insert(key.clone(), value);
        self.last_used.insert(key, self.tick);
    }

    pub fn remove(&mut self, key: &K) {
        self.map.remove(key);
        self.last_used.remove(key);
    }

}

#[cfg(test)]
mod tests {
    use super::LruMap;

    #[test]
    fn evicts_only_least_recently_used_item_instead_of_clearing_all() {
        let mut c: LruMap<u32, u32> = LruMap::new(3);
        c.insert(1, 10); c.insert(2, 20); c.insert(3, 30);
        // 访问 1 使它变成最新，2 成为最久未用
        assert_eq!(c.get(&1), Some(10));
        c.insert(4, 40);
        assert_eq!(c.get(&2), None, "最久未用的 2 应被淘汰");
        assert_eq!(c.get(&1), Some(10), "刚访问过的 1 不能被连带清掉");
        assert_eq!(c.get(&3), Some(30));
        assert_eq!(c.get(&4), Some(40));
        // 连续插入 100 个后缓存大小始终 <= cap
        for i in 10..200 { c.insert(i, i); }
        assert_eq!(c.map.len(), 3);
    }
}
