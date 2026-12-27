//! Packs files into an archive. Windows does it only in a window of its own, and its command line loses foreign letters in names.
use miniz_oxide::deflate::core::CompressorOxide;
use miniz_oxide::deflate::stream::deflate;
use miniz_oxide::{DataFormat, MZFlush, MZStatus};
use smooth_core::files;
use std::fs::{File, Metadata};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const PIECE: usize = 256 * 1024;
/// From here on a number needs the longer form.
const LONG: u64 = 0xffff_ffff;

struct Kept {
    name: String,
    folder: bool,
    when: u32,
    crc: u32,
    size: u64,
    packed: u64,
    at: u64,
    /// As it is, because packing would not make it smaller.
    plain: bool,
}

const fn table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let (mut c, mut k) = (n as u32, 0);
        while k < 8 {
            c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[n] = c;
        n += 1;
    }
    t
}
static CRC: [u32; 256] = table();
fn crc(was: u32, b: &[u8]) -> u32 {
    !b.iter().fold(!was, |c, x| CRC[((c ^ *x as u32) & 0xff) as usize] ^ (c >> 8))
}

/// The date in the upper half and the time in the lower one, the way archives have it since 1989.
fn when(m: &Metadata) -> u32 {
    let secs = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| crate::util::to_local(d.as_secs() as i64));
    let (d, s) = (smooth_core::date::Date::of(secs), secs.rem_euclid(86400) as u32);
    if !(1980..2108).contains(&d.y) {
        return (1 << 21) | (1 << 16);
    }
    ((d.y as u32 - 1980) << 25) | ((d.m as u32) << 21) | ((d.d as u32) << 16) | ((s / 3600) << 11) | ((s / 60 % 60) << 5) | (s % 60 / 2)
}
/// Pictures, films and archives are packed already.
fn small_already(name: &str) -> bool {
    let e = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    files::packed(&e)
        || matches!(
            e.as_str(),
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "avif" | "mp4" | "mkv" | "mov" | "webm" | "mp3" | "m4a" | "aac" | "ogg" | "opus" | "flac" | "docx" | "xlsx" | "pptx" | "jar" | "apk"
        )
}

/// Everything below these, with the names they get. Links to folders are not followed; they may lead back.
fn collect(v: &[String]) -> io::Result<Vec<(PathBuf, String, Metadata)>> {
    let mut out = vec![];
    let mut left: Vec<(PathBuf, String)> = v.iter().rev().map(|p| (p.into(), files::last(p).to_string())).collect();
    while let Some((p, name)) = left.pop() {
        let link = std::fs::symlink_metadata(&p)?;
        if link.is_symlink() && p.is_dir() {
            continue;
        }
        let m = std::fs::metadata(&p)?;
        if m.is_dir() {
            let mut below: Vec<_> = std::fs::read_dir(&p)?.collect::<io::Result<Vec<_>>>()?.into_iter().map(|e| (e.path(), format!("{name}/{}", e.file_name().to_string_lossy()))).collect();
            below.sort_by(|a, b| b.1.cmp(&a.1));
            left.extend(below);
        }
        out.push((p, name, m));
    }
    Ok(out)
}

/// Put these into a new archive. `go` hears how much is done, from 0 to 1, and ends it by saying `false`. Nothing is left behind
/// unless it is whole.
pub fn pack(v: &[String], to: &str, mut go: impl FnMut(f32) -> bool) -> io::Result<()> {
    if Path::new(to).exists() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let part = format!("{to}.part");
    let r = write(v, &part, &mut go).and_then(|_| std::fs::rename(&part, to));
    if r.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    r
}
fn write(v: &[String], part: &str, go: &mut dyn FnMut(f32) -> bool) -> io::Result<()> {
    let all = collect(v)?;
    let total = all.iter().map(|a| a.2.len()).sum::<u64>().max(1);
    let mut f = BufWriter::with_capacity(PIECE, File::create(part)?);
    let (mut done, mut at, mut kept) = (0u64, 0u64, vec![]);
    let (mut buf, mut out) = (vec![0u8; PIECE], vec![0u8; PIECE]);
    let mut tool = CompressorOxide::default();
    for (path, name, m) in all {
        let folder = m.is_dir();
        let mut k = Kept { plain: folder || m.len() < 64 || small_already(&name), name: if folder { name + "/" } else { name }, folder, when: when(&m), crc: 0, size: 0, packed: 0, at };
        let head = first(&k);
        f.write_all(&head)?;
        if !folder {
            let mut from = File::open(&path)?;
            tool.reset();
            tool.set_format_and_level(DataFormat::Raw, 6);
            loop {
                let n = from.read(&mut buf)?;
                done += n as u64;
                if !go((done as f32 / total as f32).min(1.0)) {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                k.crc = crc(k.crc, &buf[..n]);
                k.size += n as u64;
                if k.plain {
                    f.write_all(&buf[..n])?;
                    k.packed += n as u64;
                } else {
                    let mut rest = &buf[..n];
                    let flush = if n == 0 { MZFlush::Finish } else { MZFlush::None };
                    loop {
                        let r = deflate(&mut tool, rest, &mut out, flush);
                        rest = &rest[r.bytes_consumed..];
                        f.write_all(&out[..r.bytes_written])?;
                        k.packed += r.bytes_written as u64;
                        match r.status {
                            Ok(MZStatus::StreamEnd) => break,
                            Ok(_) if n > 0 && rest.is_empty() && r.bytes_written < out.len() => break,
                            Ok(_) => {}
                            Err(_) if n > 0 && rest.is_empty() => break,
                            Err(_) => return Err(io::ErrorKind::InvalidData.into()),
                        }
                    }
                }
                if n == 0 {
                    break;
                }
            }
            // Its size and sum are known only now.
            f.seek(SeekFrom::Start(at))?;
            f.write_all(&first(&k))?;
            f.seek(SeekFrom::End(0))?;
        }
        at += head.len() as u64 + k.packed;
        kept.push(k);
    }
    let begin = at;
    for k in &kept {
        let line = entry(k);
        f.write_all(&line)?;
        at += line.len() as u64;
    }
    f.write_all(&end(kept.len() as u64, begin, at - begin))?;
    f.into_inner()?.sync_all()
}

fn put(v: &mut Vec<u8>, short: &[u16]) {
    short.iter().for_each(|n| v.extend(n.to_le_bytes()));
}
fn put4(v: &mut Vec<u8>, long: &[u32]) {
    long.iter().for_each(|n| v.extend(n.to_le_bytes()));
}
fn put8(v: &mut Vec<u8>, long: &[u64]) {
    long.iter().for_each(|n| v.extend(n.to_le_bytes()));
}
/// What stands in front of a file. It always has the long form of its sizes, so that there is room for them afterwards.
fn first(k: &Kept) -> Vec<u8> {
    let mut v = vec![];
    put4(&mut v, &[0x0403_4b50]);
    // 0x800: the name is in UTF-8.
    put(&mut v, &[45, 0x800, if k.plain { 0 } else { 8 }]);
    let extra = !k.folder;
    let size = if extra { LONG as u32 } else { 0 };
    put4(&mut v, &[k.when, k.crc, size, size]);
    put(&mut v, &[k.name.len() as u16, if extra { 20 } else { 0 }]);
    v.extend(k.name.as_bytes());
    if extra {
        put(&mut v, &[1, 16]);
        put8(&mut v, &[k.size, k.packed]);
    }
    v
}
/// Its line in the list at the end.
fn entry(k: &Kept) -> Vec<u8> {
    let long = k.size >= LONG || k.packed >= LONG || k.at >= LONG;
    let cut = |n: u64| if long { LONG as u32 } else { n as u32 };
    let mut v = vec![];
    put4(&mut v, &[0x0201_4b50]);
    put(&mut v, &[45, 45, 0x800, if k.plain { 0 } else { 8 }]);
    put4(&mut v, &[k.when, k.crc, cut(k.packed), cut(k.size)]);
    put(&mut v, &[k.name.len() as u16, if long { 28 } else { 0 }, 0, 0, 0]);
    put4(&mut v, &[if k.folder { 0x10 } else { 0x20 }, cut(k.at)]);
    v.extend(k.name.as_bytes());
    if long {
        put(&mut v, &[1, 24]);
        put8(&mut v, &[k.size, k.packed, k.at]);
    }
    v
}
fn end(n: u64, at: u64, size: u64) -> Vec<u8> {
    let mut v = vec![];
    let long = n >= 0xffff || at >= LONG || size >= LONG;
    if long {
        put4(&mut v, &[0x0606_4b50]);
        put8(&mut v, &[44]);
        put(&mut v, &[45, 45]);
        put4(&mut v, &[0, 0]);
        put8(&mut v, &[n, n, size, at]);
        put4(&mut v, &[0x0706_4b50, 0]);
        put8(&mut v, &[at + size]);
        put4(&mut v, &[1]);
    }
    let many = if long { 0xffff } else { n as u16 };
    put4(&mut v, &[0x0605_4b50]);
    put(&mut v, &[0, 0, many, many]);
    put4(&mut v, &if long { [LONG as u32; 2] } else { [size as u32, at as u32] });
    put(&mut v, &[0]);
    v
}
