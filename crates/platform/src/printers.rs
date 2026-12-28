//! The printers of this computer.
use windows::core::*;
use windows::Win32::Graphics::Printing::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Printer {
    pub name: String,
    /// Used unless a program is told otherwise.
    pub usual: bool,
    pub jobs: u32,
}
/// Only what this computer knows of; none is asked over the network.
pub fn printers() -> Vec<Printer> {
    unsafe {
        let mut b = [0u16; 512];
        let mut n = b.len() as u32;
        let usual = if GetDefaultPrinterW(Some(PWSTR(b.as_mut_ptr())), &mut n).as_bool() { String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1).min(b.len())]) } else { String::new() };
        let which = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let (mut need, mut count) = (0, 0);
        let _ = EnumPrintersW(which, None, 2, None, &mut need, &mut count);
        if need == 0 {
            return vec![];
        }
        // Whole numbers of eight bytes, for what is in there wants to stand at such places.
        let mut buf = vec![0u64; (need as usize).div_ceil(8)];
        let bytes = std::slice::from_raw_parts_mut(buf.as_mut_ptr() as *mut u8, buf.len() * 8);
        if EnumPrintersW(which, None, 2, Some(bytes), &mut need, &mut count).is_err() {
            return vec![];
        }
        let all = std::slice::from_raw_parts(buf.as_ptr() as *const PRINTER_INFO_2W, count as usize);
        let mut v: Vec<Printer> = all
            .iter()
            .filter_map(|p| {
                let name = p.pPrinterName.to_string().ok().filter(|n| !n.is_empty())?;
                Some(Printer { usual: name == usual, name, jobs: p.cJobs })
            })
            .collect();
        v.sort_by_key(|p| p.name.to_lowercase());
        v
    }
}
pub fn set_usual(name: &str) -> bool {
    unsafe { SetDefaultPrinterW(&HSTRING::from(name)) }.as_bool()
}
/// The list of what it still has to print, by Windows.
pub fn queue(name: &str) -> bool {
    // A name cannot end the quotes: Windows takes none with them in it.
    !name.contains('"') && crate::util::run("rundll32.exe", &format!("printui.dll,PrintUIEntry /o /n \"{name}\""), false)
}
pub fn add() -> bool {
    crate::util::run("rundll32.exe", "printui.dll,PrintUIEntry /il", false)
}

#[cfg(test)]
mod tests {
    use super::*;
    // Only reads: this is somebody's computer.
    #[test]
    fn at_most_one_is_the_usual_one() {
        let v = printers();
        assert!(v.iter().filter(|p| p.usual).count() <= 1 && v.iter().all(|p| !p.name.is_empty()), "{v:?}");
    }
}
