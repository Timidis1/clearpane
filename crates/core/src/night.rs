//! The night light of Windows. It has no interface for programs; what Windows itself writes down is a small record in the
//! compact form of Microsoft Bond, which is read and written here. What is not known in it stays as it is.

const MAGIC: [u8; 4] = [0x43, 0x42, 1, 0];
const HEAD: [u8; 6] = [0x0A, 2, 1, 0, 0x2A, 6];
/// The coldest and the warmest light, in kelvin.
const COLD: f32 = 6500.0;
const WARM: f32 = 1200.0;

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Bool(bool),
    Byte(u8),
    Number(u64),
    Struct(Vec<Field>),
}
#[derive(Clone, Debug, PartialEq)]
struct Field {
    id: u8,
    kind: u8,
    value: Value,
}
const BOOL: u8 = 2;
const U64: u8 = 6;
const STRUCT: u8 = 10;
const I8: u8 = 14;
const I16: u8 = 15;
const I32: u8 = 16;

struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*b)
    }
    fn number(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for n in 0..10 {
            let b = self.byte()?;
            v |= ((b & 0x7F) as u64).checked_shl(7 * n)?;
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    /// Up to the end of the structure.
    fn fields(&mut self, deep: u8) -> Option<Vec<Field>> {
        let mut out = vec![];
        loop {
            let head = self.byte()?;
            let kind = head & 0x1F;
            if kind == 0 {
                return Some(out);
            }
            let id = match head >> 5 {
                6 => self.byte()?,
                7 => return None,
                n => n,
            };
            let value = match kind {
                BOOL => Value::Bool(self.byte()? != 0),
                3 | I8 => Value::Byte(self.byte()?),
                4 | 5 | U64 | I16 | I32 | 17 => Value::Number(self.number()?),
                STRUCT if deep < 4 => Value::Struct(self.fields(deep + 1)?),
                _ => return None,
            };
            out.push(Field { id, kind, value });
        }
    }
}
fn put_number(out: &mut Vec<u8>, mut v: u64) {
    while v > 0x7F {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}
fn put(out: &mut Vec<u8>, fields: &[Field]) {
    for f in fields {
        if f.id > 5 {
            out.extend([0xC0 | f.kind, f.id]);
        } else {
            out.push(f.id << 5 | f.kind);
        }
        match &f.value {
            Value::Bool(b) => out.push(*b as u8),
            Value::Byte(b) => out.push(*b),
            Value::Number(n) => put_number(out, *n),
            Value::Struct(v) => put(out, v),
        }
    }
    out.push(0);
}
/// What is in the record. An empty one is one of which nothing was ever changed.
fn open(data: &[u8]) -> Option<Vec<Field>> {
    let mut r = Reader(data.strip_prefix(&MAGIC)?);
    if r.0.starts_with(&[0x0A, 2, 1, 0, 0x2A, 0x2A, 0]) {
        return Some(vec![]);
    }
    r = Reader(r.0.strip_prefix(&HEAD)?);
    r.number()?;
    r = Reader(r.0.strip_prefix(&[0x2A, 0x2B, 0x0E])?);
    let n = r.number()? as usize;
    Reader(r.0.get(..n)?.strip_prefix(&MAGIC)?).fields(0)
}
/// `now` in seconds since 1970. Windows only looks at a record that is newer than the last one.
fn close(fields: &[Field], now: u64) -> Vec<u8> {
    let mut inner = MAGIC.to_vec();
    put(&mut inner, fields);
    let mut out = MAGIC.to_vec();
    out.extend(HEAD);
    put_number(&mut out, now);
    out.extend([0x2A, 0x2B, 0x0E]);
    put_number(&mut out, inner.len() as u64);
    out.extend(inner);
    out.extend([0, 0, 0]);
    out
}
fn find(v: &[Field], id: u8) -> Option<&Value> {
    v.iter().find(|f| f.id == id).map(|f| &f.value)
}
/// In order, as Windows writes them.
fn set(v: &mut Vec<Field>, id: u8, kind: u8, value: Option<Value>) {
    v.retain(|f| f.id != id);
    if let Some(value) = value {
        let at = v.iter().position(|f| f.id > id).unwrap_or(v.len());
        v.insert(at, Field { id, kind, value });
    }
}

/// Windows only counts in whole seconds, and people can be faster than that.
fn next(data: &[u8], now: u64) -> u64 {
    let last = data.strip_prefix(&MAGIC).and_then(|d| d.strip_prefix(&HEAD)).and_then(|d| Reader(d).number()).unwrap_or(0);
    // One from the far future is a mistake, not a reason to go on from there.
    if last >= now && last < now + 3600 {
        last + 1
    } else {
        now
    }
}

/// Whether it is on.
pub fn is_on(state: &[u8]) -> Option<bool> {
    Some(find(&open(state)?, 0).is_some())
}
/// `ticks`: now, as Windows counts files' times.
pub fn turned(state: &[u8], on: bool, now: u64, ticks: u64) -> Option<Vec<u8>> {
    let mut v = open(state)?;
    set(&mut v, 0, I32, on.then_some(Value::Number(0)));
    set(&mut v, 10, I32, Some(Value::Number(2)));
    set(&mut v, 20, U64, Some(Value::Number(ticks)));
    Some(close(&v, next(state, now)))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum When {
    /// Only when somebody turns it on.
    #[default]
    Never,
    Sunset,
    Hours,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Night {
    pub when: When,
    /// Minutes since midnight.
    pub from: u16,
    pub to: u16,
    /// 0–1.
    pub warmth: f32,
}
impl Default for Night {
    fn default() -> Night {
        Night { when: When::Never, from: 21 * 60, to: 7 * 60, warmth: 0.48 }
    }
}
fn time(v: Option<&Value>) -> Option<u16> {
    let Some(Value::Struct(v)) = v else { return None };
    let part = |id| if let Some(Value::Byte(b)) = find(v, id) { *b as u16 } else { 0 };
    Some((part(0) * 60 + part(1)).min(24 * 60 - 1))
}
fn clock(minutes: u16) -> Value {
    let mut v = vec![];
    // Nothing is written for a zero.
    for (id, n) in [(0, minutes / 60), (1, minutes % 60)] {
        set(&mut v, id, I8, (n > 0).then_some(Value::Byte(n as u8)));
    }
    Value::Struct(v)
}
pub fn read(settings: &[u8]) -> Option<Night> {
    let v = open(settings)?;
    let d = Night::default();
    let when = match (find(&v, 0), find(&v, 10)) {
        (Some(Value::Bool(true)), Some(Value::Bool(false))) => When::Hours,
        (Some(Value::Bool(true)), _) => When::Sunset,
        _ => When::Never,
    };
    let warmth = match find(&v, 40) {
        // Signed numbers go back and forth around zero.
        Some(Value::Number(n)) => ((COLD - (n >> 1) as f32) / (COLD - WARM)).clamp(0.0, 1.0),
        _ => d.warmth,
    };
    Some(Night { when, from: time(find(&v, 20)).unwrap_or(d.from), to: time(find(&v, 30)).unwrap_or(d.to), warmth })
}
pub fn write(settings: &[u8], n: &Night, now: u64) -> Option<Vec<u8>> {
    let mut v = open(settings)?;
    set(&mut v, 0, BOOL, (n.when != When::Never).then_some(Value::Bool(true)));
    set(&mut v, 10, BOOL, (n.when == When::Hours).then_some(Value::Bool(false)));
    set(&mut v, 20, STRUCT, Some(clock(n.from)));
    set(&mut v, 30, STRUCT, Some(clock(n.to)));
    let kelvin = (COLD - n.warmth.clamp(0.0, 1.0) * (COLD - WARM)).round() as u64;
    set(&mut v, 40, I16, Some(Value::Number(kelvin << 1)));
    Some(close(&v, next(settings, now)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bytes(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|x| u8::from_str_radix(x, 16).unwrap()).collect()
    }
    const FRESH: &str = "43 42 01 00 0A 02 01 00 2A 2A 00 00 00";
    // As Windows 11 writes it before anybody has changed anything.
    const SETTINGS: &str = "43 42 01 00 0A 02 01 00 2A 06 CB 96 87 BE 06 2A 2B 0E 15 43 42 01 00 CA 14 0E 15 00 CA 1E 0E 07 00 CA 32 00 CA 3C 00 00 00 00 00";

    #[test]
    fn a_record_of_windows_comes_back_the_same() {
        let b = bytes(SETTINGS);
        let mut r = Reader(&b[10..]);
        let at = r.number().unwrap();
        assert_eq!(close(&open(&b).unwrap(), at), b);
        assert_eq!(read(&b), Some(Night { when: When::Never, from: 21 * 60, to: 7 * 60, ..Default::default() }));
    }
    #[test]
    fn it_goes_on_and_off() {
        let fresh = bytes(FRESH);
        assert_eq!(is_on(&fresh), Some(false));
        let on = turned(&fresh, true, 1_700_000_000, 133_000_000_000_000_000).unwrap();
        assert_eq!(&on[..10], &bytes("43 42 01 00 0A 02 01 00 2A 06")[..]);
        assert_eq!(is_on(&on), Some(true));
        // This is what makes the difference in the records of Windows.
        assert!(on.windows(9).any(|w| w == bytes("43 42 01 00 10 00 D0 0A 02")));
        let off = turned(&on, false, 1_700_000_001, 133_000_000_000_000_001).unwrap();
        assert_eq!((is_on(&off), off.len()), (Some(false), on.len() - 2));
    }
    #[test]
    fn the_hours_and_the_warmth_are_kept() {
        for n in [
            Night { when: When::Hours, from: 22 * 60 + 15, to: 0, warmth: 1.0 },
            Night { when: When::Sunset, from: 1, to: 23 * 60 + 59, warmth: 0.0 },
            Night { when: When::Never, from: 21 * 60, to: 7 * 60, warmth: 0.5 },
        ] {
            let b = write(&bytes(SETTINGS), &n, 1_700_000_000).unwrap();
            assert_eq!(read(&b), Some(n));
            // The times of the sun are not ours.
            let v = open(&b).unwrap();
            assert!(find(&v, 50).is_some() && find(&v, 60).is_some());
        }
    }
    #[test]
    fn every_record_is_newer_than_the_last() {
        let a = turned(&bytes(FRESH), true, 1_700_000_000, 1).unwrap();
        let b = turned(&a, false, 1_700_000_000, 2).unwrap();
        assert_eq!((next(&a, 0), next(&b, 1_700_000_000), next(&b, 1_700_000_009)), (0, 1_700_000_002, 1_700_000_009));
    }
    #[test]
    fn nothing_is_made_of_garbage() {
        let whole = bytes(SETTINGS);
        for n in 0..whole.len() - 3 {
            assert_eq!(read(&whole[..n]), None, "{n}");
        }
        for i in 0..whole.len() {
            for b in [0, 0x7F, 0xFF] {
                let mut x = whole.clone();
                x[i] = b;
                let _ = (read(&x), is_on(&x), write(&x, &Night::default(), 0));
            }
        }
        assert_eq!((read(&[]), is_on(b"abc")), (None, None));
    }
}
