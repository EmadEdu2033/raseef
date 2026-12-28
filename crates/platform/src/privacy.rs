//! Which programs are using the microphone or the camera right now.
//! Windows says so itself whenever it changes; in between this sleeps.
use crate::util::process_path;
use crate::Post;
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct InUse {
    /// Program paths or app ids.
    pub microphone: Vec<String>,
    pub camera: Vec<String>,
    /// Who stopped using the microphone or the camera (then it is true), and when, in UTC seconds.
    pub recent: Vec<(String, bool, i64)>,
}
/// For how many seconds that counts as recent.
pub const RECENT: i64 = 300;

impl InUse {
    /// What there is to say now that these are the ones using them.
    fn then(&self, microphone: Vec<String>, camera: Vec<String>, now: i64) -> InUse {
        let live = |p: &String, cam: bool| if cam { camera.contains(p) } else { microphone.contains(p) };
        let ended = self.microphone.iter().map(|p| (p, false)).chain(self.camera.iter().map(|p| (p, true))).map(|(p, cam)| (p.clone(), cam, now));
        let mut recent: Vec<_> = ended.collect();
        for r in &self.recent {
            if r.2 > now - RECENT && !recent.iter().any(|n| n.0 == r.0 && n.1 == r.1) {
                recent.push(r.clone());
            }
        }
        recent.retain(|r| !live(&r.0, r.1));
        InUse { microphone, camera, recent }
    }
}

enum Event {
    Sound,
    Camera(Vec<u32>),
}

#[implement(IAudioSessionNotification, IAudioSessionEvents, IMMNotificationClient, IMFSensorActivitiesReportCallback)]
struct Listener(Sender<Event>);
impl Listener_Impl {
    fn sound(&self) -> Result<()> {
        let _ = self.0.send(Event::Sound);
        Ok(())
    }
}
impl IAudioSessionNotification_Impl for Listener_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        self.sound()
    }
}
impl IAudioSessionEvents_Impl for Listener_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        self.sound()
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.sound()
    }
}
impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.sound()
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
impl IMFSensorActivitiesReportCallback_Impl for Listener_Impl {
    fn OnActivitiesReport(&self, all: Ref<IMFSensorActivitiesReport>) -> Result<()> {
        let mut pids = vec![];
        unsafe {
            let all = all.ok()?;
            for i in 0..all.GetCount()? {
                let camera = all.GetActivityReport(i)?;
                for k in 0..camera.GetProcessCount()? {
                    let p = camera.GetProcessActivity(k)?;
                    if p.GetStreamingState()?.as_bool() {
                        pids.push(p.GetProcessId()?);
                    }
                }
            }
        }
        let _ = self.0.send(Event::Camera(pids));
        Ok(())
    }
}

/// One microphone, listened to for programs that open it, not for sound.
struct Ear {
    manager: IAudioSessionManager2,
    sessions: Vec<IAudioSessionControl2>,
    on: Listeners,
}
#[derive(Clone)]
struct Listeners {
    created: IAudioSessionNotification,
    changed: IAudioSessionEvents,
}
impl Ear {
    fn new(d: &IMMDevice, on: &Listeners) -> Result<Ear> {
        unsafe {
            let manager: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
            manager.RegisterSessionNotification(&on.created)?;
            let mut ear = Ear { manager, sessions: vec![], on: on.clone() };
            // Asking for the list is also what makes it tell about new ones.
            let l = ear.manager.GetSessionEnumerator()?;
            for i in 0..l.GetCount()? {
                let c: IAudioSessionControl2 = l.GetSession(i)?.cast()?;
                if c.RegisterAudioSessionNotification(&ear.on.changed).is_ok() {
                    ear.sessions.push(c);
                }
            }
            Ok(ear)
        }
    }
    fn pids(&self) -> impl Iterator<Item = u32> + '_ {
        self.sessions.iter().filter(|c| unsafe { c.GetState() }.is_ok_and(|s| s == AudioSessionStateActive)).filter_map(|c| unsafe { c.GetProcessId() }.ok())
    }
}
impl Drop for Ear {
    fn drop(&mut self) {
        unsafe {
            for c in &self.sessions {
                let _ = c.UnregisterAudioSessionNotification(&self.on.changed);
            }
            let _ = self.manager.UnregisterSessionNotification(&self.on.created);
        }
    }
}
fn ears(e: &IMMDeviceEnumerator, on: &Listeners) -> Result<Vec<Ear>> {
    unsafe {
        let c = e.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        Ok((0..c.GetCount()?).filter_map(|i| Ear::new(&c.Item(i).ok()?, on).ok()).collect())
    }
}

fn parent(pid: u32) -> Option<u32> {
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more && e.th32ProcessID != pid {
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
        more.then_some(e.th32ParentProcessID)
    }
}
/// The program behind a process.
fn who(mut pid: u32) -> Option<String> {
    let mut path = process_path(pid)?;
    // A page inside a program is opened by a helper; the program is further up.
    while path.to_lowercase().ends_with("\\msedgewebview2.exe") {
        let Some((up, p)) = parent(pid).and_then(|up| Some((up, process_path(up)?))) else { break };
        (pid, path) = (up, p);
    }
    // Windows' own parts are not worth an alert.
    if path.to_lowercase().contains("\\windows\\system32\\") {
        return None;
    }
    Some(crate::wins::process_aumid(pid).unwrap_or(path))
}
fn names(pids: impl Iterator<Item = u32>) -> Vec<String> {
    let mut out: Vec<String> = pids.filter_map(who).collect();
    out.sort();
    out.dedup();
    out
}

/// Reports now and on every change; sleeps in between.
pub fn watch(post: Post<InUse>) {
    crate::util::thread("privacy", move || unsafe {
        let (tx, rx) = channel();
        let Ok(e) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return };
        let on = Listeners { created: Listener(tx.clone()).into(), changed: Listener(tx.clone()).into() };
        let on_device: IMMNotificationClient = Listener(tx.clone()).into();
        let _ = e.RegisterEndpointNotificationCallback(&on_device);
        let on_camera: IMFSensorActivitiesReportCallback = Listener(tx.clone()).into();
        // Without this there is no word about cameras.
        let _ = MFStartup(MF_VERSION, MFSTARTUP_LITE);
        let monitor = MFCreateSensorActivityMonitor(&on_camera).and_then(|m| m.Start().map(|_| m));
        let mut last = InUse::default();
        let mut camera = vec![];
        let mut open = ears(&e, &on).unwrap_or_default();
        loop {
            let now = last.then(names(open.iter().flat_map(|m| m.pids())), camera.clone(), crate::util::now());
            if now != last {
                last = now.clone();
                post(now);
            }
            let Ok(mut next) = rx.recv() else { break };
            // They come in twos and threes.
            std::thread::sleep(Duration::from_millis(60));
            let mut sound = false;
            loop {
                match next {
                    Event::Sound => sound = true,
                    Event::Camera(pids) => camera = names(pids.into_iter()),
                }
                match rx.try_recv() {
                    Ok(n) => next = n,
                    Err(_) => break,
                }
            }
            if sound {
                open = ears(&e, &on).unwrap_or_default();
            }
        }
        drop(monitor);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_stops_is_recent_for_a_while() {
        let v = |s: &str| vec![s.to_string()];
        let on = InUse::default().then(v("Zoom"), v("Zoom"), 1000);
        assert_eq!((on.microphone.len(), on.camera.len(), on.recent.len()), (1, 1, 0));
        let off = on.then(v("Zoom"), vec![], 1010);
        assert_eq!(off.recent, vec![("Zoom".to_string(), true, 1010)]);
        assert!(off.then(v("Zoom"), v("Zoom"), 1020).recent.is_empty(), "in use again");
        assert!(off.then(v("Zoom"), vec![], 1010 + RECENT).recent.is_empty(), "long ago");
    }
}
