//! What each part of the computer is doing: the five along the top, and the big one that opens below them.
use super::tasks::{rate, whole};
use super::*;
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::i18n::exact;

pub const METERS: f32 = 88.0;
/// Of the memory: programs, changed, kept at hand and free.
const PARTS: [f32; 4] = [1.0, 0.62, 0.34, 0.12];

/// A part of the computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Big {
    Cpu,
    Memory,
    Disk,
    Net,
    Gpu,
}
impl Big {
    fn colour(self, c: &Palette) -> Color {
        let pick = |dark, light| rgb(if c.dark { dark } else { light });
        match self {
            Big::Cpu => c.accent,
            Big::Memory => pick(0xc792ea, 0x8a4fc0),
            Big::Disk => pick(0x7ddc9a, 0x2f8f50),
            Big::Net => pick(0xf0b35e, 0xb06a10),
            Big::Gpu => pick(0xf28b9b, 0xc04560),
        }
    }
}

pub fn green(c: &Palette) -> Color {
    Big::Disk.colour(c)
}
/// Bits, as networks are sold.
pub fn bits(v: f64) -> String {
    let b = v * 8.0;
    let (n, unit) = match b {
        b if b >= 1e9 => (b / 1e9, "Gbps"),
        b if b >= 1e6 => (b / 1e6, "Mbps"),
        b if b >= 1e3 => (b / 1e3, "Kbps"),
        _ => return "0".into(),
    };
    let s = if n < 10.0 { format!("{n:.1}") } else { format!("{n:.0}") };
    format!("{} {unit}", if smooth_core::i18n::decimal_comma() { s.replace('.', ",") } else { s })
}
fn number(v: f64, digits: usize) -> String {
    let s = format!("{v:.digits$}");
    if smooth_core::i18n::decimal_comma() {
        s.replace('.', ",")
    } else {
        s
    }
}

/// Write down what was measured, so that the graphs can go back a minute.
pub fn remember(d: &mut Desk) {
    let l = &d.load;
    let mut now: Vec<(String, f32)> = vec![("cpu".into(), l.stats.cpu), ("memory".into(), l.stats.mem_used as f32 / l.stats.mem_total.max(1) as f32)];
    now.push(("kernel".into(), l.cores.iter().map(|c| c.1).sum::<f32>() / l.cores.len().max(1) as f32));
    now.extend(l.cores.iter().enumerate().map(|(n, c)| (format!("core{n}"), c.0)));
    now.push(("disk".into(), l.drives.iter().map(|d| d.busy).fold(0.0, f32::max)));
    now.push(("net".into(), l.lines.iter().map(|n| n.down + n.up).sum::<f64>() as f32));
    now.push(("gpu".into(), l.gpu.unwrap_or(0.0)));
    for d in &l.drives {
        now.extend([(format!("disk{}", d.number), d.busy), (format!("read{}", d.number), d.read as f32), (format!("write{}", d.number), d.write as f32)]);
    }
    for n in &l.lines {
        now.extend([(format!("down{}", n.id), n.down as f32), (format!("up{}", n.id), n.up as f32)]);
    }
    for c in &l.cards {
        now.extend([(format!("own{}", c.id), c.own as f32), (format!("shared{}", c.id), c.shared as f32)]);
        now.extend(c.parts.iter().map(|p| (format!("part{}{}", c.id, p.0), p.1)));
    }
    for (k, v) in now {
        let h = d.past.entry(k).or_default();
        h.push_back(v);
        while h.len() > HISTORY {
            h.pop_front();
        }
    }
}

struct Plot {
    title: String,
    /// What the top edge stands for.
    top: String,
    max: f32,
    lines: Vec<(String, bool)>,
}
/// The next round number above everything in there, so that the scale does not move all the time.
fn above(st: &State, keys: &[&str], least: f32) -> f32 {
    let most = keys.iter().filter_map(|k| st.desk.past.get(*k)).flatten().copied().fold(least, f32::max);
    let ten = 10f32.powf(most.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * ten).find(|v| *v >= most).unwrap_or(most)
}
fn draw_lines(ui: &Ui, r: Rect, keys: &[(String, bool)], max: f32, col: Color) {
    for (k, main) in keys {
        let Some(h) = ui.st.desk.past.get(k).filter(|h| h.len() > 1) else { continue };
        // The newest is always on the right.
        let w = r.w * (h.len() - 1) as f32 / (HISTORY - 1) as f32;
        let v: Vec<f32> = h.iter().map(|v| v / max).collect();
        ui.p.chart(rect(r.right() - w, r.y, w, r.h), &v, if *main { 1.6 } else { 1.2 }, if *main { col } else { col.alpha(0.55) }, *main);
    }
}

/// How many there are of this part, by name.
pub fn several(st: &State, b: Big) -> Vec<String> {
    let l = &st.desk.load;
    match b {
        Big::Disk => l.drives.iter().map(|d| d.letters.clone()).collect(),
        Big::Net => l.lines.iter().map(|n| n.name.clone()).collect(),
        Big::Gpu => l.cards.iter().map(|c| st.desk.machine.cards.iter().find(|m| m.id == c.id).map_or("GPU".into(), |m| m.name.clone())).collect(),
        _ => vec![],
    }
}

/// The row of five.
pub fn draw(ui: &mut Ui, row: Rect) {
    let (c, st) = (ui.c, ui.st);
    let d = &st.desk;
    let l = &d.load;
    let ready = !d.groups.is_empty();
    let net = l.lines.iter().map(|n| n.down + n.up).sum::<f64>();
    let tiles = [
        (Big::Cpu, g::CPU, "CPU".to_string(), whole(l.stats.cpu)),
        (Big::Memory, g::MEMORY, tr("Memory").into(), format!("{} / {}", bytes(l.stats.mem_used), bytes(l.stats.mem_total))),
        (Big::Disk, g::DISK, tr("Disk").into(), whole(l.drives.iter().map(|d| d.busy).fold(0.0, f32::max))),
        (Big::Net, if l.lines.iter().any(|n| !n.wifi) || l.lines.is_empty() { g::ETHERNET } else { g::WIFI[g::WIFI.len() - 1] }, tr("Network").into(), bits(net)),
        (Big::Gpu, g::SCREEN, "GPU".into(), l.gpu.map_or("–".into(), whole)),
    ];
    for ((b, gl, name, value), r) in tiles.into_iter().zip(row.columns(5, 8.0)) {
        let on = d.big.is_some_and(|x| x.0 == b);
        ui.p.fill(r, 14.0, if on { c.raised } else { c.card });
        let mut q = r.inset(12.0, 9.0);
        let mut top = q.cut_top(18.0);
        ui.p.icon(gl, top.cut_left(17.0), 14.0, c.dim);
        top.cut_left(7.0);
        ui.text(&name, top, 12.5, 400, if on { c.text } else { c.dim });
        let value = if ready { value } else { "–".into() };
        // The memory has two numbers. Where they do not fit, the first will do.
        let line = q.cut_top(23.0);
        let shown = if ui.p.measure(&value, 15.5, 700) > line.w { value.split(" / ").next().unwrap_or_default().to_string() } else { value.clone() };
        ui.text(&shown, line, 15.5, 700, c.text);
        q.cut_top(4.0);
        let (key, max) = match b {
            Big::Cpu => ("cpu", 1.0),
            Big::Memory => ("memory", 1.0),
            Big::Disk => ("disk", 1.0),
            Big::Net => ("net", above(st, &["net"], 12_500.0)),
            Big::Gpu => ("gpu", 1.0),
        };
        draw_lines(ui, q, &[(key.to_string(), true)], max, b.colour(&c));
        let s = ui.spot(r, &name, 14.0, Act::Desk(Do::Big((!on).then_some((b, 0)))));
        (s.role, s.detail) = (Role::Toggle(on), value);
    }
}

fn plots(st: &State, b: Big, n: usize) -> Vec<Plot> {
    let l = &st.desk.load;
    let one = |title: &str, key: String| Plot { title: title.into(), top: String::new(), max: 1.0, lines: vec![(key, true)] };
    match b {
        Big::Cpu if st.desk.manager.by_core => (0..l.cores.len()).map(|n| one("", format!("core{n}"))).collect(),
        Big::Cpu => vec![Plot { title: String::new(), top: whole(1.0), max: 1.0, lines: vec![("cpu".into(), true), ("kernel".into(), false)] }],
        Big::Memory => vec![Plot { top: bytes(l.stats.mem_total), ..one("", "memory".into()) }],
        Big::Disk => {
            let Some(d) = l.drives.get(n) else { return vec![] };
            let (r, w) = (format!("read{}", d.number), format!("write{}", d.number));
            let max = above(st, &[&r, &w], 100_000.0);
            vec![
                Plot { top: whole(1.0), ..one(tr("Active time"), format!("disk{}", d.number)) },
                Plot { title: format!("{} / {}", tr("Read"), tr("Write")), top: rate(max as f64), max, lines: vec![(r, true), (w, false)] },
            ]
        }
        Big::Net => {
            let Some(n) = l.lines.get(n) else { return vec![] };
            let (a, b) = (format!("down{}", n.id), format!("up{}", n.id));
            let max = above(st, &[&a, &b], 12_500.0);
            vec![Plot { title: format!("{} / {}", tr("Received"), tr("Sent")), top: bits(max as f64), max, lines: vec![(a, true), (b, false)] }]
        }
        Big::Gpu => {
            let Some(card) = l.cards.get(n) else { return vec![] };
            let named = [("3D", "3D"), ("Copy", tr("Copy")), ("VideoDecode", tr("Video decoding")), ("VideoEncode", tr("Video encoding"))];
            let mut v: Vec<Plot> = named.iter().filter(|(k, _)| card.parts.iter().any(|p| p.0 == *k)).map(|(k, t)| one(t, format!("part{}{k}", card.id))).collect();
            if let Some(m) = st.desk.machine.cards.iter().find(|m| m.id == card.id) {
                v.extend([(tr("Dedicated memory"), "own", m.own), (tr("Shared memory"), "shared", m.shared)].into_iter().filter(|m| m.2 > 0).map(|(t, k, most)| Plot {
                    max: most as f32,
                    top: bytes(most),
                    ..one(t, format!("{k}{}", card.id))
                }));
            }
            v
        }
    }
}
/// How the graphs stand: in a row, how many rows, and how high each is.
fn grid(b: Big, n: usize, w: f32) -> (usize, usize, f32) {
    let across = match b {
        Big::Gpu if w < 620.0 => 2,
        Big::Gpu => 3,
        // Full rows if it can be.
        Big::Cpu if n > 1 => {
            let most = ((w / 92.0) as usize).clamp(4, 16).min(n);
            (4..=most).rev().find(|a| n.is_multiple_of(*a)).unwrap_or(most)
        }
        _ => n.max(1),
    };
    let down = n.div_ceil(across).max(1);
    (
        across,
        down,
        if down > 2 {
            44.0
        } else if down > 1 {
            64.0
        } else {
            132.0
        },
    )
}

/// Everything in numbers.
pub fn facts(st: &State, b: Big, n: usize) -> Vec<(&'static str, String)> {
    let (l, m) = (&st.desk.load, &st.desk.machine);
    let yes = |on: bool| if on { tr("Yes") } else { tr("No") }.to_string();
    let mut v = match b {
        Big::Cpu => {
            let p = &m.processor;
            vec![
                (tr("In use"), whole(l.stats.cpu)),
                (tr("Speed"), if l.speed > 0.0 { format!("{} GHz", number(p.base as f64 * l.speed as f64 / 1000.0, 2)) } else { String::new() }),
                (tr("Kernel"), whole(l.cores.iter().map(|c| c.1).sum::<f32>() / l.cores.len().max(1) as f32)),
                (tr("Up time"), exact(l.up_time as i64 / 60 * 60)),
                (tr("Processes"), l.processes.to_string()),
                (tr("Threads"), l.threads.to_string()),
                (tr("Handles"), l.handles.to_string()),
                (tr("Base speed"), format!("{} GHz", number(p.base as f64 / 1000.0, 2))),
                (tr("Sockets"), p.sockets.to_string()),
                (tr("Cores"), p.cores.to_string()),
                (tr("Logical processors"), p.logical.to_string()),
                (tr("Virtualization"), p.virtualization.map_or(String::new(), |on| if on { tr("On") } else { tr("Off") }.into())),
                ("L1", if p.caches[0] > 0 { bytes(p.caches[0]) } else { String::new() }),
                ("L2", if p.caches[1] > 0 { bytes(p.caches[1]) } else { String::new() }),
                ("L3", if p.caches[2] > 0 { bytes(p.caches[2]) } else { String::new() }),
            ]
        }
        Big::Memory => {
            let (r, x) = (&l.ram, &m.memory);
            vec![
                (tr("In use"), bytes(l.stats.mem_used)),
                (tr("Compressed"), bytes(r.packed)),
                (tr("Available"), bytes(l.stats.mem_total - l.stats.mem_used)),
                (tr("Committed"), format!("{} / {}", bytes(l.committed.0), bytes(l.committed.1))),
                (tr("Cached"), bytes(if r.standby > 0 { r.standby + r.changed } else { l.cached })),
                (tr("Paged pool"), bytes(r.paged)),
                (tr("Non-paged pool"), bytes(r.fixed)),
                (tr("Speed"), if x.speed > 0 { format!("{} MT/s", x.speed) } else { String::new() }),
                (tr("Slots used"), if x.slots > 0 { format!("{} / {}", x.used, x.slots) } else { String::new() }),
                (tr("Form factor"), x.form.into()),
                (tr("Hardware reserved"), bytes(x.reserved)),
            ]
        }
        Big::Disk => {
            let Some(d) = l.drives.get(n) else { return vec![] };
            let x = m.disks.get(&d.number).cloned().unwrap_or_default();
            vec![
                (tr("Active time"), whole(d.busy)),
                (tr("Response time"), format!("{} ms", number(d.answer, 1))),
                (tr("Read"), rate(d.read)),
                (tr("Write"), rate(d.write)),
                (tr("Capacity"), bytes(x.size)),
                (tr("Formatted"), bytes(x.formatted)),
                (tr("Type"), x.kind),
                (tr("System disk"), yes(x.system)),
                (tr("Page file"), yes(x.paging)),
            ]
        }
        Big::Net => {
            let Some(n) = l.lines.get(n) else { return vec![] };
            let x = m.adapters.get(&n.id).cloned().unwrap_or_default();
            let (ssid, strength) = x.wifi.map_or_else(Default::default, |w| (w.0, whole(w.1 as f32 / 100.0)));
            vec![
                (tr("Received"), bits(n.down)),
                (tr("Sent"), bits(n.up)),
                (tr("Type"), if n.wifi { "Wi-Fi" } else { "Ethernet" }.into()),
                (tr("Speed"), bits(n.speed as f64 / 8.0)),
                ("Wi-Fi", ssid),
                (tr("Signal"), strength),
                ("DNS", x.suffix),
                ("IPv4", x.v4.join(", ")),
                ("IPv6", x.v6.into_iter().find(|a| !a.starts_with("fe80")).unwrap_or_default()),
            ]
        }
        Big::Gpu => {
            let Some(card) = l.cards.get(n) else { return vec![] };
            let x = m.cards.iter().find(|m| m.id == card.id).cloned().unwrap_or_default();
            vec![
                (tr("In use"), whole(card.busy)),
                (tr("Temperature"), card.heat.map_or(String::new(), |h| format!("{h:.0} °C"))),
                (tr("Dedicated memory"), format!("{} / {}", bytes(card.own), bytes(x.own))),
                (tr("Shared memory"), format!("{} / {}", bytes(card.shared), bytes(x.shared))),
                (tr("Driver"), x.driver),
                (tr("Driver date"), x.date),
                ("DirectX", x.level.into()),
                (tr("Location"), x.place.map_or(String::new(), |p| format!("PCI {}:{}.{}", p[0], p[1], p[2]))),
            ]
        }
    };
    v.retain(|f| !f.1.is_empty());
    v
}
/// The device behind it.
pub fn model(st: &State, b: Big, n: usize) -> String {
    let (l, m) = (&st.desk.load, &st.desk.machine);
    match b {
        Big::Cpu => m.processor.name.clone(),
        Big::Memory => bytes(l.stats.mem_total),
        Big::Disk => l.drives.get(n).and_then(|d| m.disks.get(&d.number)).map_or(String::new(), |d| d.model.clone()),
        Big::Net => l.lines.get(n).map_or(String::new(), |n| n.of.clone()),
        Big::Gpu => l.cards.get(n).and_then(|c| m.cards.iter().find(|m| m.id == c.id)).map_or(String::new(), |c| c.name.clone()),
    }
}
fn title_of(b: Big) -> &'static str {
    match b {
        Big::Cpu => "CPU",
        Big::Memory => tr("Memory"),
        Big::Disk => tr("Disk"),
        Big::Net => tr("Network"),
        Big::Gpu => "GPU",
    }
}
fn across(w: f32) -> usize {
    ((w / 190.0) as usize).clamp(3, 6)
}
const FACT: f32 = 41.0;

/// Where each number goes: line, column, and whether it needs the next one, too.
fn places(ui: &Ui, v: &[(&'static str, String)], w: f32) -> (Vec<(usize, usize, bool)>, usize) {
    let n = across(w);
    let one = w / n as f32 - 14.0;
    let (mut line, mut col, mut out) = (0, 0, vec![]);
    for (_, s) in v {
        let two = ui.p.measure(s, 13.0, 600) > one;
        if col + 1 + two as usize > n {
            (line, col) = (line + 1, 0);
        }
        out.push((line, col, two));
        col += 1 + two as usize;
    }
    (out, line + 1)
}
/// How high the big one is.
pub fn high(ui: &Ui, w: f32) -> f32 {
    let Some((b, n)) = ui.st.desk.big else { return 0.0 };
    let w = w - 30.0;
    let (_, down, h) = grid(b, plots(ui.st, b, n).len(), w);
    let lines = places(ui, &facts(ui.st, b, n), w).1;
    let named = if matches!(b, Big::Disk | Big::Net | Big::Gpu) { 18.0 } else { 0.0 };
    12.0 + 34.0 + if several(ui.st, b).len() > 1 { 42.0 } else { 0.0 } + down as f32 * (h + named + 8.0) + if b == Big::Memory { 24.0 } else { 0.0 } + 6.0 + lines as f32 * FACT + 4.0
}
pub fn panel(ui: &mut Ui, r: Rect) {
    let (c, st) = (ui.c, ui.st);
    let Some((b, n)) = st.desk.big else { return };
    let col = b.colour(&c);
    ui.p.fill(r, 16.0, c.card);
    let mut q = r.inset(15.0, 12.0);
    let mut head = q.cut_top(34.0);
    let tools = [(g::CLOSE, tr("Close"), Do::Big(None)), (g::COPY, tr("Copy"), Do::CopyFacts), (g::WINDOW, tr("Resource Monitor"), Do::Program("resmon.exe"))];
    for (gl, label, act) in tools {
        let b = head.cut_right(30.0).center(30.0, 28.0);
        ui.p.icon(gl, b, 13.0, c.dim);
        ui.spot(b, label, 9.0, Act::Desk(act));
    }
    if b == Big::Cpu && st.desk.load.cores.len() > 1 {
        let items = [(tr("Overall").to_string(), !st.desk.manager.by_core, Act::Desk(Do::ByCore(false))), (tr("Per core").to_string(), st.desk.manager.by_core, Act::Desk(Do::ByCore(true)))];
        let w = items.iter().map(|i| ui.p.measure(&i.0, 12.5, 600)).fold(0.0, f32::max).ceil() * 2.0 + 40.0;
        head.cut_right(8.0);
        let s = head.cut_right(w);
        ui.segments(rect(s.x, s.y, s.w, 30.0), &items);
    }
    let t = title_of(b);
    let w = ui.p.measure(t, 18.0, 700).ceil() + 2.0;
    ui.text(t, head.cut_left(w), 18.0, 700, c.text);
    head.cut_left(12.0);
    head.cut_right(8.0);
    ui.text(&model(st, b, n), rect(head.x, head.y + 1.0, head.w, head.h), 12.5, 400, c.dim);
    let names = several(st, b);
    if names.len() > 1 {
        let row = q.cut_top(42.0);
        let items: Vec<_> = names.into_iter().enumerate().map(|(i, s)| (s, i == n, Act::Desk(Do::Big(Some((b, i)))))).collect();
        ui.segments(rect(row.x, row.y + 2.0, row.w, 32.0), &items);
    }
    let all = plots(st, b, n);
    let (across, _, h) = grid(b, all.len(), q.w);
    let named = matches!(b, Big::Disk | Big::Net | Big::Gpu);
    for some in all.chunks(across) {
        let mut line = q.cut_top(h + if named { 18.0 } else { 0.0 });
        q.cut_top(8.0);
        if named {
            let names = line.cut_top(18.0);
            for (p, r) in some.iter().zip(names.columns(across, 8.0)) {
                let tw = ui.p.measure(&p.top, 11.5, 400).ceil() + 2.0;
                ui.right(&p.top, r, 11.5, 400, c.faint);
                ui.text(&p.title, rect(r.x, r.y, r.w - tw - 6.0, r.h), 11.5, 400, c.dim);
            }
        }
        for (p, r) in some.iter().zip(line.columns(across, 8.0)) {
            ui.p.fill(r, 8.0, c.well);
            for k in 1..4 {
                ui.p.fill(rect(r.x, r.y + r.h * k as f32 / 4.0, r.w, 1.0), 0.0, c.faint.alpha(0.12));
            }
            let lines = &p.lines;
            draw_lines(ui, r.inset(0.0, 2.0), lines, p.max, col);
        }
    }
    if b == Big::Memory {
        let (l, bar) = (&st.desk.load, rect(q.x, q.y + 4.0, q.w, 12.0));
        q.cut_top(24.0);
        let total = l.stats.mem_total.max(1) as f32;
        let mut x = bar.x;
        let free = l.ram.free.min(l.stats.mem_total - l.stats.mem_used);
        for (part, v) in PARTS.into_iter().zip([l.stats.mem_used.saturating_sub(l.ram.changed), l.ram.changed, l.ram.standby, free]) {
            let w = (bar.w * v as f32 / total).min(bar.right() - x);
            if w >= 1.0 {
                ui.p.fill(rect(x, bar.y, (w - 1.5).max(1.0), bar.h), 3.0, col.alpha(part));
            }
            x += w;
        }
    }
    q.cut_top(6.0);
    let v = facts(st, b, n);
    let one = q.w / self::across(q.w) as f32;
    for ((name, value), (line, column, two)) in v.iter().zip(places(ui, &v, q.w).0) {
        let r = rect(q.x + column as f32 * one, q.y + line as f32 * FACT, one * (1.0 + two as u8 as f32) - 14.0, FACT);
        ui.text(name, rect(r.x, r.y, r.w, 17.0), 11.5, 400, c.dim);
        ui.text(value, rect(r.x, r.y + 16.0, r.w, 19.0), 13.0, 600, c.text);
    }
}
