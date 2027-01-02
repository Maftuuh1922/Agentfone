//! Optional action trace and the deterministic clock.
//!
//! When `on` is false, the interpreter does not record methods, fields or logs.
use super::*;
use serde_json::{json, Value};

const CODE_CAP: usize = 16;
const CODE_KEEP: usize = 256;
/// 2024-01-01 00:00:00 UTC. The seed is added so two seeds do not share a clock.
const EPOCH_MS: u64 = 1_704_067_200_000;

#[derive(Clone)]
pub struct Watch {
    pub on: bool,
    pub deterministic: bool,
    pub seed: u64,
    millis: u64,
    rng: u64,
    methods: Vec<String>,
    logs: Vec<String>,
    fields_before: Vec<(usize, i32)>,
}
impl Watch {
    pub fn off() -> Self {
        Self {
            on: false,
            deterministic: false,
            seed: 0,
            millis: 0,
            rng: 1,
            methods: Vec::new(),
            logs: Vec::new(),
            fields_before: Vec::new(),
        }
    }
    pub fn start(on: bool, deterministic: bool, seed: u64) -> Self {
        let mut watch = Self::off();
        watch.on = on;
        watch.deterministic = deterministic;
        watch.seed = seed;
        watch.rng = seed | 1;
        watch.millis = if deterministic {
            EPOCH_MS.saturating_add(seed)
        } else {
            0
        };
        watch
    }
    pub fn advance(&mut self, ms: u32) {
        if self.deterministic {
            self.millis = self.millis.saturating_add(u64::from(ms));
        }
    }
    pub fn now_ms(&self) -> u64 {
        if self.deterministic {
            self.millis
        } else {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        }
    }
    pub fn next_u64(&mut self) -> u64 {
        // SplitMix64. The same seed yields the same stream.
        self.rng = self.rng.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    pub fn next_int(&mut self, bound: Option<i32>) -> i32 {
        let bits = self.next_u64();
        match bound {
            Some(n) if n > 0 => (bits % n as u64) as i32,
            _ => bits as i32,
        }
    }
    pub fn uuid(&mut self) -> String {
        let hi = self.next_u64();
        let lo = self.next_u64();
        format!(
            "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
            (hi >> 32) as u32,
            (hi >> 16) as u16,
            (hi as u16) & 0x0fff,
            0x8000 | ((lo >> 48) as u16 & 0x3fff),
            lo & 0xffff_ffff_ffff
        )
    }
    pub fn method(&mut self, class: &str, desc: &str) {
        if !self.on || self.methods.len() >= CODE_KEEP {
            return;
        }
        let name = desc.split('(').next().unwrap_or(desc);
        self.methods.push(format!("{class}.{name}"));
    }
    pub fn log(&mut self, line: String) {
        if self.on && self.logs.len() < 64 {
            self.logs.push(line);
        }
    }
    pub fn begin(&mut self, fields: &HashMap<usize, i32>) {
        if !self.on {
            return;
        }
        self.methods.clear();
        self.logs.clear();
        self.fields_before = fields.iter().map(|(k, v)| (*k, *v)).collect();
        self.fields_before.sort_by_key(|(k, _)| *k);
    }
    pub fn state(&self, d: &Dex, fields: &HashMap<usize, i32>) -> Vec<Value> {
        let mut keys: Vec<usize> = self
            .fields_before
            .iter()
            .map(|(k, _)| *k)
            .chain(fields.keys().copied())
            .collect();
        keys.sort_unstable();
        keys.dedup();
        let before = |key: usize| {
            self.fields_before
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| *v)
                .unwrap_or(0)
        };
        keys.into_iter()
            .filter_map(|key| {
                let old = before(key);
                let new = *fields.get(&key).unwrap_or(&0);
                (old != new).then(|| {
                    json!({
                        "field": field_name(d, key),
                        "from": old,
                        "to": new,
                    })
                })
            })
            .collect()
    }
    pub fn code(&self, full: bool) -> Vec<String> {
        let n = if full { self.methods.len() } else { CODE_CAP };
        self.methods.iter().take(n).cloned().collect()
    }
    pub fn logs(&self) -> &[String] {
        &self.logs
    }
    pub fn truncated(&self) -> bool {
        self.methods.len() > CODE_CAP
    }
}

fn field_name(d: &Dex, id: usize) -> String {
    let named = (|| {
        let f = d.row(80, 8, id)?;
        let class = d.ty(d.u16(f)?)?;
        let name = d.string(d.u32(f + 4)?)?;
        Some(format!("{class}.{name}"))
    })();
    named.unwrap_or_else(|| format!("field#{id}"))
}

pub fn diff(before: &[crate::mcp::View], after: &[crate::mcp::View]) -> Value {
    let mut old = Vec::new();
    let mut new = Vec::new();
    flatten(before, "0", &mut old);
    flatten(after, "0", &mut new);
    let mut appeared = Vec::new();
    let mut disappeared = Vec::new();
    let mut changed = Vec::new();
    for (key, view) in &new {
        match old.iter().find(|(k, _)| k == key) {
            None => appeared.push(view.clone()),
            Some((_, prev)) if prev != view => changed.push(json!({
                "id": view["id"],
                "class": view["class"],
                "from": prev,
                "to": view,
            })),
            Some(_) => {}
        }
    }
    for (key, view) in &old {
        if !new.iter().any(|(k, _)| k == key) {
            disappeared.push(view.clone());
        }
    }
    json!({
        "appeared": appeared,
        "disappeared": disappeared,
        "changed": changed,
    })
}

fn flatten(views: &[crate::mcp::View], path: &str, out: &mut Vec<(String, Value)>) {
    for (i, view) in views.iter().enumerate() {
        let key = view
            .id
            .clone()
            .unwrap_or_else(|| format!("{path}/{i}:{}", view.class));
        out.push((
            key.clone(),
            json!({
                "id": view.id,
                "class": view.class,
                "text": view.text,
                "enabled": view.enabled,
                "bounds": {
                    "x": view.bounds[0],
                    "y": view.bounds[1],
                    "width": view.bounds[2],
                    "height": view.bounds[3],
                },
            }),
        ));
        flatten(&view.children, &key, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_seed_repeats_the_stream() {
        let mut a = Watch::start(true, true, 7);
        let mut b = Watch::start(true, true, 7);
        let mut c = Watch::start(true, true, 8);
        assert_eq!(a.next_u64(), b.next_u64());
        assert_eq!(a.uuid(), b.uuid());
        assert_ne!(a.next_int(None), c.next_int(None));
        assert_eq!(a.now_ms(), EPOCH_MS + 7);
        a.advance(16);
        assert_eq!(a.now_ms(), EPOCH_MS + 7 + 16);
    }
}
