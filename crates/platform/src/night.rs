//! The night light of Windows, by way of the record it keeps in the registry. Windows notices a new one at once.
use crate::util::{now, reg_bytes, reg_set_bytes};
use smooth_core::night;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

const PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate";

fn record() -> Option<Vec<u8>> {
    reg_bytes(HKEY_CURRENT_USER, PATH, "Data")
}
/// `None` when night light was never used, or is written down in a way we do not know.
pub fn get() -> Option<bool> {
    night::is_on(&record()?)
}
pub fn switch(on: bool) {
    // A schedule may have been first.
    if let Some(d) = record().filter(|d| night::is_on(d) == Some(!on)).and_then(|d| night::turned(&d, on, now() as u64, (now() as u64 + 11_644_473_600) * 10_000_000)) {
        let _ = reg_set_bytes(HKEY_CURRENT_USER, PATH, "Data", &d);
    }
}
