//! 极简有界 LRU 缓存：达到上限时逐项淘汰最久未访问项，绝不整表清空。
//! 避免超过容量后「整表 clear」导致顺序遍历所有字时每一帧 0 命中的缓存抖动。

use std::collections::HashMap;
use std::hash::Hash;

pub struct LruMap<K, V> {
    cap: usize,
    map: HashMap<K, (V, u64)>,
    tick: u64,
}

impl<K: Eq + Hash + Clone, V: Clone> LruMap<K, V> {
    pub fn new(cap: usize) -> Self {
        Self { cap: cap.max(1), map: HashMap::new(), tick: 0 }
    }

    pub fn get(&mut self, key: &K) -> Option<V> {
        // 单次哈希查找原地更新时间戳，不克隆键也不维护第二张哈希表
        let (val, t) = self.map.get_mut(key)?;
        self.tick += 1;
        *t = self.tick;
        Some(val.clone())
    }

    pub fn insert(&mut self, key: K, value: V) {
        self.tick += 1;
        if !self.map.contains_key(&key) && self.map.len() >= self.cap {
            // 淘汰时间戳最小的那一项（只淘汰一个，保持缓存整体温热）
            if let Some(oldest) = self.map.iter().min_by_key(|(_, (_, t))| *t).map(|(k, _)| k.clone()) {
                self.map.remove(&oldest);
            }
        }
        self.map.insert(key, (value, self.tick));
    }

    pub fn remove(&mut self, key: &K) {
        self.map.remove(key);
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
