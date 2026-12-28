//! Everything that can be set about what plays and what listens: what the old sound window of Windows and its settings have.
#![allow(non_snake_case)] // for the interfaces of Windows, whose names are not ours
use crate::audio::{controls, enumerator};
use crate::util::take;
use crate::Post;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;
use windows::core::*;
use windows::Media::Audio::{SetDefaultSpatialAudioFormatStatus, SpatialAudioDeviceConfiguration, SpatialAudioFormatSubtype};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PROPVARIANT};
use windows::Win32::System::Com::*;
use windows::Win32::System::WinRT::RoGetActivationFactory;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum There {
    #[default]
    Ready,
    /// Somebody has turned it off.
    Off,
    /// Nothing is plugged in.
    Unplugged,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Piece {
    pub id: String,
    /// What it is called, which can be changed.
    pub name: String,
    /// The sound card or headset it belongs to.
    pub of: String,
    pub input: bool,
    /// What it looks like: Windows has a number for each kind.
    pub form: u32,
    pub there: There,
}
/// All there is, and what is used for what.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Gear {
    pub all: Vec<Piece>,
    /// What plays and what listens.
    pub usual: [String; 2],
    /// The same for calls.
    pub calls: [String; 2],
}
/// How often a second, how fine, and the room each value takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Quality {
    pub rate: u32,
    pub bits: u16,
    pub room: u16,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Gain {
    pub name: String,
    /// In dB.
    pub from: f32,
    pub to: f32,
    pub now: f32,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Listen {
    pub on: bool,
    /// Where it is heard; empty for whatever is in use.
    pub to: String,
    /// Goes on when the computer runs on its battery.
    pub on_battery: bool,
}
/// Everything about one of them.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Detail {
    pub id: String,
    pub volume: f32,
    pub muted: bool,
    /// How loud each speaker is, from the left.
    pub sides: Vec<f32>,
    pub quality: Quality,
    pub qualities: Vec<Quality>,
    /// Where the speakers stand, as Windows numbers them.
    pub setup: u32,
    pub setups: Vec<u32>,
    pub full_range: Option<bool>,
    /// Programs may have it for themselves, and those come first.
    pub alone: (bool, bool),
    pub effects: Option<bool>,
    /// Surround sound for headphones: all kinds there are, and the one in use. Empty is none.
    pub spaces: Vec<(String, String)>,
    pub space: String,
    pub listen: Option<Listen>,
    pub gains: Vec<Gain>,
    pub levels_itself: Option<bool>,
    /// What the device manager calls it.
    pub instance: String,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    Rename(String),
    Use,
    UseForCalls,
    On(bool),
    Volume(f32),
    Mute(bool),
    Side(u32, f32),
    Quality(Quality),
    Setup(u32),
    FullRange(bool),
    Alone(bool),
    AloneFirst(bool),
    Effects(bool),
    Space(String),
    Listen(Listen),
    Gain(usize, f32),
    LevelsItself(bool),
    /// Quality and exclusive use as they were at first.
    Defaults,
}

const DESC: PROPERTYKEY = key(0xa45c254e_df1c_4efd_8020_67d146a850e0, 2);
const CARD: PROPERTYKEY = key(0xb3f8fa53_0004_438e_9003_51a46e139bfc, 6);
const CARD_ID: PROPERTYKEY = key(0xb3f8fa53_0004_438e_9003_51a46e139bfc, 2);
const ALONE: PROPERTYKEY = key(0xb3f8fa53_0004_438e_9003_51a46e139bfc, 3);
const ALONE_FIRST: PROPERTYKEY = key(0xb3f8fa53_0004_438e_9003_51a46e139bfc, 4);
const FORM: PROPERTYKEY = key(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e, 0);
const SPEAKERS: PROPERTYKEY = key(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e, 3);
const NO_EFFECTS: PROPERTYKEY = key(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e, 5);
const FULL_RANGE: PROPERTYKEY = key(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e, 6);
/// The part of the driver that improves the sound. Without one there is nothing to turn off.
const EFFECTS: [PROPERTYKEY; 4] =
    [key(0xd04e05a6_594b_4fb6_a80d_01af5eed7d1d, 2), key(0xd04e05a6_594b_4fb6_a80d_01af5eed7d1d, 5), key(0xd04e05a6_594b_4fb6_a80d_01af5eed7d1d, 6), key(0xd04e05a6_594b_4fb6_a80d_01af5eed7d1d, 7)];
const LISTEN_TO: PROPERTYKEY = key(0x24dbb0fc_9311_4b3d_9cf0_18ff155639d4, 0);
const LISTEN: PROPERTYKEY = key(0x24dbb0fc_9311_4b3d_9cf0_18ff155639d4, 1);
const LISTEN_SAVES: PROPERTYKEY = key(0x24dbb0fc_9311_4b3d_9cf0_18ff155639d4, 2);
const fn key(set: u128, pid: u32) -> PROPERTYKEY {
    PROPERTYKEY { fmtid: GUID::from_u128(set), pid }
}

/// A value the way Windows passes them on. Only the kinds that are needed here.
#[repr(C)]
#[derive(Clone, Copy)]
struct Raw {
    kind: u16,
    _none: [u16; 3],
    value: usize,
    _more: usize,
}
const EMPTY: Raw = Raw { kind: 0, _none: [0; 3], value: 0, _more: 0 };
enum Value {
    Text(String),
    Number(u32),
    Flag(bool),
}

#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn GetMixFormat(&self, id: PCWSTR, f: *mut *mut WAVEFORMATEX) -> HRESULT;
    fn GetDeviceFormat(&self, id: PCWSTR, usual: i32, f: *mut *mut WAVEFORMATEX) -> HRESULT;
    fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
    fn SetDeviceFormat(&self, id: PCWSTR, device: *const WAVEFORMATEX, mix: *const WAVEFORMATEX) -> HRESULT;
    fn GetProcessingPeriod(&self) -> HRESULT;
    fn SetProcessingPeriod(&self) -> HRESULT;
    fn GetShareMode(&self) -> HRESULT;
    fn SetShareMode(&self) -> HRESULT;
    fn GetPropertyValue(&self, id: PCWSTR, effects: i32, key: *const PROPERTYKEY, v: *mut Raw) -> HRESULT;
    fn SetPropertyValue(&self, id: PCWSTR, effects: i32, key: *const PROPERTYKEY, v: *const Raw) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
    fn SetEndpointVisibility(&self, id: PCWSTR, on: i32) -> HRESULT;
}
const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

struct Policy(IPolicyConfig, HSTRING);
impl Policy {
    fn of(id: &str) -> Result<Policy> {
        Ok(Policy(unsafe { CoCreateInstance(&POLICY, None, CLSCTX_ALL)? }, HSTRING::from(id)))
    }
    fn id(&self) -> PCWSTR {
        PCWSTR(self.1.as_ptr())
    }
    fn get(&self, effects: bool, k: &PROPERTYKEY) -> Option<Value> {
        unsafe {
            let mut v = EMPTY;
            self.0.GetPropertyValue(self.id(), effects as i32, k, &mut v).ok().ok()?;
            let found = match v.kind {
                // The usual kinds of text, number and yes or no.
                31 if v.value != 0 => PCWSTR(v.value as *const u16).to_string().ok().map(Value::Text),
                19 | 3 => Some(Value::Number(v.value as u32)),
                11 => Some(Value::Flag(v.value as u16 != 0)),
                _ => None,
            };
            let _ = PropVariantClear(&mut v as *mut Raw as *mut PROPVARIANT);
            found
        }
    }
    fn set(&self, effects: bool, k: &PROPERTYKEY, v: Value) -> Result<()> {
        let text;
        let raw = match v {
            Value::Text(t) => {
                text = HSTRING::from(t);
                Raw { kind: 31, value: text.as_ptr() as usize, ..EMPTY }
            }
            Value::Number(n) => Raw { kind: 19, value: n as usize, ..EMPTY },
            Value::Flag(b) => Raw { kind: 11, value: if b { 0xffff } else { 0 }, ..EMPTY },
        };
        unsafe { self.0.SetPropertyValue(self.id(), effects as i32, k, &raw).ok() }
    }
    fn number(&self, effects: bool, k: &PROPERTYKEY) -> Option<u32> {
        match self.get(effects, k)? {
            Value::Number(n) => Some(n),
            Value::Flag(b) => Some(b as u32),
            Value::Text(_) => None,
        }
    }
    fn text(&self, k: &PROPERTYKEY) -> Option<String> {
        match self.get(false, k)? {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }
    fn format(&self) -> Option<WAVEFORMATEXTENSIBLE> {
        unsafe {
            let mut f = std::ptr::null_mut();
            self.0.GetDeviceFormat(self.id(), 0, &mut f).ok().ok()?;
            let w = whole(f);
            CoTaskMemFree(Some(f as _));
            w
        }
    }
}
/// The long form of it, whichever Windows has given.
unsafe fn whole(f: *const WAVEFORMATEX) -> Option<WAVEFORMATEXTENSIBLE> {
    unsafe {
        if f.is_null() {
            return None;
        }
        let s = f.read_unaligned();
        if s.wFormatTag as u32 == 0xfffe && s.cbSize >= 22 {
            return Some((f as *const WAVEFORMATEXTENSIBLE).read_unaligned());
        }
        Some(wave(Quality { rate: s.nSamplesPerSec, bits: s.wBitsPerSample, room: s.wBitsPerSample }, s.nChannels, if s.nChannels == 1 { 4 } else { 3 }, s.wFormatTag == 3))
    }
}
fn wave(q: Quality, channels: u16, setup: u32, float: bool) -> WAVEFORMATEXTENSIBLE {
    let block = channels * q.room / 8;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX { wFormatTag: 0xfffe, nChannels: channels, nSamplesPerSec: q.rate, nAvgBytesPerSec: q.rate * block as u32, nBlockAlign: block, wBitsPerSample: q.room, cbSize: 22 },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: q.bits },
        dwChannelMask: setup,
        SubFormat: GUID::from_values(if float { 3 } else { 1 }, 0, 0x10, [0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]),
    }
}
fn quality(w: &WAVEFORMATEXTENSIBLE) -> Quality {
    let (room, bits) = (w.Format.wBitsPerSample, unsafe { w.Samples.wValidBitsPerSample });
    Quality { rate: w.Format.nSamplesPerSec, bits: if bits == 0 { room } else { bits }, room }
}

fn device(id: &str) -> Result<IMMDevice> {
    unsafe { enumerator()?.GetDevice(&HSTRING::from(id)) }
}
pub fn gear() -> Gear {
    let look = || -> Result<Gear> {
        unsafe {
            let e = enumerator()?;
            let mut g = Gear::default();
            for (n, way) in [eRender, eCapture].into_iter().enumerate() {
                let c = e.EnumAudioEndpoints(way, DEVICE_STATE(DEVICE_STATEMASK_ALL))?;
                for d in (0..c.GetCount()?).filter_map(|i| c.Item(i).ok()) {
                    let there = match d.GetState()? {
                        DEVICE_STATE_ACTIVE => There::Ready,
                        DEVICE_STATE_DISABLED => There::Off,
                        _ => There::Unplugged,
                    };
                    let Ok(p) = d.OpenPropertyStore(STGM_READ) else { continue };
                    let text = |k: &PROPERTYKEY| p.GetValue(k).map(|v| v.to_string()).unwrap_or_default();
                    let form = p.GetValue(&FORM).ok().and_then(|v| u32::try_from(&v).ok()).unwrap_or(1);
                    g.all.push(Piece { id: take(d.GetId()?), name: text(&DESC), of: text(&CARD), input: n == 1, form, there });
                }
                let used = |role| e.GetDefaultAudioEndpoint(way, role).and_then(|d| d.GetId()).map(take).unwrap_or_default();
                (g.usual[n], g.calls[n]) = (used(eMultimedia), used(eCommunications));
            }
            g.all.sort_by_key(|p| (p.input, p.there as u8, p.name.to_lowercase()));
            Ok(g)
        }
    };
    look().unwrap_or_default()
}

/// The channels of these setups, as Windows' own window offers them: stereo, four, 5.1 and 7.1.
const SETUPS: [(u16, u32); 6] = [(1, 4), (2, 3), (4, 0x33), (6, 0x3f), (6, 0x60f), (8, 0x63f)];
const RATES: [u32; 10] = [8000, 16000, 32000, 44100, 48000, 88200, 96000, 176400, 192000, 384000];
fn plays(c: &IAudioClient, w: &WAVEFORMATEXTENSIBLE) -> HRESULT {
    unsafe { c.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, w as *const _ as *const WAVEFORMATEX, None) }
}
/// Everything about it that can be set. Asks the driver a lot, so it takes a moment.
pub fn detail(id: &str) -> Option<Detail> {
    unsafe {
        let (d, p) = (device(id).ok()?, Policy::of(id).ok()?);
        let mut out = Detail { id: id.into(), ..Default::default() };
        let input = d.cast::<IMMEndpoint>().and_then(|e| e.GetDataFlow()).is_ok_and(|f| f == eCapture);
        let on = |v: Option<u32>, usual: bool| v.map_or(usual, |v| v != 0);
        out.alone = (on(p.number(false, &ALONE), true), on(p.number(false, &ALONE_FIRST), true));
        if EFFECTS.iter().any(|k| p.get(true, k).is_some()) {
            out.effects = Some(p.number(true, &NO_EFFECTS).unwrap_or(0) == 0);
        }
        out.instance = p.text(&CARD_ID).and_then(|t| t.split_once('.').map(|t| t.1.to_string())).unwrap_or_default();
        if input {
            out.listen = Some(Listen { on: on(p.number(false, &LISTEN), false), to: p.text(&LISTEN_TO).unwrap_or_default(), on_battery: !on(p.number(false, &LISTEN_SAVES), false) });
        }
        if let Ok(v) = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
            (out.volume, out.muted) = (v.GetMasterVolumeLevelScalar().unwrap_or(0.0), v.GetMute().is_ok_and(|m| m.as_bool()));
            out.sides = (0..v.GetChannelCount().unwrap_or(0)).filter_map(|i| v.GetChannelVolumeLevelScalar(i).ok()).collect();
        }
        if let (Some(w), Ok(c)) = (p.format(), d.Activate::<IAudioClient>(CLSCTX_ALL, None)) {
            let (now, channels) = (quality(&w), w.Format.nChannels);
            (out.quality, out.setup) = (now, w.dwChannelMask);
            // Whether anybody may ask at all.
            let closed = plays(&c, &w) == AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED;
            for rate in RATES {
                for bits in [16, 24, 32] {
                    let rooms: &[u16] = if bits == 24 { &[24, 32] } else { &[bits] };
                    let fits = |room: &u16| {
                        let q = Quality { rate, bits, room: *room };
                        (closed && (44100..=192_000).contains(&rate) && bits < 32 || plays(&c, &wave(q, channels, w.dwChannelMask, false)).is_ok()).then_some(q)
                    };
                    if (rate, bits) == (now.rate, now.bits) {
                        out.qualities.push(now);
                    } else if let Some(q) = rooms.iter().find_map(fits) {
                        out.qualities.push(q);
                    }
                }
            }
            if !out.qualities.contains(&now) {
                out.qualities.push(now);
            }
            if !input {
                let usual = [now, Quality { rate: 48000, bits: 16, room: 16 }, Quality { rate: 48000, bits: 24, room: 32 }];
                for (n, mask) in SETUPS {
                    if mask == w.dwChannelMask || n > 1 && usual.iter().any(|q| plays(&c, &wave(*q, n, mask, false)).is_ok()) {
                        out.setups.push(mask);
                    }
                }
                out.full_range = p.number(false, &FULL_RANGE).map(|m| m & 3 == 3);
            }
        }
        if !input {
            (out.spaces, out.space) = spaces(id).unwrap_or_default();
        }
        let parts = parts(&d);
        // The volume of the whole goes down from there; what only adds to it is a gain of its own.
        out.gains = parts.gains.iter().map(|g| g.0.clone()).collect();
        out.levels_itself = parts.auto.as_ref().and_then(|a| a.GetEnabled().ok()).map(|b| b.as_bool());
        Some(out)
    }
}

/// What the driver has on the way from the plug to Windows.
#[derive(Default)]
struct Parts {
    gains: Vec<(Gain, IAudioVolumeLevel)>,
    auto: Option<IAudioAutoGainControl>,
}
fn inside<T: Interface>(p: &IPart) -> Result<T> {
    unsafe {
        let mut out = std::ptr::null_mut();
        p.Activate(CLSCTX_ALL.0, &T::IID, Some(&mut out))?;
        if out.is_null() {
            Err(Error::empty())
        } else {
            Ok(T::from_raw(out))
        }
    }
}
fn parts(d: &IMMDevice) -> Parts {
    let mut out = Parts::default();
    unsafe {
        let start = || -> Result<IPart> { d.Activate::<IDeviceTopology>(CLSCTX_ALL, None)?.GetConnector(0)?.GetConnectedTo()?.cast() };
        let input = d.cast::<IMMEndpoint>().and_then(|e| e.GetDataFlow()).is_ok_and(|f| f == eCapture);
        let (mut next, mut seen) = (start().into_iter().collect::<Vec<_>>(), vec![]);
        while let Some(p) = next.pop() {
            let Ok(id) = p.GetGlobalId().map(take) else { continue };
            // A driver could lead around in a circle.
            if seen.contains(&id) || seen.len() > 60 {
                continue;
            }
            seen.push(id);
            if let Ok(v) = inside::<IAudioVolumeLevel>(&p) {
                let (mut from, mut to, mut step) = (0.0, 0.0, 0.0);
                if v.GetLevelRange(0, &mut from, &mut to, &mut step).is_ok() && from >= 0.0 && to > from {
                    let name = p.GetName().map(take).unwrap_or_default();
                    out.gains.push((Gain { name, from, to, now: v.GetLevel(0).unwrap_or(from) }, v));
                }
            }
            if out.auto.is_none() {
                out.auto = inside::<IAudioAutoGainControl>(&p).ok();
            }
            let more = if input { p.EnumPartsIncoming() } else { p.EnumPartsOutgoing() };
            if let Ok(l) = more {
                next.extend((0..l.GetCount().unwrap_or(0)).filter_map(|i| l.GetPart(i).ok()));
            }
        }
    }
    out
}

/// The name of a device for the newer parts of Windows.
fn long(id: &str, input: bool) -> String {
    let class = if input { "2eef81be-33fa-4800-9670-1cd474972c3f" } else { "e6327cad-dcec-4949-ae8a-991e976a79d2" };
    format!(r"\\?\SWD#MMDEVAPI#{id}#{{{class}}}")
}
/// The kinds of surround sound it can do, by id and name, and the one in use.
fn spaces(id: &str) -> Result<(Vec<(String, String)>, String)> {
    let c = SpatialAudioDeviceConfiguration::GetForDeviceId(&HSTRING::from(long(id, false)))?;
    if !c.IsSpatialAudioSupported()? {
        return Ok(Default::default());
    }
    let mut all = vec![];
    for (kind, name) in [
        (SpatialAudioFormatSubtype::WindowsSonic()?, "Windows Sonic"),
        (SpatialAudioFormatSubtype::DolbyAtmosForHeadphones()?, "Dolby Atmos"),
        (SpatialAudioFormatSubtype::DolbyAtmosForHomeTheater()?, "Dolby Atmos Home Theater"),
        (SpatialAudioFormatSubtype::DolbyAtmosForSpeakers()?, "Dolby Atmos Speakers"),
        (SpatialAudioFormatSubtype::DTSHeadphoneX()?, "DTS Headphone:X"),
        (SpatialAudioFormatSubtype::DTSXUltra()?, "DTS:X Ultra"),
    ] {
        if c.IsSpatialAudioFormatSupported(&kind).unwrap_or(false) {
            all.push((kind.to_string_lossy(), name.to_string()));
        }
    }
    let now = c.DefaultSpatialAudioFormat()?.to_string_lossy();
    let known = all.iter().any(|a| a.0.eq_ignore_ascii_case(&now));
    Ok((all, if known { now } else { String::new() }))
}

/// Change it. False if Windows or the driver would not have it.
pub fn fix(id: &str, f: Fix) -> bool {
    let work = || -> Result<()> {
        unsafe {
            let p = Policy::of(id)?;
            let volume = || device(id)?.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None);
            match f {
                Fix::Rename(name) => p.set(false, &DESC, Value::Text(name)),
                Fix::Use => crate::audio::choose(id),
                Fix::UseForCalls => p.0.SetDefaultEndpoint(p.id(), eCommunications).ok(),
                Fix::On(on) => p.0.SetEndpointVisibility(p.id(), on as i32).ok(),
                Fix::Volume(v) => volume()?.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null()),
                Fix::Mute(on) => volume()?.SetMute(on, std::ptr::null()),
                Fix::Side(n, v) => volume()?.SetChannelVolumeLevelScalar(n, v.clamp(0.0, 1.0), std::ptr::null()),
                Fix::Quality(q) => {
                    let w = p.format().ok_or(Error::empty())?;
                    format(&p, q, w.Format.nChannels, w.dwChannelMask)
                }
                Fix::Setup(mask) => {
                    let now = quality(&p.format().ok_or(Error::empty())?);
                    let channels = mask.count_ones() as u16;
                    let c: IAudioClient = device(id)?.Activate(CLSCTX_ALL, None)?;
                    let q = [now, Quality { rate: 48000, bits: 16, room: 16 }, Quality { rate: 48000, bits: 24, room: 32 }]
                        .into_iter()
                        .find(|q| plays(&c, &wave(*q, channels, mask, false)).is_ok())
                        .unwrap_or(now);
                    format(&p, q, channels, mask)?;
                    p.set(false, &SPEAKERS, Value::Number(mask))
                }
                Fix::FullRange(on) => {
                    let mask = p.format().map_or(3, |w| w.dwChannelMask);
                    p.set(false, &FULL_RANGE, Value::Number(if on { mask } else { 0 }))
                }
                Fix::Alone(on) => {
                    p.set(false, &ALONE, Value::Number(on as u32))?;
                    // Without the first the second means nothing.
                    if on {
                        Ok(())
                    } else {
                        p.set(false, &ALONE_FIRST, Value::Number(0))
                    }
                }
                Fix::AloneFirst(on) => p.set(false, &ALONE_FIRST, Value::Number(on as u32)),
                Fix::Effects(on) => p.set(true, &NO_EFFECTS, Value::Number(!on as u32)),
                Fix::Space(kind) => {
                    let c = SpatialAudioDeviceConfiguration::GetForDeviceId(&HSTRING::from(long(id, false)))?;
                    let kind = if kind.is_empty() { "{00000000-0000-0000-0000-000000000000}" } else { &kind };
                    let r = c.SetDefaultSpatialAudioFormatAsync(&HSTRING::from(kind))?.join()?;
                    if r.Status()? == SetDefaultSpatialAudioFormatStatus::Succeeded {
                        Ok(())
                    } else {
                        Err(Error::empty())
                    }
                }
                Fix::Listen(l) => {
                    p.set(false, &LISTEN_TO, Value::Text(l.to))?;
                    p.set(false, &LISTEN_SAVES, Value::Flag(!l.on_battery))?;
                    p.set(false, &LISTEN, Value::Flag(l.on))
                }
                Fix::Gain(n, db) => {
                    let all = parts(&device(id)?);
                    let (g, v) = all.gains.get(n).ok_or(Error::empty())?;
                    v.SetLevelUniform(db.clamp(g.from, g.to), None)
                }
                Fix::Defaults => {
                    p.set(false, &ALONE, Value::Number(1))?;
                    p.set(false, &ALONE_FIRST, Value::Number(1))?;
                    p.0.ResetDeviceFormat(p.id()).ok()
                }
                Fix::LevelsItself(on) => parts(&device(id)?).auto.ok_or(Error::empty())?.SetEnabled(on, None),
            }
        }
    };
    work().is_ok()
}
fn format(p: &Policy, q: Quality, channels: u16, mask: u32) -> Result<()> {
    let device = wave(q, channels, mask, false);
    // Windows mixes in this form, whatever the device wants.
    let mix = wave(Quality { rate: q.rate, bits: 32, room: 32 }, channels, mask, true);
    unsafe { p.0.SetDeviceFormat(p.id(), &device as *const _ as _, &mix as *const _ as _).ok() }
}

// ---- What programs use

/// Inside of Windows, for its own mixer. It has been in every Windows 11 like this.
#[interface("ab3d4648-e242-459f-b02f-541c70306324")]
unsafe trait IAudioPolicyConfigFactory: IUnknown {
    // What everything of this newer kind starts with.
    fn x(&self) -> HRESULT;
    fn y(&self) -> HRESULT;
    fn z(&self) -> HRESULT;
    fn a(&self) -> HRESULT;
    fn b(&self) -> HRESULT;
    fn c(&self) -> HRESULT;
    fn d(&self) -> HRESULT;
    fn e(&self) -> HRESULT;
    fn f(&self) -> HRESULT;
    fn g(&self) -> HRESULT;
    fn h(&self) -> HRESULT;
    fn i(&self) -> HRESULT;
    fn j(&self) -> HRESULT;
    fn k(&self) -> HRESULT;
    fn l(&self) -> HRESULT;
    fn m(&self) -> HRESULT;
    fn n(&self) -> HRESULT;
    fn o(&self) -> HRESULT;
    fn p(&self) -> HRESULT;
    fn q(&self) -> HRESULT;
    fn r(&self) -> HRESULT;
    fn s(&self) -> HRESULT;
    fn SetPersisted(&self, pid: u32, way: EDataFlow, role: ERole, id: *mut core::ffi::c_void) -> HRESULT;
    fn GetPersisted(&self, pid: u32, way: EDataFlow, role: ERole, id: *mut *mut core::ffi::c_void) -> HRESULT;
    fn ClearAll(&self) -> HRESULT;
}
fn router() -> Result<IAudioPolicyConfigFactory> {
    unsafe { RoGetActivationFactory(h!("Windows.Media.Internal.AudioPolicyConfig")) }
}
/// What a program plays through and listens with; empty for whatever is in use.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Route {
    pub pids: Vec<u32>,
    pub to: [String; 2],
    /// It has a microphone open.
    pub listens: bool,
}
/// Of all programs that have to do with sound at the moment, by their path.
pub fn routes() -> HashMap<String, Route> {
    let mut out: HashMap<String, Route> = HashMap::new();
    unsafe {
        let Ok(e) = enumerator() else { return out };
        for way in [eRender, eCapture] {
            let Ok(all) = e.EnumAudioEndpoints(way, DEVICE_STATE_ACTIVE) else { continue };
            for d in (0..all.GetCount().unwrap_or(0)).filter_map(|i| all.Item(i).ok()) {
                for (c, _, exe) in controls(&d).unwrap_or_default().into_iter().filter(|c| !c.2.is_empty()) {
                    let r = out.entry(exe).or_default();
                    r.listens |= way == eCapture;
                    r.pids.extend(c.GetProcessId().ok());
                }
            }
        }
        let router = router();
        for r in out.values_mut() {
            r.pids.sort_unstable();
            r.pids.dedup();
            let (Ok(f), Some(pid)) = (&router, r.pids.first()) else { continue };
            for (n, way) in [eRender, eCapture].into_iter().enumerate() {
                let mut id = HSTRING::new();
                if f.GetPersisted(*pid, way, eMultimedia, &mut id as *mut HSTRING as _).is_ok() {
                    // Only what stands in the middle is the name of the device.
                    r.to[n] = id.to_string_lossy().split('#').nth(2).unwrap_or_default().to_string();
                }
            }
        }
    }
    out
}
/// The programs play through this from now on, or listen with it. Nothing: whatever is in use.
pub fn send(pids: &[u32], input: bool, id: &str) -> bool {
    let Ok(f) = router() else { return false };
    let id = if id.is_empty() { HSTRING::new() } else { HSTRING::from(long(id, input)) };
    let way = if input { eCapture } else { eRender };
    let raw: *mut core::ffi::c_void = unsafe { std::mem::transmute_copy(&id) };
    !pids.is_empty() && pids.iter().all(|pid| [eMultimedia, eConsole].iter().all(|role| unsafe { f.SetPersisted(*pid, way, *role, raw) }.is_ok()))
}
/// All programs as loud as each other, through whatever is in use.
pub fn reset() -> bool {
    unsafe {
        let Ok(e) = enumerator() else { return false };
        if let Ok(all) = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
            for d in (0..all.GetCount().unwrap_or(0)).filter_map(|i| all.Item(i).ok()) {
                for (_, v, _) in controls(&d).unwrap_or_default() {
                    let _ = v.SetMasterVolume(1.0, std::ptr::null());
                    let _ = v.SetMute(false, std::ptr::null());
                }
            }
        }
        router().is_ok_and(|f| f.ClearAll().is_ok())
    }
}

// ---- Trying them out

static WATCHING: AtomicU32 = AtomicU32::new(0);
/// How loud it is right now, what plays and what listens. A microphone only says so while somebody has it open, which is
/// what `open` does: headphones without a wire sound worse as long as theirs is in use.
pub fn watch(play: String, hear: String, open: bool, post: Post<[f32; 2]>) {
    let me = WATCHING.fetch_add(1, Relaxed) + 1;
    crate::util::thread("meters", move || {
        let meter = |id: &str| device(id).and_then(|d| unsafe { d.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None) }).ok();
        let meters = [meter(&play), meter(&hear)];
        let held = open.then(|| hold(&hear)).and_then(Result::ok);
        let mut last = [-1.0f32; 2];
        while WATCHING.load(Relaxed) == me {
            if let Some((_, c)) = &held {
                unsafe { while c.GetNextPacketSize().is_ok_and(|n| n > 0) && drop_packet(c).is_ok() {} }
            }
            let now = [0, 1].map(|i| {
                let v = meters[i].as_ref().and_then(|m| unsafe { m.GetPeakValue() }.ok()).unwrap_or(0.0);
                // Up at once, down gently, in steps nobody sees.
                (v.max(last[i] * 0.8) * 100.0).round() / 100.0
            });
            if now != last {
                last = now;
                post(now);
            }
            std::thread::sleep(Duration::from_millis(70));
        }
        if let Some((c, _)) = held {
            let _ = unsafe { c.Stop() };
        }
    });
}
pub fn stop_watching() {
    WATCHING.fetch_add(1, Relaxed);
}
unsafe fn drop_packet(c: &IAudioCaptureClient) -> Result<()> {
    unsafe {
        let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0, 0);
        c.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
        c.ReleaseBuffer(n)
    }
}
/// Opens the microphone. What it hears is thrown away.
fn hold(id: &str) -> Result<(IAudioClient, IAudioCaptureClient)> {
    unsafe {
        let c: IAudioClient = device(id)?.Activate(CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, f, None);
        CoTaskMemFree(Some(f as _));
        r?;
        let cap = c.GetService()?;
        c.Start()?;
        Ok((c, cap))
    }
}
/// A bell from each speaker, one after another. Takes as long as it lasts.
pub fn ring(id: &str) -> bool {
    let play = || -> Result<()> {
        unsafe {
            let c: IAudioClient = device(id)?.Activate(CLSCTX_ALL, None)?;
            let f = c.GetMixFormat()?;
            let (channels, rate, bits) = ((*f).nChannels as usize, (*f).nSamplesPerSec, (*f).wBitsPerSample);
            let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, f, None);
            CoTaskMemFree(Some(f as _));
            r?;
            if bits != 32 || channels == 0 {
                return Err(Error::empty());
            }
            let out: IAudioRenderClient = c.GetService()?;
            let room = c.GetBufferSize()?;
            c.Start()?;
            let each = (rate as f32 * EACH) as usize;
            let (mut at, all) = (0, each * channels);
            while at < all {
                let n = (room - c.GetCurrentPadding()?).min((all - at) as u32);
                let p = out.GetBuffer(n)? as *mut f32;
                for i in 0..n as usize {
                    let (who, t) = ((at + i) / each, ((at + i) % each) as f32 / rate as f32);
                    for k in 0..channels {
                        *p.add(i * channels + k) = if k == who { bell(t) } else { 0.0 };
                    }
                }
                out.ReleaseBuffer(n, 0)?;
                at += n as usize;
                std::thread::sleep(Duration::from_millis(40));
            }
            std::thread::sleep(Duration::from_millis(250));
            c.Stop()
        }
    };
    play().is_ok()
}
const EACH: f32 = 0.8;
fn bell(t: f32) -> f32 {
    let tone = |hz: f32, from: f32| if t < from { 0.0 } else { (std::f32::consts::TAU * hz * (t - from)).sin() * (-(t - from) * 7.0).exp() * ((t - from) * 200.0).min(1.0) };
    let end = ((EACH - t) * 40.0).clamp(0.0, 1.0);
    (tone(659.3, 0.0) + tone(987.8, 0.14)) * 0.16 * end
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_format_says_the_same_in_all_its_parts() {
        let w = wave(Quality { rate: 48000, bits: 24, room: 32 }, 2, 3, false);
        let (rate, block) = (w.Format.nAvgBytesPerSec, w.Format.nBlockAlign);
        assert_eq!((rate, block), (384_000, 8));
        assert_eq!(quality(&w), Quality { rate: 48000, bits: 24, room: 32 });
    }
    #[test]
    fn setups_have_as_many_speakers_as_they_say() {
        assert!(SETUPS.iter().all(|(n, mask)| *n as u32 == mask.count_ones()));
    }
    #[test]
    fn the_bell_is_never_too_loud_and_ends() {
        assert!((0..800).all(|i| bell(i as f32 / 1000.0).abs() < 0.35));
        assert!(bell(0.0).abs() < 0.001 && bell(EACH).abs() < 0.001);
    }
    #[test]
    #[ignore = "asks this computer"]
    fn look() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let g = gear();
        println!("{} pieces, usual {:?}, calls {:?}", g.all.len(), g.usual, g.calls);
        for p in g.all.iter().filter(|p| p.there != There::Unplugged) {
            let t = std::time::Instant::now();
            let d = detail(&p.id);
            println!("\n{} | {} in:{} form:{} {:?} {:?}\n{d:?}", p.name, p.of, p.input, p.form, p.there, t.elapsed());
        }
        println!("\n{:#?}", routes());
    }
}
