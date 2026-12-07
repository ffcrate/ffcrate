//! Windows system media transport for an existing FFCrate player.
use super::super::{
    Handle, PostMessageW,
    windows_com::{
        self as com, AGILE, Apartment, Com, Guid, HString, IUNKNOWN, NO_INTERFACE, Raw, Set, check,
        guid, slot,
    },
};
use std::{
    ptr::null_mut,
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender},
    },
};

pub(in super::super) const COMMAND: u32 = 0x8472;
const CONTROL: Guid = guid(0x99fa3ff4_1742_42a6_902e_087d41f965ec);
const CONTROL2: Guid = guid(0xea98d2f6_7f3c_4af2_a586_72889808efb1);
const INTEROP: Guid = guid(0xddb0472d_c911_4a1f_86d9_dc3d71a95f5a);
const ALBUM: Guid = guid(0x00368462_97d3_44b9_b00f_008afcefaf18);
const TIMELINE: Guid = guid(0x5125316a_c3a2_475b_8507_93534dc88f15);
const BUTTON: Guid = guid(0x0557e996_7b23_5bae_aa81_ea0d671143a4);
const SEEK: Guid = guid(0x44e34f15_bdc0_50a7_ace4_39e91fb753f1);

pub(super) enum Command {
    Play,
    Pause,
    Stop,
    Seek(f64),
    Skip(f64),
}

type SetInt = unsafe extern "system" fn(Raw, i32) -> i32;
type SetBool = unsafe extern "system" fn(Raw, bool) -> i32;
type SetTime = unsafe extern "system" fn(Raw, i64) -> i32;
type Add = unsafe extern "system" fn(Raw, Raw, *mut i64) -> i32;
type Remove = unsafe extern "system" fn(Raw, i64) -> i32;

pub(super) struct MediaSession {
    controls: Com,
    extended: Com,
    timeline: Com,
    buttons: Option<i64>,
    seek: Option<i64>,
    events: Receiver<Command>,
    _apartment: Apartment,
}

impl MediaSession {
    pub(super) fn new(
        owner: Handle,
        video: bool,
        title: &str,
        artist: &str,
        album: &str,
    ) -> com::Result<Self> {
        type ForWindow = unsafe extern "system" fn(Raw, Handle, *const Guid, *mut Raw) -> i32;
        let apartment = Apartment::new(false)?;
        let factory = Com::factory("Windows.Media.SystemMediaTransportControls", &INTEROP)?;
        let controls = Com::new(|out| unsafe {
            factory.slot::<ForWindow>(6)(factory.0, owner, &CONTROL, out)
        })?;
        let extended = controls.query(&CONTROL2)?;
        let timeline = Com::activate(
            "Windows.Media.SystemMediaTransportControlsTimelineProperties",
            &TIMELINE,
        )?;
        let (sender, events) = mpsc::sync_channel(32);
        let mut session = Self {
            controls,
            extended,
            timeline,
            buttons: None,
            seek: None,
            events,
            _apartment: apartment,
        };
        session.metadata(video, title, artist, album)?;
        session.buttons = Some(subscribe(
            &session.controls,
            32,
            owner,
            BUTTON,
            sender.clone(),
        )?);
        session.seek = Some(subscribe(&session.extended, 13, owner, SEEK, sender)?);
        for index in [13, 15, 17, 21, 23, 11] {
            check(unsafe { session.controls.slot::<SetBool>(index)(session.controls.0, true) })?;
        }
        Ok(session)
    }

    pub(super) fn metadata(
        &self,
        video: bool,
        title: &str,
        artist: &str,
        album: &str,
    ) -> com::Result<()> {
        let updater = unsafe { self.controls.get(8) }?;
        check(unsafe { updater.slot::<SetInt>(7)(updater.0, if video { 2 } else { 1 }) })?;
        if video {
            let properties = unsafe { updater.get(13) }?;
            put_text(&properties, 7, title)?;
            put_text(&properties, 9, artist)?;
        } else {
            let properties = unsafe { updater.get(12) }?;
            put_text(&properties, 7, title)?;
            put_text(&properties, 11, artist)?;
            put_text(&properties.query(&ALBUM)?, 7, album)?;
        }
        unsafe { updater.call(17) }
    }

    pub(super) fn publish(&self, state: i32, duration: f64, position: f64) {
        unsafe { self.controls.slot::<SetInt>(7)(self.controls.0, state) };
        if !duration.is_finite() || duration <= 0.0 {
            return;
        }
        let ticks = |seconds: f64| (seconds.max(0.0) * 10_000_000.0) as i64;
        for (index, value) in [
            (7, 0),
            (9, ticks(duration)),
            (11, 0),
            (13, ticks(duration)),
            (15, ticks(position.min(duration))),
        ] {
            unsafe { self.timeline.slot::<SetTime>(index)(self.timeline.0, value) };
        }
        unsafe { self.extended.slot::<Set>(12)(self.extended.0, self.timeline.0) };
    }

    pub(super) fn commands(&self) -> impl Iterator<Item = Command> + '_ {
        self.events.try_iter()
    }
}

impl Drop for MediaSession {
    fn drop(&mut self) {
        unsafe {
            if let Some(token) = self.buttons.take() {
                self.controls.slot::<Remove>(33)(self.controls.0, token);
            }
            if let Some(token) = self.seek.take() {
                self.extended.slot::<Remove>(14)(self.extended.0, token);
            }
            self.controls.slot::<SetInt>(7)(self.controls.0, 0);
            self.controls.slot::<SetBool>(11)(self.controls.0, false);
            if let Ok(updater) = self.controls.get(8) {
                let _ = updater.call(16);
                let _ = updater.call(17);
            }
        }
    }
}

fn put_text(object: &Com, index: usize, value: &str) -> com::Result<()> {
    let text = HString::new(value)?;
    check(unsafe { object.slot::<Set>(index)(object.0, text.0) })
}

fn subscribe(
    object: &Com,
    index: usize,
    window: Handle,
    iid: Guid,
    sender: SyncSender<Command>,
) -> com::Result<i64> {
    let handler = Arc::into_raw(Arc::new(Handler {
        vtable: &TABLE,
        window: window as usize,
        iid,
        sender,
    }));
    let mut token = 0;
    let status =
        unsafe { object.slot::<Add>(index)(object.0, handler.cast_mut().cast(), &mut token) };
    drop(unsafe { Arc::from_raw(handler) });
    check(status)?;
    Ok(token)
}

#[repr(C)]
struct Handler {
    vtable: &'static HandlerTable,
    window: usize,
    iid: Guid,
    sender: SyncSender<Command>,
}
#[repr(C)]
struct HandlerTable {
    query: unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> i32,
    add_ref: unsafe extern "system" fn(Raw) -> u32,
    release: unsafe extern "system" fn(Raw) -> u32,
    invoke: unsafe extern "system" fn(Raw, Raw, Raw) -> i32,
}
static TABLE: HandlerTable = HandlerTable {
    query,
    add_ref,
    release,
    invoke,
};

unsafe extern "system" fn query(raw: Raw, iid: *const Guid, out: *mut Raw) -> i32 {
    let handler = unsafe { &*raw.cast::<Handler>() };
    unsafe { *out = null_mut() };
    if ![handler.iid, IUNKNOWN, AGILE].contains(unsafe { &*iid }) {
        return NO_INTERFACE;
    }
    unsafe {
        add_ref(raw);
        *out = raw;
    }
    0
}
unsafe extern "system" fn add_ref(raw: Raw) -> u32 {
    unsafe { Arc::increment_strong_count(raw.cast::<Handler>()) };
    2
}
unsafe extern "system" fn release(raw: Raw) -> u32 {
    unsafe { Arc::decrement_strong_count(raw.cast::<Handler>()) };
    1
}
unsafe extern "system" fn invoke(raw: Raw, _: Raw, args: Raw) -> i32 {
    if args.is_null() {
        return 0;
    }
    let handler = unsafe { &*raw.cast::<Handler>() };
    let command = if handler.iid == SEEK {
        type GetTime = unsafe extern "system" fn(Raw, *mut i64) -> i32;
        let mut value = 0;
        let status = unsafe { slot::<GetTime>(args, 6)(args, &mut value) };
        if status < 0 {
            return status;
        }
        Command::Seek(value.max(0) as f64 / 10_000_000.0)
    } else {
        type GetButton = unsafe extern "system" fn(Raw, *mut i32) -> i32;
        let mut value = 0;
        let status = unsafe { slot::<GetButton>(args, 6)(args, &mut value) };
        if status < 0 {
            return status;
        }
        match value {
            0 => Command::Play,
            1 => Command::Pause,
            2 => Command::Stop,
            4 => Command::Skip(15.0),
            5 => Command::Skip(-15.0),
            _ => return 0,
        }
    };
    if handler.sender.try_send(command).is_ok() {
        unsafe { PostMessageW(handler.window as Handle, COMMAND, 0, 0) };
    }
    0
}
