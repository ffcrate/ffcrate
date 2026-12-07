use std::{
    ffi::c_void,
    fs,
    path::PathBuf,
    ptr::null_mut,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    DeepLinks,
    notifications::{
        Activation, Capabilities, Capability, Delivery, Entry, ErrorKind, Notification,
        NotificationEvent, NotificationState, Operation, Permission, wire,
    },
};

type Raw = *mut c_void;
type Result<T> = std::result::Result<T, Failure>;

pub(super) struct Failure {
    pub(super) kind: ErrorKind,
    pub(super) detail: String,
}

impl Failure {
    fn new(kind: ErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        Self::new(ErrorKind::Platform, error.to_string())
    }
}

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

impl Guid {
    const fn new(value: u128) -> Self {
        Self {
            data1: (value >> 96) as u32,
            data2: (value >> 80) as u16,
            data3: (value >> 64) as u16,
            data4: (value as u64).to_be_bytes(),
        }
    }
}

const MANAGER: &str = "Windows.UI.Notifications.ToastNotificationManager";
const MANAGER_IID: Guid = Guid::new(0x50ac103f_d235_4598_bbef_98fe4d1a3ad4);
const MANAGER_HISTORY: Guid = Guid::new(0x7ab93c52_0e48_4750_ba9d_1a4113981847);
const HISTORY_LIST: Guid = Guid::new(0x3bc3d253_2f31_4092_9129_8ad5abf067da);
const TOAST_TAG: Guid = Guid::new(0x9dfb9fd1_143a_490e_90bf_b9fba7132de7);
const SCHEDULED_TAG: Guid = Guid::new(0xa66ea09c_31b4_43b0_b5dd_7a40e85363b1);
const XML_IO: Guid = Guid::new(0x6cd0e74e_ee65_4489_9ebf_ca43e87ba637);
const TOAST_FACTORY: Guid = Guid::new(0x04124b20_82c6_4229_b109_fd9ed4662b53);
const SCHEDULED_FACTORY: Guid = Guid::new(0xe7bed191_0bb9_4189_8394_31761b476fd7);
const GROUP: &str = "ffcrate";

#[link(name = "runtimeobject")]
unsafe extern "system" {
    fn RoInitialize(kind: u32) -> i32;
    fn RoUninitialize();
    fn RoActivateInstance(class: Raw, out: *mut Raw) -> i32;
    fn RoGetActivationFactory(class: Raw, iid: *const Guid, out: *mut Raw) -> i32;
    fn WindowsCreateString(value: *const u16, length: u32, out: *mut Raw) -> i32;
    fn WindowsDeleteString(value: Raw) -> i32;
    fn WindowsGetStringRawBuffer(value: Raw, length: *mut u32) -> *const u16;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentApplicationUserModelId(length: *mut u32, out: *mut u16) -> i32;
}

#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptGenRandom(algorithm: Raw, bytes: *mut u8, size: u32, flags: u32) -> i32;
}

fn check(code: i32, action: &str) -> Result<()> {
    if code >= 0 {
        Ok(())
    } else {
        let kind = if code == 0x8007_0005_u32 as i32 {
            ErrorKind::PermissionDenied
        } else {
            ErrorKind::Platform
        };
        Err(Failure::new(
            kind,
            format!("{action} failed (0x{:08x})", code as u32),
        ))
    }
}

struct Apartment(bool);
impl Apartment {
    fn start() -> Result<Self> {
        let code = unsafe { RoInitialize(1) };
        if code == 0x8001_0106_u32 as i32 {
            return Ok(Self(false));
        }
        check(code, "Windows Runtime initialization")?;
        Ok(Self(true))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { RoUninitialize() };
        }
    }
}

struct HString(Raw);
impl HString {
    fn new(value: &str) -> Result<Self> {
        let utf16: Vec<_> = value.encode_utf16().collect();
        let mut raw = null_mut();
        check(
            unsafe { WindowsCreateString(utf16.as_ptr(), utf16.len() as u32, &mut raw) },
            "Creating notification text",
        )?;
        Ok(Self(raw))
    }

    fn as_string(&self) -> String {
        let mut length = 0;
        let value = unsafe { WindowsGetStringRawBuffer(self.0, &mut length) };
        if length == 0 || value.is_null() {
            return String::new();
        }
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(value, length as usize) })
    }
}
impl Drop for HString {
    fn drop(&mut self) {
        unsafe { WindowsDeleteString(self.0) };
    }
}

struct Com(Raw);

macro_rules! method {
    ($object:expr, $slot:expr, $signature:ty $(, $argument:expr)*) => {{
        // Slot and signature refer to the object's documented WinRT interface.
        let object = $object.0;
        let call: $signature = unsafe { std::mem::transmute(Com::slot(object, $slot)) };
        unsafe { call(object $(, $argument)*) }
    }};
}

impl Com {
    fn output(action: &str, call: impl FnOnce(*mut Raw) -> i32) -> Result<Self> {
        let mut raw = null_mut();
        check(call(&mut raw), action)?;
        if raw.is_null() {
            return Err(Failure::new(ErrorKind::Platform, action));
        }
        Ok(Self(raw))
    }

    unsafe fn slot(object: Raw, index: usize) -> Raw {
        unsafe { *(*(object as *const *const Raw)).add(index) }
    }

    fn factory(class: &str, iid: &Guid) -> Result<Self> {
        let class = HString::new(class)?;
        Self::output("Opening the notification service", |out| unsafe {
            RoGetActivationFactory(class.0, iid, out)
        })
    }

    fn interface(&self, iid: &Guid) -> Result<Self> {
        Self::output("Opening a notification interface", |out| {
            method!(
                self,
                0,
                unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> i32,
                iid,
                out
            )
        })
    }

    fn out(&self, slot: usize) -> Result<Self> {
        Self::output("Reading the notification service", |out| {
            method!(
                self,
                slot,
                unsafe extern "system" fn(Raw, *mut Raw) -> i32,
                out
            )
        })
    }

    fn out_with(&self, slot: usize, arg: Raw) -> Result<Self> {
        Self::output("Reading the notification service", |out| {
            method!(
                self,
                slot,
                unsafe extern "system" fn(Raw, Raw, *mut Raw) -> i32,
                arg,
                out
            )
        })
    }

    fn put(&self, slot: usize, arg: Raw) -> Result<()> {
        check(
            method!(self, slot, unsafe extern "system" fn(Raw, Raw) -> i32, arg),
            "Updating a Windows notification",
        )
    }

    fn number(&self, slot: usize) -> Result<u32> {
        let mut value = 0;
        check(
            method!(
                self,
                slot,
                unsafe extern "system" fn(Raw, *mut u32) -> i32,
                &mut value
            ),
            "Reading Windows notification status",
        )?;
        Ok(value)
    }

    fn text(&self, slot: usize) -> Result<String> {
        let mut value = HString(null_mut());
        check(
            method!(
                self,
                slot,
                unsafe extern "system" fn(Raw, *mut Raw) -> i32,
                &mut value.0
            ),
            "Reading notification text",
        )?;
        Ok(value.as_string())
    }

    fn elements(&self) -> Result<Vec<Self>> {
        let size = self.number(7)?;
        (0..size)
            .map(|index| {
                Self::output("Reading a notification record", |out| {
                    method!(
                        self,
                        6,
                        unsafe extern "system" fn(Raw, u32, *mut Raw) -> i32,
                        index,
                        out
                    )
                })
            })
            .collect()
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        method!(self, 2, unsafe extern "system" fn(Raw) -> u32);
    }
}

struct Identity {
    id: String,
    packaged: bool,
}

fn valid_identity(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-!".contains(&byte))
}

fn identity(configured: Option<&str>) -> Option<Identity> {
    let mut length = 0;
    const INSUFFICIENT_BUFFER: i32 = 122;
    if unsafe { GetCurrentApplicationUserModelId(&mut length, null_mut()) } == INSUFFICIENT_BUFFER
        && (2..=128).contains(&length)
    {
        let mut text = vec![0; length as usize];
        if unsafe { GetCurrentApplicationUserModelId(&mut length, text.as_mut_ptr()) } == 0 {
            return Some(Identity {
                id: String::from_utf16_lossy(&text[..length as usize - 1]),
                packaged: true,
            });
        }
    }
    let id = configured.filter(|id| valid_identity(id))?;
    Some(Identity {
        id: id.into(),
        packaged: false,
    })
}

fn xml_escape(value: &str) -> String {
    let mut escaped = String::new();
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\n' | '\r' | '\t' => escaped.push(character),
            character
                if !character.is_control() && !matches!(character, '\u{fffe}' | '\u{ffff}') =>
            {
                escaped.push(character)
            }
            _ => {}
        }
    }
    escaped
}

fn document(notice: &Notification, launch: Option<&str>, actions: &[String]) -> Result<Com> {
    let activation = launch.map_or_else(String::new, |url| {
        format!(r#" activationType="protocol" launch="{}""#, xml_escape(url))
    });
    let mut xml = format!(
        r#"<toast{activation}><visual><binding template="ToastGeneric"><text>{}</text>"#,
        xml_escape(&notice.title)
    );
    if !notice.body.is_empty() {
        xml.push_str(&format!("<text>{}</text>", xml_escape(&notice.body)));
    }
    xml.push_str("</binding></visual>");
    if notice.silent {
        xml.push_str(r#"<audio silent="true"/>"#);
    }
    if !actions.is_empty() {
        xml.push_str("<actions>");
        for (action, url) in notice.actions.iter().zip(actions) {
            xml.push_str(&format!(
                r#"<action content="{}" activationType="protocol" arguments="{}"/>"#,
                xml_escape(&action.label),
                xml_escape(url)
            ));
        }
        xml.push_str("</actions>");
    }
    xml.push_str("</toast>");
    let class = HString::new("Windows.Data.Xml.Dom.XmlDocument")?;
    let document = Com::output("Creating notification content", |out| unsafe {
        RoActivateInstance(class.0, out)
    })?;
    let contents = HString::new(&xml)?;
    document.interface(&XML_IO)?.put(6, contents.0)?;
    Ok(document)
}

struct Ledger(PathBuf);

impl Ledger {
    fn new(identity: &Identity) -> Result<Self> {
        let base = std::env::var_os("LOCALAPPDATA").ok_or_else(|| {
            Failure::new(ErrorKind::MissingIdentity, "LOCALAPPDATA is not available")
        })?;
        Ok(Self(
            PathBuf::from(base)
                .join("FFCrate")
                .join("Notifications")
                .join(wire::hex(&identity.id)),
        ))
    }

    fn record(&self, id: &str) -> PathBuf {
        self.0.join(format!("{}.record", wire::hex(id)))
    }

    fn claim(&self, token: &str) -> PathBuf {
        self.0.join(format!("{token}.claim"))
    }

    fn title(&self, id: &str) -> String {
        fs::read_to_string(self.record(id))
            .ok()
            .and_then(|value| value.split_once('\n').map(|(_, title)| title.to_owned()))
            .unwrap_or_default()
    }

    fn remove(&self, id: &str) {
        if let Ok(record) = fs::read_to_string(self.record(id))
            && let Some((token, _)) = record.split_once('\n')
            && token_valid(token)
        {
            let _ = fs::remove_file(self.claim(token));
        }
        let _ = fs::remove_file(self.record(id));
    }

    fn save(&self, token: &str, notice: &Notification) -> Result<()> {
        fs::create_dir_all(&self.0)?;
        let filename = self.record(&notice.id);
        let old = fs::read_to_string(&filename).ok();
        let candidate = self.0.join(format!("{token}.temp"));
        fs::write(&candidate, format!("{token}\n{}", notice.title))?;
        if let Err(error) = fs::rename(&candidate, &filename) {
            let _ = fs::remove_file(candidate);
            return Err(error.into());
        }
        if let Some(record) = old
            && let Some((old_token, _)) = record.split_once('\n')
            && token_valid(old_token)
        {
            let _ = fs::remove_file(self.claim(old_token));
        }
        Ok(())
    }

    fn retain(&self, current: &[Entry]) {
        let Ok(files) = fs::read_dir(&self.0) else {
            return;
        };
        for file in files.flatten() {
            let path = file.path();
            let id = path
                .extension()
                .filter(|ext| *ext == "record")
                .and_then(|_| path.file_stem())
                .and_then(|name| name.to_str())
                .and_then(wire::unhex);
            if let Some(id) = id
                && !current.iter().any(|entry| entry.id == id)
            {
                self.remove(&id);
            }
        }
    }
}

fn token_valid(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn token() -> Result<String> {
    let mut bytes = [0; 16];
    check(
        unsafe { BCryptGenRandom(null_mut(), bytes.as_mut_ptr(), bytes.len() as u32, 2) },
        "Creating a notification activation token",
    )?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn callback_url(links: &DeepLinks, token: &str, action: &str) -> Option<String> {
    links
        .url(&format!("/_ff_notice/{token}/{action}"))
        .map(|link| link.as_str().to_owned())
}

pub(super) fn decode_activation(
    url: &str,
    links: &DeepLinks,
    configured: Option<&str>,
) -> Option<Option<Activation>> {
    let parsed = links.parse(url)?;
    let path = parsed.path().strip_prefix("/_ff_notice/")?;
    Some((|| {
        let (token, action) = path.split_once('/')?;
        if !token_valid(token) {
            return None;
        }
        let ledger = Ledger::new(&identity(configured)?).ok()?;
        let claim = ledger.claim(token);
        let packet = fs::read_to_string(&claim).ok()?;
        let Operation::Post(notice) = wire::decode_operation(&packet)? else {
            return None;
        };
        let record = fs::read_to_string(ledger.record(&notice.id)).ok()?;
        if record.split_once('\n')?.0 != token
            || (action != "default" && !notice.actions.iter().any(|button| button.id == action))
        {
            return None;
        }
        fs::remove_file(claim).ok()?;
        Some(Activation {
            id: notice.id,
            action: (action != "default").then(|| action.into()),
            route: notice.route,
            payload: notice.payload,
        })
    })())
}

struct System {
    notifier: Com,
    aumid: HString,
    packaged: bool,
    ledger: Ledger,
}

impl System {
    fn new(identity: &Identity) -> Result<Self> {
        let manager = Com::factory(MANAGER, &MANAGER_IID)?;
        let aumid = HString::new(&identity.id)?;
        let notifier = if identity.packaged {
            manager.out(6)?
        } else {
            manager.out_with(7, aumid.0)?
        };
        Ok(Self {
            notifier,
            aumid,
            packaged: identity.packaged,
            ledger: Ledger::new(identity)?,
        })
    }

    fn allowed(&self) -> Result<bool> {
        Ok(self.notifier.number(8)? == 0)
    }

    fn history(&self) -> Result<Com> {
        Com::factory(MANAGER, &MANAGER_HISTORY)?.out(6)
    }

    fn scheduled(&self) -> Result<Vec<(String, Com)>> {
        if !self.packaged {
            return Ok(Vec::new());
        }
        Self::owned(self.notifier.out(11)?, &SCHEDULED_TAG)
    }

    fn delivered(&self) -> Result<Vec<(String, Com)>> {
        let history = self.history()?.interface(&HISTORY_LIST)?;
        let list = if self.packaged {
            history.out(6)?
        } else {
            history.out_with(7, self.aumid.0)?
        };
        Self::owned(list, &TOAST_TAG)
    }

    fn owned(list: Com, interface: &Guid) -> Result<Vec<(String, Com)>> {
        let mut owned = Vec::new();
        for item in list.elements()? {
            let tagged = item.interface(interface)?;
            let id = tagged.text(7)?;
            if tagged.text(9)? == GROUP && !id.is_empty() {
                owned.push((id, item));
            }
        }
        Ok(owned)
    }

    fn remove_delivered(&self, id: &str) -> Result<()> {
        let picker = self.history()?;
        let id = HString::new(id)?;
        let group = HString::new(GROUP)?;
        let status = if self.packaged {
            method!(
                picker,
                9,
                unsafe extern "system" fn(Raw, Raw, Raw) -> i32,
                id.0,
                group.0
            )
        } else {
            method!(
                picker,
                8,
                unsafe extern "system" fn(Raw, Raw, Raw, Raw) -> i32,
                id.0,
                group.0,
                self.aumid.0
            )
        };
        check(status, "Removing a delivered notification")
    }

    fn remove_all_delivered(&self) -> Result<()> {
        let history = self.history()?;
        let group = HString::new(GROUP)?;
        if self.packaged {
            return history.put(6, group.0);
        }
        check(
            method!(
                history,
                7,
                unsafe extern "system" fn(Raw, Raw, Raw) -> i32,
                group.0,
                self.aumid.0
            ),
            "Clearing delivered notifications",
        )
    }

    fn remove_pending(&self, id: Option<&str>) -> Result<()> {
        for (entry, notice) in self.scheduled()? {
            if id.is_none_or(|id| id == entry) {
                self.notifier.put(10, notice.0)?;
            }
        }
        Ok(())
    }

    fn list(&self) -> Result<Vec<Entry>> {
        let mut entries = Vec::new();
        for (records, state) in [
            (self.scheduled()?, NotificationState::Pending),
            (self.delivered()?, NotificationState::Delivered),
        ] {
            entries.extend(records.into_iter().map(|(id, _)| Entry {
                title: self.ledger.title(&id),
                id,
                state,
            }));
        }
        Ok(entries)
    }

    fn tag(item: &Com, interface: &Guid, id: &str) -> Result<()> {
        let tagged = item.interface(interface)?;
        let id = HString::new(id)?;
        let group = HString::new(GROUP)?;
        tagged.put(6, id.0)?;
        tagged.put(8, group.0)
    }

    fn post(&self, notice: Notification, links: Option<&DeepLinks>) -> Result<NotificationEvent> {
        if !self.allowed()? {
            return Err(Failure::new(
                ErrorKind::PermissionDenied,
                "Enable notifications for this app in Windows settings",
            ));
        }
        if !notice.actions.is_empty() && links.is_none() {
            return Err(Failure::new(
                ErrorKind::Unsupported,
                "Register a Windows deep-link protocol to receive notification actions",
            ));
        }
        let date = match notice.delivery {
            Delivery::Now => None,
            Delivery::At(_) if !self.packaged => {
                return Err(Failure::new(
                    ErrorKind::Unsupported,
                    "Persistent Windows notification scheduling requires a package identity",
                ));
            }
            Delivery::At(at) => {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis();
                let absolute = at
                    .checked_add(11_644_473_600_000)
                    .and_then(|at| at.checked_mul(10_000))
                    .and_then(|at| i64::try_from(at).ok())
                    .filter(|_| u128::from(at) > now)
                    .ok_or_else(|| {
                        Failure::new(ErrorKind::Invalid, "Choose a delivery time in the future")
                    })?;
                Some(absolute)
            }
        };
        self.ledger.retain(&self.list()?);
        let token = token()?;
        let launch = links.and_then(|links| callback_url(links, &token, "default"));
        let actions: Vec<_> = links
            .into_iter()
            .flat_map(|links| {
                notice
                    .actions
                    .iter()
                    .filter_map(|button| callback_url(links, &token, &button.id))
            })
            .collect();
        let content = document(&notice, launch.as_deref(), &actions)?;
        let pending = if let Some(date) = date {
            let factory = Com::factory(
                "Windows.UI.Notifications.ScheduledToastNotification",
                &SCHEDULED_FACTORY,
            )?;
            let notice_item = Com::output("Scheduling a Windows notification", |out| {
                method!(
                    factory,
                    6,
                    unsafe extern "system" fn(Raw, Raw, i64, *mut Raw) -> i32,
                    content.0,
                    date,
                    out
                )
            })?;
            Self::tag(&notice_item, &SCHEDULED_TAG, &notice.id)?;
            Some(notice_item)
        } else {
            None
        };
        let immediate = if pending.is_none() {
            let factory =
                Com::factory("Windows.UI.Notifications.ToastNotification", &TOAST_FACTORY)?;
            let item = factory.out_with(6, content.0)?;
            Self::tag(&item, &TOAST_TAG, &notice.id)?;
            Some(item)
        } else {
            None
        };
        if launch.is_some() {
            fs::create_dir_all(&self.ledger.0)?;
            fs::write(
                self.ledger.claim(&token),
                wire::operation(&Operation::Post(notice.clone())),
            )?;
        }
        let deliver = (|| {
            self.remove_pending(Some(&notice.id))?;
            if let Some(item) = &pending {
                self.notifier.put(9, item.0)?;
                self.remove_delivered(&notice.id)?;
            }
            if let Some(item) = &immediate {
                self.notifier.put(6, item.0)?;
            }
            Ok(())
        })();
        if let Err(error) = deliver {
            let _ = fs::remove_file(self.ledger.claim(&token));
            return Err(error);
        }
        self.ledger.save(&token, &notice)?;
        Ok(NotificationEvent::Posted {
            id: notice.id,
            state: if pending.is_some() {
                NotificationState::Pending
            } else {
                NotificationState::Delivered
            },
        })
    }
}

pub(super) fn execute(
    operation: Operation,
    configured: Option<&str>,
    links: Option<&DeepLinks>,
) -> Result<NotificationEvent> {
    let Some(identity) = identity(configured) else {
        return match operation {
            Operation::Capabilities => Ok(NotificationEvent::Capabilities(Capabilities(0))),
            Operation::Permission | Operation::RequestPermission => {
                Ok(NotificationEvent::Permission(Permission::Unsupported))
            }
            _ => Err(Failure::new(
                ErrorKind::MissingIdentity,
                "Use an MSIX package or a registered Start menu AppUserModelID",
            )),
        };
    };
    let _apartment = Apartment::start()?;
    let service = System::new(&identity)?;
    match operation {
        Operation::Capabilities => {
            let mut flags = Capability::Display as u16 | Capability::Inventory as u16;
            if identity.packaged {
                flags |= Capability::Schedule as u16;
            }
            if links.is_some() {
                flags |= Capability::Actions as u16;
            }
            Ok(NotificationEvent::Capabilities(Capabilities(flags)))
        }
        Operation::Permission | Operation::RequestPermission => {
            Ok(NotificationEvent::Permission(if service.allowed()? {
                Permission::Granted
            } else {
                Permission::Denied
            }))
        }
        Operation::Post(notice) => service.post(notice, links),
        Operation::Cancel(id) => {
            service.remove_pending(Some(&id))?;
            service.remove_delivered(&id)?;
            service.ledger.remove(&id);
            Ok(NotificationEvent::Cancelled(id))
        }
        Operation::Clear => {
            service.remove_pending(None)?;
            service.remove_all_delivered()?;
            service.ledger.retain(&[]);
            Ok(NotificationEvent::Cleared)
        }
        Operation::Inventory => Ok(NotificationEvent::Inventory(service.list()?)),
        _ => Err(Failure::new(
            ErrorKind::Unsupported,
            "This notification operation is unavailable on Windows",
        )),
    }
}

#[repr(C)]
struct PropertyKey {
    format: Guid,
    id: u32,
}

#[repr(C)]
struct PropertyValue {
    kind: u16,
    reserved: [u16; 3],
    data: [usize; 2],
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoCreateInstance(
        class: *const Guid,
        outer: Raw,
        context: u32,
        iid: *const Guid,
        out: *mut Raw,
    ) -> i32;
    fn CoTaskMemFree(value: Raw);
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(folder: *const Guid, flags: u32, token: Raw, out: *mut *mut u16)
    -> i32;
}

fn programs_folder() -> Result<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    let mut value: *mut u16 = null_mut();
    let programs = Guid::new(0xa77f5d77_2e2b_44c3_a6a2_aba601054a51);
    check(
        unsafe { SHGetKnownFolderPath(&programs, 0, null_mut(), &mut value) },
        "Finding the Start menu",
    )?;
    if value.is_null() {
        return Err(Failure::new(
            ErrorKind::Platform,
            "The Start menu folder is unavailable",
        ));
    }
    let mut length = 0;
    while unsafe { *value.add(length) } != 0 {
        length += 1;
    }
    let path = OsString::from_wide(unsafe { std::slice::from_raw_parts(value, length) });
    unsafe { CoTaskMemFree(value.cast()) };
    Ok(path.into())
}

pub(super) fn register_shortcut(id: &str, name: &str, executable: &std::path::Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    if !valid_identity(id)
        || name.is_empty()
        || name.len() > 100
        || name
            .chars()
            .any(|character| character.is_control() || "\\/:*?\"<>|".contains(character))
        || name.ends_with(['.', ' '])
        || !executable.is_absolute()
        || !executable.is_file()
    {
        return Err(Failure::new(
            ErrorKind::Invalid,
            "Expected an AppUserModelID, application name and absolute executable path",
        ));
    }
    let _apartment = Apartment::start()?;
    let shell_link = Guid::new(0x00021401_0000_0000_c000_000000000046);
    let shell_link_w = Guid::new(0x000214f9_0000_0000_c000_000000000046);
    let property_store = Guid::new(0x886d8eeb_8cf2_4446_8d02_cdba1dbdcf99);
    let persist_file = Guid::new(0x0000010b_0000_0000_c000_000000000046);
    let link = Com::output(
        "Creating the notification application shortcut",
        |out| unsafe { CoCreateInstance(&shell_link, null_mut(), 1, &shell_link_w, out) },
    )?;
    let target: Vec<_> = executable.as_os_str().encode_wide().chain([0]).collect();
    check(
        method!(
            link,
            20,
            unsafe extern "system" fn(Raw, *const u16) -> i32,
            target.as_ptr()
        ),
        "Setting the notification shortcut target",
    )?;
    let properties = link.interface(&property_store)?;
    let model = PropertyKey {
        format: Guid::new(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        id: 5,
    };
    let app_id: Vec<_> = id.encode_utf16().chain([0]).collect();
    let string = PropertyValue {
        kind: 31,
        reserved: [0; 3],
        data: [app_id.as_ptr().addr(), 0],
    };
    let set = |key: &PropertyKey, value: &PropertyValue| {
        check(
            method!(
                properties,
                6,
                unsafe extern "system" fn(Raw, *const PropertyKey, *const PropertyValue) -> i32,
                key,
                value
            ),
            "Setting the notification shortcut properties",
        )
    };
    set(&model, &string)?;

    // A protocol-only activator lets Action Center persist the toast. Button
    // callbacks use the registered URI and per-notice token instead of COM.
    let stub = PropertyKey {
        format: Guid::new(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        id: 26,
    };
    let hash = |seed| {
        id.bytes().fold(seed, |hash: u64, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
        })
    };
    let guid = Guid::new(
        u128::from(hash(0xcbf2_9ce4_8422_2325)) << 64 | u128::from(hash(0xc4ce_b9fe_1a85_ec53)),
    );
    let value = PropertyValue {
        kind: 72,
        reserved: [0; 3],
        data: [(&raw const guid).addr(), 0],
    };
    set(&stub, &value)?;
    check(
        method!(properties, 7, unsafe extern "system" fn(Raw) -> i32),
        "Committing the notification shortcut",
    )?;
    let output_path = programs_folder()?.join(format!("{name} ({id}).lnk"));
    let output: Vec<_> = output_path.as_os_str().encode_wide().chain([0]).collect();
    let file = link.interface(&persist_file)?;
    check(
        method!(
            file,
            6,
            unsafe extern "system" fn(Raw, *const u16, i32) -> i32,
            output.as_ptr(),
            1
        ),
        "Saving the notification shortcut",
    )
}
