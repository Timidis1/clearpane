//! What each app has used of the network in the last thirty days. Windows writes that down by itself.
use crate::util::file_stem;
use std::collections::HashMap;
use windows::core::*;
use windows::Foundation::DateTime;
use windows::Networking::Connectivity::*;
use windows::Win32::Storage::FileSystem::QueryDosDeviceW;

pub const DAYS: i64 = 30;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Used {
    /// The program or the id of the app.
    pub app: String,
    pub down: u64,
    pub up: u64,
    /// Of both, over connections that cost by how much goes through.
    pub metered: u64,
}

/// Windows takes a second or two for every network the PC remembers, one after the other, and a laptop can know dozens.
/// So the ones in use come first, and `tell` gets what there is after each that adds something.
pub fn used(mut tell: impl FnMut(Vec<Used>)) -> Vec<Used> {
    let mut by: HashMap<String, Used> = HashMap::new();
    let to = crate::util::now();
    let at = |t: i64| DateTime { UniversalTime: (t + 11_644_473_600) * 10_000_000 };
    let drives = drives();
    let mut read = || -> Result<()> {
        let mut all: Vec<ConnectionProfile> = NetworkInformation::GetConnectionProfiles()?.into_iter().collect();
        all.sort_by_key(|p| p.GetNetworkConnectivityLevel().map_or(true, |l| l == NetworkConnectivityLevel::None));
        for p in all {
            let metered = p.GetConnectionCost().and_then(|c| c.NetworkCostType()).is_ok_and(|t| t == NetworkCostType::Fixed || t == NetworkCostType::Variable);
            let Ok(v) = p.GetAttributedNetworkUsageAsync(at(to - DAYS * 86400), at(to), NetworkUsageStates::default()).and_then(|o| o.join()) else { continue };
            let mut any = false;
            for u in v {
                any = true;
                let (id, down, up) = (u.AttributionId()?.to_string(), u.BytesReceived()?, u.BytesSent()?);
                let app = real(&id, &drives);
                // Every new version of a program is in a folder of its own.
                let key = if app.contains('\\') { file_stem(&app).to_lowercase() } else { app.to_lowercase() };
                let e = by.entry(key).or_default();
                if e.app.is_empty() || !std::path::Path::new(&e.app).is_file() {
                    e.app = app;
                }
                e.down += down;
                e.up += up;
                e.metered += if metered { down + up } else { 0 };
            }
            if any {
                tell(sorted(&by));
            }
        }
        Ok(())
    };
    let _ = read();
    sorted(&by)
}
fn sorted(by: &HashMap<String, Used>) -> Vec<Used> {
    let mut out: Vec<Used> = by.values().filter(|u| u.down + u.up > 0).cloned().collect();
    out.sort_by_key(|u| std::cmp::Reverse(u.down + u.up));
    out
}
/// `\device\harddiskvolume3` and the letter it has.
fn drives() -> Vec<(String, String)> {
    let of = |l: char| {
        let mut b = [0u16; 512];
        let n = unsafe { QueryDosDeviceW(&HSTRING::from(format!("{l}:")), Some(&mut b)) };
        (n > 0).then(|| (crate::util::text(&b).to_lowercase(), format!("{l}:")))
    };
    ('A'..='Z').filter_map(of).collect()
}
fn real(id: &str, drives: &[(String, String)]) -> String {
    let small = id.to_lowercase();
    let hit = drives.iter().find(|(d, _)| small.starts_with(d.as_str()) && small[d.len()..].starts_with('\\'));
    hit.map_or_else(|| id.to_string(), |(d, l)| format!("{l}{}", &small[d.len()..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_device_becomes_a_letter() {
        let d = [(r"\device\harddiskvolume1".to_string(), "D:".to_string()), (r"\device\harddiskvolume12".to_string(), "C:".to_string())];
        assert_eq!(real(r"\Device\HarddiskVolume12\a\b.exe", &d), r"C:\a\b.exe");
        assert_eq!(real("Some.App_8wekyb", &d), "Some.App_8wekyb");
    }
    #[test]
    #[ignore]
    fn look() {
        let t = std::time::Instant::now();
        let v = used(|v| println!("{} so far after {:?}", v.len(), t.elapsed()));
        println!("{} after {:?}", v.len(), t.elapsed());
        v.iter().take(12).for_each(|u| println!("{:>14} {:>14} {:>12} {}", u.down, u.up, u.metered, u.app.rsplit('\\').next().unwrap_or("")));
        v.iter().filter(|u| !u.app.contains('\\')).take(12).for_each(|u| println!("id {}", u.app));
    }
}
