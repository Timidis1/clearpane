//! Finding Bluetooth devices nearby, joining them to this computer, and letting go of them.
use crate::Post;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::Duration;
use windows::core::*;
use windows::Devices::Enumeration::*;
use windows::Foundation::TypedEventHandler;

#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// Its id and its name.
    Found(String, String),
    /// Nobody is looking any more.
    Over,
    /// The same number has to be on the device: say yes with `answer`.
    Same(String),
    /// To be typed on the device.
    Type(String),
    /// The name, and whether it is joined now.
    Joined(String, bool),
}
/// Classic Bluetooth and Low Energy.
const NEARBY: &HSTRING = h!("(System.Devices.Aep.ProtocolId:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" OR System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\") AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#False AND System.Devices.Aep.CanPair:=System.StructuredQueryType.Boolean#True");
/// Whoever started looking last is the only one who still does.
static TURN: AtomicU32 = AtomicU32::new(0);
static ASKED: Mutex<Option<Sender<bool>>> = Mutex::new(None);

pub fn stop() {
    TURN.fetch_add(1, Ordering::SeqCst);
}
/// Looks for half a minute, or until somebody says stop. Waits for it, so not for the thread of an interface.
pub fn look(post: Post<Heard>) {
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    let search = || -> Result<()> {
        let none: windows_collections::IIterable<HSTRING> = Vec::<HSTRING>::new().into();
        let w = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(NEARBY, &none, DeviceInformationKind::AssociationEndpoint)?;
        let tell = post.clone();
        w.Added(&TypedEventHandler::new(move |_, d: Ref<DeviceInformation>| {
            let d = d.ok()?;
            let name = d.Name()?.to_string();
            // Many send only a number that says nothing to anybody.
            if !name.trim().is_empty() && TURN.load(Ordering::SeqCst) == turn {
                tell(Heard::Found(d.Id()?.to_string(), name));
            }
            Ok(())
        }))?;
        // Without these two it does not find anything.
        w.Updated(&TypedEventHandler::new(|_, _| Ok(())))?;
        w.Removed(&TypedEventHandler::new(|_, _| Ok(())))?;
        w.Start()?;
        for _ in 0..120 {
            std::thread::sleep(Duration::from_millis(250));
            if TURN.load(Ordering::SeqCst) != turn {
                break;
            }
        }
        w.Stop()
    };
    let _ = search();
    if TURN.load(Ordering::SeqCst) == turn {
        post(Heard::Over);
    }
}
/// What the user says to the number that was shown.
pub fn answer(yes: bool) {
    if let Some(a) = ASKED.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = a.send(yes);
    }
}
pub fn join(id: &str, name: String, post: Post<Heard>) {
    let tell = post.clone();
    let work = || -> Result<bool> {
        let d = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id))?.join()?;
        let p = d.Pairing()?.Custom()?;
        let token = p.PairingRequested(&TypedEventHandler::new(move |_, a: Ref<DevicePairingRequestedEventArgs>| {
            let a = a.ok()?;
            match a.PairingKind()? {
                DevicePairingKinds::ConfirmOnly => a.Accept(),
                DevicePairingKinds::DisplayPin => {
                    tell(Heard::Type(a.Pin()?.to_string()));
                    a.Accept()
                }
                DevicePairingKinds::ConfirmPinMatch => {
                    let wait = a.GetDeferral()?;
                    let (tx, rx) = channel();
                    *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
                    tell(Heard::Same(a.Pin()?.to_string()));
                    if rx.recv_timeout(Duration::from_secs(30)).unwrap_or(false) {
                        a.Accept()?;
                    }
                    wait.Complete()
                }
                _ => Ok(()),
            }
        }))?;
        let kinds = DevicePairingKinds::ConfirmOnly | DevicePairingKinds::DisplayPin | DevicePairingKinds::ConfirmPinMatch;
        let r = p.PairAsync(kinds)?.join()?;
        let _ = p.RemovePairingRequested(token);
        Ok(matches!(r.Status()?, DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired))
    };
    let done = work().unwrap_or(false);
    answer(false);
    post(Heard::Joined(name, done));
}
pub fn part(ids: &[String]) -> bool {
    let one = |id: &String| -> Result<bool> {
        let r = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id))?.join()?.Pairing()?.UnpairAsync()?.join()?;
        Ok(matches!(r.Status()?, DeviceUnpairingResultStatus::Unpaired | DeviceUnpairingResultStatus::AlreadyUnpaired))
    };
    !ids.is_empty() && ids.iter().all(|i| one(i).unwrap_or(false))
}
