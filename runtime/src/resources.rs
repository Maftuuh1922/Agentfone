//! Bounded readers for Android resource tables and compiled XML.
use std::{
    collections::HashMap,
    convert::{TryFrom, TryInto},
};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Ref(u32),
    Attr(u32),
    Bag(u32, std::sync::Arc<HashMap<u32, Value>>),
    Float(f32),
    Dim(f32, u8),
    Int(i32),
    Color(u32),
    List(Vec<Value>),
    Other,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub attrs: HashMap<String, Value>,
    pub children: Vec<Node>,
}

fn word(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..)?.get(..2)?.try_into().ok()?))
}
fn long(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..)?.get(..4)?.try_into().ok()?))
}

struct Chunk<'a> {
    kind: u16,
    header: usize,
    bytes: &'a [u8],
}
impl<'a> Chunk<'a> {
    fn take(input: &mut &'a [u8]) -> Option<Self> {
        let kind = word(input, 0)?;
        let header = word(input, 2)? as usize;
        let size = long(input, 4)? as usize;
        if header < 8 || header > size {
            return None;
        }
        let bytes = input.get(..size)?;
        *input = &input[size..];
        Some(Self {
            kind,
            header,
            bytes,
        })
    }
    fn root(mut bytes: &'a [u8], kind: u16) -> Option<Self> {
        let c = Self::take(&mut bytes)?;
        (bytes.is_empty() && c.kind == kind).then_some(c)
    }
    fn body(&self) -> &'a [u8] {
        &self.bytes[self.header..]
    }
}

// Decode only referenced strings. Charge every expansion, including repeated indices.
struct Pool<'a> {
    offsets: &'a [u8],
    data: &'a [u8],
    utf8: bool,
    remaining: usize,
}
impl<'a> Pool<'a> {
    fn read(c: Chunk<'a>) -> Option<Self> {
        let b = c.bytes;
        if c.kind != 1 || c.header < 28 {
            return None;
        }
        let n = (long(b, 8)? as usize).checked_mul(4)?;
        let start = long(b, 20)? as usize;
        let end = match long(b, 24)? {
            0 => b.len(),
            x => x as usize,
        };
        let index = b.get(c.header..start)?;
        let offsets = index.get(..n)?;
        if long(b, 12)? as usize > (index.len() - n) / 4 {
            return None;
        }
        Some(Self {
            offsets,
            utf8: long(b, 16)? & 256 != 0,
            data: b.get(start..end)?,
            remaining: 32 * 1024 * 1024,
        })
    }
    fn text(&mut self, index: u32) -> Option<String> {
        let off = long(self.offsets, (index as usize).checked_mul(4)?)? as usize;
        let mut b = self.data.get(off..)?;
        if !self.utf8 {
            let first = word(b, 0)? as usize;
            let (len, start) = if first & 0x8000 != 0 {
                (((first & 0x7fff) << 16) | word(b, 2)? as usize, 4)
            } else {
                (first, 2)
            };
            self.remaining = self.remaining.checked_sub(len.checked_mul(3)?)?;
            b = b.get(start..)?;
            if word(b, len * 2)? != 0 {
                return None;
            }
            let words = b[..len * 2]
                .as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(u16::from_le_bytes);
            return char::decode_utf16(words)
                .collect::<Result<String, _>>()
                .ok();
        }
        let units = length8(&mut b)?;
        let n = length8(&mut b)?;
        if *b.get(n)? != 0 {
            return None;
        }
        self.remaining = self.remaining.checked_sub(n)?;
        let text = android_utf8(&b[..n])?;
        (text.encode_utf16().count() == units).then_some(text)
    }
}
fn length8(b: &mut &[u8]) -> Option<usize> {
    let (&first, tail) = b.split_first()?;
    *b = tail;
    if first < 128 {
        return Some(first as usize);
    }
    let (&next, tail) = b.split_first()?;
    *b = tail;
    Some(((first as usize & 127) << 8) | next as usize)
}
// aapt2 can encode supplementary characters as two UTF-8 surrogate triples.
fn android_utf8(mut b: &[u8]) -> Option<String> {
    let mut out = String::new();
    while let Err(e) = std::str::from_utf8(b) {
        let (valid, rest) = b.split_at(e.valid_up_to());
        out.push_str(std::str::from_utf8(valid).ok()?);
        let [0xed, hi @ 0xa0..=0xaf, x @ 0x80..=0xbf, 0xed, lo @ 0xb0..=0xbf, y @ 0x80..=0xbf, tail @ ..] =
            rest
        else {
            return None;
        };
        let high = ((hi & 15) as u32) << 6 | (x & 63) as u32;
        let low = ((lo & 15) as u32) << 6 | (y & 63) as u32;
        out.push(char::from_u32(0x10000 + (high << 10) + low)?);
        b = tail;
    }
    out.push_str(std::str::from_utf8(b).ok()?);
    Some(out)
}

fn typed(b: &[u8], pool: &mut Pool<'_>) -> Option<Value> {
    if word(b, 0)? != 8 {
        return None;
    }
    decode(b[3], long(b, 4)?, pool)
}
fn decode(kind: u8, data: u32, pool: &mut Pool<'_>) -> Option<Value> {
    Some(match kind {
        1 | 7 => Value::Ref(data),
        2 => Value::Attr(data),
        3 => Value::Text(pool.text(data)?),
        4 => Value::Float(f32::from_bits(data)),
        5 => {
            // Signed 24-bit mantissa, 2-bit radix, low nibble = unit.
            let shift = [0, 7, 15, 23][((data >> 4) & 3) as usize];
            Value::Dim(
                (data as i32 >> 8) as f32 / (1u32 << shift) as f32,
                (data & 15) as u8,
            )
        }
        0x10..=0x12 => Value::Int(data as i32),
        0x1c..=0x1f => Value::Color(data),
        _ => Value::Other,
    })
}

/// Prefer the unqualified entry per ID; otherwise keep the first available configuration.
#[derive(Clone)]
pub struct Resources(HashMap<u32, Value>);
impl Resources {
    pub fn apply_theme(&self, root: &mut Node, theme: u32) {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            pending.extend(&mut node.children);
            for key in ["background", "textColor", "fillColor", "strokeColor"] {
                if let Some(value @ Value::Attr(_)) = node.attrs.get_mut(key) {
                    if let Some(color) = self.theme_color(theme, value) {
                        *value = Value::Color(color);
                    }
                }
            }
        }
    }

    fn theme_color<'a>(&'a self, theme: u32, mut value: &'a Value) -> Option<u32> {
        // One bound for parent, attribute and resource cycles. Each ?attr restarts
        // at the child so overrides also affect aliases inherited from a parent.
        let mut style = theme;
        for _ in 0..64 {
            match value {
                Value::Attr(key) => match self.0.get(&style)? {
                    Value::Ref(id) => style = *id,
                    Value::Bag(parent, items) => match items.get(key) {
                        Some(item) => {
                            value = item;
                            style = theme;
                        }
                        None => style = *parent,
                    },
                    _ => return None,
                },
                Value::Ref(id) => value = self.lookup(*id)?,
                Value::Color(color) => return Some(*color),
                _ => return None,
            }
        }
        None
    }
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let root = Chunk::root(bytes, 2)?;
        if root.header < 12 {
            return None;
        }
        let mut packages = long(bytes, 8)?;
        let mut body = root.body();
        let mut pool = Pool::read(Chunk::take(&mut body)?)?;
        let mut result = Self(HashMap::new());
        let mut bag_budget = 524288usize;
        while !body.is_empty() {
            let pkg = Chunk::take(&mut body)?;
            if pkg.kind != 0x200 {
                continue;
            }
            packages = packages.checked_sub(1)?;
            if pkg.header < 284 {
                return None;
            }
            let id = u8::try_from(long(pkg.bytes, 8)?).ok()?;
            let offset = if pkg.header >= 288 {
                long(pkg.bytes, 284)?
            } else {
                0
            };
            let mut parts = pkg.body();
            while !parts.is_empty() {
                let ty = Chunk::take(&mut parts)?;
                if ty.kind == 0x201 {
                    result.read_type(ty, id, offset, &mut pool, &mut bag_budget)?;
                }
            }
        }
        (packages == 0).then_some(result)
    }
    fn read_type(
        &mut self,
        ty: Chunk<'_>,
        package: u8,
        offset: u32,
        pool: &mut Pool<'_>,
        bag_budget: &mut usize,
    ) -> Option<()> {
        let b = ty.bytes;
        if ty.header < 24 || b[8] == 0 {
            return None;
        }
        let kind = u8::try_from(offset.checked_add(b[8] as u32)?).ok()?;
        let prefix = (package as u32) << 24 | (kind as u32) << 16;
        let count = long(b, 12)? as usize;
        if count > 65536 {
            return None;
        }
        let start = long(b, 16)? as usize;
        let offsets = b.get(ty.header..start)?;
        let entries = b.get(start..)?;
        let size = long(b, 20)? as usize;
        let default = b[..ty.header]
            .get(24..20usize.checked_add(size)?)?
            .iter()
            .all(|&x| x == 0);
        for i in 0..count {
            let Some((index, pos)) = slot(b[9], offsets, i)? else {
                continue;
            };
            let entry = entries.get(pos..)?;
            let id = prefix | index;
            let flags = word(entry, 2)?;
            let value = if flags & 8 != 0 {
                // Compact: key index replaces size, high flags byte holds the value type.
                decode(entry[3], long(entry, 4)?, pool)?
            } else {
                let size = word(entry, 0)? as usize;
                if size < 8 {
                    return None;
                }
                let body = entry.get(size..)?;
                if flags & 1 != 0 {
                    // Charge repeated offsets too: multiple entries may share a bag.
                    if size < 16 || long(entry, 12)? as usize > body.len() / 12 {
                        return None;
                    }
                    let count = long(entry, 12)? as usize;
                    *bag_budget = bag_budget.checked_sub(count + 1)?;
                    let parent = long(entry, 8)?;
                    let array = if parent == 0 {
                        list(body, count, pool)?
                    } else {
                        None
                    };
                    if let Some(array) = array {
                        array
                    } else {
                        // Only keep color candidates. An unsupported child still masks its parent.
                        let mut items = HashMap::new();
                        for item in body.as_chunks::<12>().0.iter().take(count) {
                            let value = match item[7] {
                                1 | 2 | 7 | 28..=31 => typed(&item[4..], pool)?,
                                _ => Value::Other,
                            };
                            items.insert(long(item, 0)?, value);
                        }
                        Value::Bag(parent, items.into())
                    }
                } else {
                    typed(body, pool)?
                }
            };
            if self.0.len() >= 524288 {
                return None;
            }
            if default {
                self.0.insert(id, value);
            } else {
                self.0.entry(id).or_insert(value);
            }
        }
        Some(())
    }
    // Bound alias chains, including cycles. value() preserves the original reference.
    fn resolve<'a>(&'a self, mut value: &'a Value) -> Option<&'a Value> {
        for _ in 0..32 {
            match value {
                Value::Ref(next) => value = self.0.get(next)?,
                _ => return Some(value),
            }
        }
        None
    }
    pub fn string(&self, id: u32) -> Option<&str> {
        match self.resolve(self.0.get(&id)?)? {
            Value::Text(s) => Some(s),
            _ => None,
        }
    }
    pub fn int_array(&self, id: u32, fuel: &mut usize) -> Option<Vec<i32>> {
        let Value::List(items) = self.resolve(self.0.get(&id)?)? else {
            return None;
        };
        if items.len() > 4096 {
            return None;
        }
        *fuel = fuel.checked_sub(items.len().div_ceil(16))?;
        items
            .iter()
            .map(|item| match self.resolve(item)? {
                Value::Int(n) => Some(*n),
                Value::Color(argb) => Some(*argb as i32),
                _ => None,
            })
            .collect()
    }
    fn lookup(&self, id: u32) -> Option<&Value> {
        match id {
            0x0106000b => Some(&Value::Color(0xffffffff)), // android.R.color.white
            _ => self.0.get(&id),
        }
    }
    pub fn value(&self, id: u32) -> Option<Value> {
        self.lookup(id).cloned()
    }
}

// aapt2 names array items 0x01000001 plus their index.
fn list(body: &[u8], count: usize, pool: &mut Pool<'_>) -> Option<Option<Value>> {
    let mut items = Vec::new();
    for i in 0..count {
        let item = body.get(i * 12..)?;
        if long(item, 0)? != 0x0100_0001 + i as u32 || *item.get(6)? != 0 {
            return Some(None);
        }
        items.push(typed(item.get(4..)?, pool)?);
    }
    Some((count > 0).then_some(Value::List(items)))
}

// Sparse pairs store the entry index explicitly. Both short forms use word offsets.
fn slot(form: u8, offsets: &[u8], i: usize) -> Option<Option<(u32, usize)>> {
    Some(match form {
        0 => {
            let pos = long(offsets, i * 4)?;
            (pos != u32::MAX).then_some((i as u32, pos as usize))
        }
        1 => Some((
            word(offsets, i * 4)? as u32,
            word(offsets, i * 4 + 2)? as usize * 4,
        )),
        2 => {
            let pos = word(offsets, i * 2)?;
            (pos != u16::MAX).then_some((i as u32, pos as usize * 4))
        }
        _ => return None,
    })
}

/// Entry names of the "id" resource type, for tools that describe views.
pub fn id_names(bytes: &[u8]) -> Option<HashMap<u32, String>> {
    let root = Chunk::root(bytes, 2)?;
    let mut body = root.body();
    let mut names = HashMap::new();
    while !body.is_empty() {
        let pkg = Chunk::take(&mut body)?;
        if pkg.kind != 0x200 {
            continue;
        }
        let pool = |field| {
            let mut at = pkg.bytes.get(long(pkg.bytes, field)? as usize..)?;
            Pool::read(Chunk::take(&mut at)?)
        };
        let (mut types, mut keys) = (pool(268)?, pool(276)?);
        let package = long(pkg.bytes, 8)? << 24;
        let mut parts = pkg.body();
        while !parts.is_empty() {
            let ty = Chunk::take(&mut parts)?;
            let b = ty.bytes;
            if ty.kind != 0x201 || types.text(u32::from(*b.get(8)?).checked_sub(1)?)? != "id" {
                continue;
            }
            let count = long(b, 12)? as usize;
            let start = long(b, 16)? as usize;
            let offsets = b.get(ty.header..start)?;
            if count > 65536 {
                return None;
            }
            for i in 0..count {
                let Some((index, pos)) = slot(b[9], offsets, i)? else {
                    continue;
                };
                let entry = b.get(start..)?.get(pos..)?;
                let key = if word(entry, 2)? & 8 != 0 {
                    word(entry, 0)?.into()
                } else {
                    long(entry, 4)?
                };
                names.insert(package | u32::from(b[8]) << 16 | index, keys.text(key)?);
            }
        }
    }
    Some(names)
}

/// Read a compiled XML element tree. Namespace declarations and CDATA are not nodes.
pub fn xml(bytes: &[u8]) -> Option<Node> {
    let mut body = Chunk::root(bytes, 3)?.body();
    let mut pool = Pool::read(Chunk::take(&mut body)?)?;
    let mut stack: Vec<(u32, u32, Node)> = Vec::new();
    let mut root = None;
    let mut remaining = 262144usize;
    while !body.is_empty() {
        let c = Chunk::take(&mut body)?;
        let b = c.body();
        if c.kind == 0x180 {
            continue;
        }
        if c.header < 16 {
            return None;
        }
        let namespace = long(b, 0)?;
        let name = long(b, 4)?;
        match c.kind {
            0x100 | 0x101 | 0x104 => continue,
            0x102 => {
                if root.is_some() || stack.len() >= 128 {
                    return None;
                }
                let start = word(b, 8)? as usize;
                let stride = word(b, 10)? as usize;
                let count = word(b, 12)? as usize;
                if start < 20 || stride < 20 {
                    return None;
                }
                remaining = remaining.checked_sub(count + 1)?;
                let records = b.get(start..)?.get(..count.checked_mul(stride)?)?;
                let mut attrs = HashMap::new();
                for attr in records.chunks_exact(stride) {
                    // Namespace URI is stored separately; the name index is already local.
                    let key = pool.text(long(attr, 4)?)?;
                    let value = typed(&attr[12..], &mut pool)?;
                    attrs.insert(key, value);
                }
                stack.push((
                    namespace,
                    name,
                    Node {
                        name: pool.text(name)?,
                        attrs,
                        children: Vec::new(),
                    },
                ));
            }
            0x103 => {
                let (ns, index, node) = stack.pop()?;
                if ns != namespace || index != name {
                    return None;
                }
                if let Some((_, _, parent)) = stack.last_mut() {
                    parent.children.push(node);
                } else {
                    root = Some(node);
                }
            }
            _ => return None,
        }
    }
    if stack.is_empty() {
        root
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn put(b: &mut [u8], i: usize, v: u32) {
        b[i..i + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn chunk(kind: u16, header: usize, body: &[u8]) -> Vec<u8> {
        let mut b = vec![0; header];
        b.extend(body);
        put(&mut b, 0, kind as u32 | (header as u32) << 16);
        put(&mut b, 4, (header + body.len()) as u32);
        b
    }
    fn pool() -> Vec<u8> {
        // Two UTF-8 strings; Android encodes supplementary characters as surrogate pairs.
        let mut p = chunk(
            1,
            28,
            b"\0\0\0\0\x05\0\0\0\x02\x02Hi\0\x02\x06\xed\xa0\xbc\xed\xbc\xb3\0\0\0",
        );
        put(&mut p, 8, 2);
        put(&mut p, 16, 256);
        put(&mut p, 20, 36);
        p
    }
    fn table(types: &[u8]) -> Vec<u8> {
        let mut pkg = chunk(0x200, 288, types);
        put(&mut pkg, 8, 127);
        let mut t = chunk(2, 12, &[pool(), pkg].concat());
        put(&mut t, 8, 1);
        t
    }
    fn group(flags: u8, body: &[u8]) -> Vec<u8> {
        let mut ty = chunk(0x201, 28, body);
        ty[8] = 1;
        ty[9] = flags;
        put(&mut ty, 12, 1);
        put(&mut ty, 16, 32);
        put(&mut ty, 20, 8);
        ty
    }
    #[test]
    fn framework_white_resolves_without_app_entry() {
        let res = Resources::parse(&table(&[])).unwrap();
        assert_eq!(res.value(0x0106000b), Some(Value::Color(0xffffffff)));
        assert_eq!(res.value(0x0106000c), None);
    }
    #[test]
    fn inherited_theme_uses_default_bag_and_child_aliases() {
        let base = 0x7f010000;
        let key = 0x7f020000;
        let mut ty = group(0, &[0; 76]);
        // Parent: background -> ?accent, accent -> white. Child overrides accent.
        for (at, value) in [
            (12, 2),
            (16, 36),
            (32, 40),
            (36, 0x10010),
            (48, 2),
            (52, key),
            (56, 0x02000008),
            (60, key + 1),
            (64, key + 1),
            (68, 0x01000008),
            (72, 0x0106000b),
            (76, 0x10010),
            (84, base),
            (88, 1),
            (92, key + 1),
            (96, 0x1c000008),
            (100, 0xff123456),
        ] {
            put(&mut ty, at, value);
        }
        let mut qualified = ty.clone();
        put(&mut qualified, 24, 1);
        put(&mut qualified, 100, 0xff654321);
        let res = Resources::parse(&table(&[qualified, ty].concat())).unwrap();
        let attr = decode(
            2,
            key,
            &mut Pool::read(Chunk::root(&pool(), 1).unwrap()).unwrap(),
        )
        .unwrap();
        let mut node = Node {
            name: "TextView".into(),
            attrs: HashMap::from([
                ("background".into(), attr.clone()),
                ("fillColor".into(), attr.clone()),
                ("strokeColor".into(), attr.clone()),
                ("textColor".into(), attr),
            ]),
            children: vec![],
        };
        let mut child = node.clone();
        res.apply_theme(&mut node, base);
        res.apply_theme(&mut child, base + 1);
        assert_eq!(node.attrs["textColor"], Value::Color(0xffffffff));
        assert_eq!(child.attrs["background"], Value::Color(0xff123456));
        assert_eq!(child.attrs["fillColor"], Value::Color(0xff123456));
        assert_eq!(child.attrs["strokeColor"], Value::Color(0xff123456));

        let mut cyclic = res;
        cyclic.0.insert(base, Value::Ref(base + 1));
        assert_eq!(cyclic.theme_color(base, &Value::Attr(key)), None);
    }
    fn array_group() -> Vec<u8> {
        // Two entries: an array of signed integer + color reference, and its target.
        let mut ty = group(0, &[0; 64]);
        for (at, v) in [
            (12, 2),
            (16, 36),
            (32, 40),
            (36, 0x10010),
            (48, 2),
            (52, 0x01000001),
            (56, 0x10000008),
            (60, u32::MAX),
            (64, 0x01000002),
            (68, 0x01000008),
            (72, 0x7f010001),
            (76, 8),
            (84, 0x1c000008),
            (88, 0xffaabbcc),
        ] {
            put(&mut ty, at, v);
        }
        ty
    }
    #[test]
    fn int_array_charges_bulk_work() {
        let res = Resources::parse(&table(&array_group())).unwrap();
        let mut fuel = 1;
        assert!(res.int_array(0x7f010000, &mut fuel).is_some());
        assert_eq!(fuel, 0);
        assert!(res.int_array(0x7f010000, &mut fuel).is_none());
    }
    #[test]
    fn int_array_resolves_bag_without_coercion() {
        let id = 0x7f010000;
        let mut res = Resources::parse(&table(&array_group())).unwrap();
        res.0.insert(id + 2, Value::Ref(id));
        assert_eq!(
            res.int_array(id + 2, &mut 256),
            Some(vec![-1, 0xffaabbccu32 as i32])
        );
        assert_eq!(res.int_array(id + 1, &mut 256), None);
        for invalid in [
            Value::Text("3".into()),
            Value::Ref(id + 1),
            Value::Ref(id + 3),
            Value::Ref(id),
        ] {
            res.0.insert(id + 1, invalid);
            assert_eq!(res.int_array(id, &mut 256), None);
        }
        res.0.insert(id, Value::List(vec![Value::Int(1); 4097]));
        assert_eq!(res.int_array(id, &mut 256), None);
    }
    #[test]
    fn int_array_rejects_invalid_bags() {
        for (at, value) in [
            (44, 1),
            (48, u32::MAX),
            (64, 0x01000001),
            (68, 0x01010008),
            (68, 0x01000007),
        ] {
            let mut ty = array_group();
            put(&mut ty, at, value);
            assert_eq!(
                Resources::parse(&table(&ty)).and_then(|r| r.int_array(0x7f010000, &mut 256)),
                None,
                "offset {at}"
            );
        }
    }
    #[test]
    fn default_beats_qualified_in_either_order() {
        let base = group(
            0,
            &[0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 3, 1, 0, 0, 0],
        );
        let mut localized = base.clone();
        localized[24] = 1;
        localized[44] = 0;
        for types in [
            [&base[..], &localized].concat(),
            [&localized[..], &base].concat(),
        ] {
            let bytes = table(&types);
            let res = Resources::parse(&bytes).unwrap();
            assert_eq!(res.string(0x7f010000), Some("🌳"));
            assert_eq!(res.value(0x7f010001), None);
            for n in 0..bytes.len() {
                assert!(Resources::parse(&bytes[..n]).is_none());
            }
        }
        assert_eq!(
            Resources::parse(&table(&localized))
                .unwrap()
                .string(0x7f010000),
            Some("Hi")
        );
    }
    #[test]
    fn compact_entries_with_short_and_sparse_offsets() {
        let short = group(2, &[0, 0, 0, 0, 1, 0, 8, 5, 0x21, 0, 0x40, 0xff]);
        let sparse = group(1, &[42, 0, 0, 0, 2, 0, 8, 0x1d, 0, 0, 255, 255]);
        let alias = group(1, &[7, 0, 0, 0, 3, 0, 8, 1, 8, 0, 1, 127]);
        let target = group(1, &[8, 0, 0, 0, 4, 0, 8, 3, 0, 0, 0, 0]);
        let r = Resources::parse(&table(&[short, sparse, alias, target].concat())).unwrap();
        assert_eq!(r.value(0x7f010000), Some(Value::Dim(-1.5, 1)));
        assert_eq!(r.value(0x7f01002a), Some(Value::Color(0xffff0000)));
        assert_eq!(r.value(0x7f010007), Some(Value::Ref(0x7f010008)));
        assert_eq!(r.string(0x7f010007), Some("Hi"));
    }
    #[test]
    fn id_names_join_type_and_key_pools() {
        let text = |s: &[u8]| {
            let n = s.len() as u8;
            let mut data = [&[0, 0, 0, 0, n, n], s, &[0]].concat();
            data.resize(data.len().next_multiple_of(4), 0);
            let mut p = chunk(1, 28, &data);
            put(&mut p, 8, 1);
            put(&mut p, 16, 256);
            put(&mut p, 20, 32);
            p
        };
        let named = |kind: &[u8]| {
            let (types, keys) = (text(kind), text(b"score"));
            let ty = group(2, &[0, 0, 0, 0, 0, 0, 8, 0x12, 0, 0, 0, 0]);
            let mut pkg = chunk(0x200, 288, &[&types[..], &keys, &ty].concat());
            put(&mut pkg, 8, 127);
            put(&mut pkg, 268, 288);
            put(&mut pkg, 276, 288 + types.len() as u32);
            id_names(&chunk(2, 12, &[pool(), pkg].concat()))
        };
        assert_eq!(named(b"id").unwrap()[&0x7f010000], "score");
        assert!(named(b"string").unwrap().is_empty());
    }
    fn layout() -> Vec<u8> {
        let mut p = chunk(
            1,
            28,
            &[
                0, 0, 0, 0, 6, 0, 0, 0, 1, 0, b'A', 0, 0, 0, 1, 0, b'B', 0, 0, 0,
            ],
        );
        put(&mut p, 8, 2);
        put(&mut p, 20, 36);
        let mut ext = vec![0; 40];
        put(&mut ext, 8, 20 | (20 << 16));
        put(&mut ext, 12, 1);
        put(&mut ext, 24, 1);
        put(&mut ext, 32, 8 | (0x10 << 24));
        put(&mut ext, 36, u32::MAX);
        let parent = chunk(0x102, 16, &ext);
        put(&mut ext, 4, 1);
        put(&mut ext, 12, 0);
        let child = chunk(0x102, 16, &ext[..20]);
        let end = chunk(0x103, 16, &ext[..8]);
        chunk(
            3,
            8,
            &[p, parent, child, end, chunk(0x103, 16, &[0; 8])].concat(),
        )
    }
    #[test]
    fn binary_xml_tree_and_typed_attributes() {
        let mut b = layout();
        let node = xml(&b).unwrap();
        assert_eq!(node.name, "A");
        assert_eq!(node.attrs["B"], Value::Int(-1));
        assert_eq!(node.children[0].name, "B");
        for n in 0..b.len() {
            assert!(xml(&b[..n]).is_none());
        }
        let last = b.len() - 4;
        put(&mut b, last, 1);
        assert!(xml(&b).is_none());
    }
    #[test]
    fn rejects_overlapping_pool_and_invalid_offsets() {
        let mut p = pool();
        put(&mut p, 12, 1);
        assert!(Pool::read(Chunk::root(&p, 1).unwrap()).is_none());
        let mut ty = group(
            0,
            &[0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 3, 1, 0, 0, 0],
        );
        for field in [4, 12, 16, 20, 28, 44] {
            let old = long(&ty, field).unwrap();
            put(&mut ty, field, u32::MAX - 1);
            assert!(Resources::parse(&table(&ty)).is_none());
            put(&mut ty, field, old);
        }
    }
    #[test]
    fn bounds_xml_depth_and_alias_cycles() {
        let alias = group(1, &[7, 0, 0, 0, 3, 0, 8, 1, 7, 0, 1, 127]);
        assert_eq!(
            Resources::parse(&table(&alias)).unwrap().string(0x7f010007),
            None
        );
        let mut ext = [0; 20];
        put(&mut ext, 8, 20 | (20 << 16));
        let starts = chunk(0x102, 16, &ext).repeat(129);
        let ends = chunk(0x103, 16, &[0; 8]).repeat(129);
        assert!(xml(&chunk(3, 8, &[pool(), starts, ends].concat())).is_none());
    }
}
