use std::collections::{BTreeMap, HashMap};

use crate::Limits;

/// An in-process LRU whose costs are supplied by the caller. Values can release native resources on drop.
pub struct MemoryCache<T> {
    data: HashMap<String, (T, u64, u64)>,
    order: BTreeMap<u64, String>,
    bytes: u64,
    clock: u64,
    limits: Limits,
}

impl<T> MemoryCache<T> {
    pub fn new(limits: Limits) -> Self {
        Self {
            data: HashMap::new(),
            order: BTreeMap::new(),
            bytes: 0,
            clock: 0,
            limits,
        }
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn clear(&mut self) {
        self.data.clear();
        self.order.clear();
        self.bytes = 0;
    }

    pub fn get(&mut self, key: &str) -> Option<&T> {
        let (value, _, access) = self.data.get_mut(key)?;
        let key = self.order.remove(access)?;
        self.clock += 1;
        *access = self.clock;
        self.order.insert(*access, key);
        Some(value)
    }

    pub fn remove(&mut self, key: &str) -> Option<T> {
        let (value, cost, access) = self.data.remove(key)?;
        self.bytes -= cost;
        self.order.remove(&access);
        Some(value)
    }

    pub fn insert(&mut self, key: String, value: T, bytes: u64) -> Result<(), T> {
        if bytes > self.limits.item_budget() {
            return Err(value);
        }
        self.remove(&key);
        let available = self.limits.max_total_bytes.unwrap_or(u64::MAX) - bytes;
        while self.bytes > available {
            let Some((_, key)) = self.order.first_key_value() else {
                break;
            };
            let key = key.clone();
            self.remove(&key);
        }
        self.clock += 1;
        self.bytes += bytes;
        self.order.insert(self.clock, key.clone());
        self.data.insert(key, (value, bytes, self.clock));
        Ok(())
    }
}
