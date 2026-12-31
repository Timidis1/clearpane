//! The cameras of this computer, also those that are switched off.
use crate::util::text;
use windows::core::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::DEVPROPKEY;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Camera {
    /// What Windows calls it.
    pub id: String,
    pub name: String,
    pub on: bool,
}
/// The kinds of devices that take pictures: cameras, and older ones along with scanners.
const KINDS: [&str; 2] = ["{ca3e7ab9-b4c3-4ae6-8251-579ef933890f}", "{6bdd1fc6-810f-11d0-bec7-08002be2092f}"];

pub fn cameras() -> Vec<Camera> {
    KINDS.iter().flat_map(|k| ids(k)).filter_map(|id| look(&id)).collect()
}
fn ids(kind: &str) -> Vec<String> {
    unsafe {
        let (k, how) = (HSTRING::from(kind), CM_GETIDLIST_FILTER_CLASS | CM_GETIDLIST_FILTER_PRESENT);
        let mut n = 0;
        if CM_Get_Device_ID_List_SizeW(&mut n, &k, how) != CR_SUCCESS {
            return vec![];
        }
        let mut b = vec![0u16; n as usize];
        if CM_Get_Device_ID_ListW(&k, &mut b, how) != CR_SUCCESS {
            return vec![];
        }
        b.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}
fn look(id: &str) -> Option<Camera> {
    unsafe {
        let mut d = 0;
        (CM_Locate_DevNodeW(&mut d, &HSTRING::from(id), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS).then_some(())?;
        let (mut status, mut problem) = (CM_DEVNODE_STATUS_FLAGS(0), CM_PROB(0));
        (CM_Get_DevNode_Status(&mut status, &mut problem, d, 0) == CR_SUCCESS).then_some(())?;
        let name = property(d, &DEVPKEY_Device_FriendlyName).or_else(|| property(d, &DEVPKEY_Device_DeviceDesc))?;
        Some(Camera { id: id.into(), name, on: problem != CM_PROB_DISABLED })
    }
}
fn property(d: u32, key: &DEVPROPKEY) -> Option<String> {
    unsafe {
        let mut b = [0u16; 256];
        let (mut kind, mut n) = (DEVPROPTYPE(0), size_of_val(&b) as u32);
        let r = CM_Get_DevNode_PropertyW(d, key, &mut kind, Some(b.as_mut_ptr() as _), &mut n, 0);
        (r == CR_SUCCESS).then(|| text(&b)).filter(|s| !s.is_empty())
    }
}

#[cfg(test)]
mod tests {
    // Only reads: this is somebody's computer.
    #[test]
    fn each_has_a_name() {
        let v = super::cameras();
        println!("{v:?}");
        assert!(v.iter().all(|c| !c.name.is_empty() && !c.id.contains(' ')));
    }
}
