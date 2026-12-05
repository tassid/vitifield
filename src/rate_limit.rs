use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

const DEFAULT_MAX_KEYS: usize = 4096;

#[derive(Clone, Debug, Serialize)]
pub struct RateLimiterStats {
    pub active_keys: usize,
    pub window_secs: u64,
    pub max_requests: usize,
    pub max_keys: usize,
}

#[derive(Clone)]
pub struct RateLimiter {
    buckets: Arc<Mutex<HashMap<String, VecDeque<Instant>>>>,
    window: Duration,
    max_requests: usize,
    max_keys: usize,
}

impl RateLimiter {
    pub fn new(window_secs: u64, max_requests: usize) -> Self {
        Self::with_max_keys(window_secs, max_requests, DEFAULT_MAX_KEYS)
    }

    pub fn with_max_keys(window_secs: u64, max_requests: usize, max_keys: usize) -> Self {
        Self {
            buckets: Arc::new(Mutex::new(HashMap::new())),
            window: Duration::from_secs(window_secs),
            max_requests,
            max_keys: max_keys.max(16),
        }
    }

    /// Retorna Ok(remaining) ou Err(retry_after_secs) quando o limite e excedido.
    pub fn check(&self, key: &str) -> Result<usize, u64> {
        let now = Instant::now();
        let mut map = match self.buckets.lock() {
            Ok(g) => g,
            Err(_) => return Ok(self.max_requests),
        };

        // Prevencao contra exaustao de memoria por flood de IPs forjados
        if map.len() >= self.max_keys && !map.contains_key(key) {
            let window = self.window;
            map.retain(|_, q| {
                while let Some(&front) = q.front() {
                    if now.duration_since(front) >= window {
                        q.pop_front();
                    } else {
                        break;
                    }
                }
                !q.is_empty()
            });
            if map.len() >= self.max_keys {
                if let Some(oldest_key) = map
                    .iter()
                    .min_by_key(|(_, q)| q.back().copied().unwrap_or(now))
                    .map(|(k, _)| k.clone())
                {
                    map.remove(&oldest_key);
                }
            }
        }

        let q = map.entry(key.to_string()).or_default();
        while let Some(&front) = q.front() {
            if now.duration_since(front) >= self.window {
                q.pop_front();
            } else {
                break;
            }
        }
        if q.len() >= self.max_requests {
            let retry = q
                .front()
                .map(|f| self.window.saturating_sub(now.duration_since(*f)).as_secs().max(1))
                .unwrap_or(1);
            return Err(retry);
        }
        q.push_back(now);
        Ok(self.max_requests.saturating_sub(q.len()))
    }

    pub fn stats(&self) -> RateLimiterStats {
        let active_keys = self.buckets.lock().map(|m| m.len()).unwrap_or(0);
        RateLimiterStats {
            active_keys,
            window_secs: self.window.as_secs(),
            max_requests: self.max_requests,
            max_keys: self.max_keys,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limiter_enforces_quota_and_caps_memory() {
        let rl = RateLimiter::with_max_keys(60, 2, 16);
        assert_eq!(rl.check("10.0.0.1").unwrap(), 1);
        assert_eq!(rl.check("10.0.0.1").unwrap(), 0);
        assert!(rl.check("10.0.0.1").is_err());

        for i in 0..40 {
            let _ = rl.check(&format!("192.168.1.{i}"));
        }
        let st = rl.stats();
        assert!(st.active_keys <= st.max_keys);
    }
}
