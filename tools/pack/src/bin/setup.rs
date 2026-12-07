#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use ffcrate::{
    Action, ActionKind, Align, BuiltinIcon, Button, ButtonSize, ButtonVariant, Checkbox, ColorRole,
    Edges, GlobalId, Model, Node, Placement, Popup, Scene, Theme, Track, View, WindowCommand,
    WindowControl, WindowSpec, WorkletCommand,
    desktop::{Application, SharedValue},
    ota::{InstallProgress, InstallVolume},
};
#[cfg(windows)]
use ffcrate_pack::windows_install as local;
use ffcrate_pack::{
    Delivery, Manifest,
    localization::{Locale, Text, TextDirection, system_locale},
};
use std::{fs, sync::Mutex};

include!(concat!(env!("OUT_DIR"), "/setup-data.rs"));

#[path = "setup/jobs.rs"]
mod jobs;

#[path = "setup/progress.rs"]
mod progress;

#[cfg(all(windows, feature = "webview2-runtime"))]
#[path = "setup/webview2.rs"]
mod webview2;
use jobs::{resources, run_job};
use progress::Timeline;

#[cfg(test)]
#[path = "setup/tests.rs"]
mod tests;

const PREPARE: u64 = 1;
const INSTALL: u64 = 2;
const QUIT: u64 = 3;
const WORKER: u64 = 4;
const ACCEPT_LICENSE: u64 = 5;
const LICENSE_END: u64 = 6;
const CHANGE_LOCATION: u64 = 7;
const BACK: u64 = 8;
const LANGUAGE: u64 = 9;
const CLOSE_LANGUAGE: u64 = 10;
const DESKTOP_SHORTCUT: u64 = 11;
const RUN_AFTER_CLOSE: u64 = 12;
const FIRST_LANGUAGE: u64 = 20;
const FIRST_VOLUME: u64 = 200;
const DESKTOP_OPTION: &str = "local.desktop-shortcut";
const RUN_OPTION: &str = "local.run-after-close";
const INSTALL_WITH_DESKTOP: &str = "install-with-desktop";

fn locale(model: &Model) -> Locale {
    Locale::from_tag(model.get("language")).unwrap_or_default()
}

struct Setup {
    name: String,
    offline: bool,
    local: bool,
    license: Option<String>,
    timeline: SharedValue<Timeline>,
    launch_after_close: SharedValue<bool>,
}

impl Setup {
    fn title_bar(&self, installing: bool, language: Locale) -> Node {
        let control = |kind| {
            Node::window_button(kind)
                .width(11.0)
                .height(11.0)
                .radius(5.5)
        };
        Node::row()
            .reading_direction(TextDirection::Ltr)
            .height(32.0)
            .padding_xy(15.0, 0.0)
            .gap(7.0)
            .align(Align::Center)
            .window_drag_region(true)
            .background_role(ColorRole::Sidebar)
            .children([
                control(WindowControl::Close).enabled(!installing),
                control(WindowControl::Minimize),
                Node::spacer().flex(1.0),
                Node::label()
                    .text(
                        if self.offline {
                            Text::OfflineSetup
                        } else {
                            Text::OnlineSetup
                        }
                        .get(language),
                    )
                    .font_size(12.0)
                    .bold(true)
                    .color_role(ColorRole::Secondary),
                Node::spacer().flex(1.0),
                Node::spacer().width(29.0),
            ])
    }

    fn phase<'a>(&self, model: &'a Model) -> &'a str {
        if self.license.is_some() && model.get("license.accepted") != "yes" {
            "license"
        } else {
            model.get("phase")
        }
    }

    fn license_view(&self, model: &Model) -> Node {
        let language = locale(model);
        Node::column()
            .flex(1.0)
            .padding_xy(18.0, 13.0)
            .gap(8.0)
            .children([
                Node::heading(1)
                    .text(Text::LicenseAgreement.get(language))
                    .font_size(18.0)
                    .bold(true),
                Node::label()
                    .font_size(12.0)
                    .color_role(ColorRole::Secondary)
                    .text(if model.get("license.read") == "yes" {
                        Text::AcceptToContinue.get(language)
                    } else {
                        Text::ReadLicense.get(language)
                    })
                    .wrap(true),
                Node::scroll_view()
                    .key(110)
                    .on_scroll_end(LICENSE_END)
                    .flex(1.0)
                    .content_padding(Edges::all(10.0))
                    .radius(7.0)
                    .border_role(ColorRole::Border)
                    .background_role(ColorRole::Surface)
                    .accessible_name(Text::LicenseAgreement.get(language))
                    .child(
                        Node::label()
                            .text(self.license.as_deref().unwrap_or_default())
                            .font_size(12.0)
                            .wrap(true),
                    ),
            ])
    }

    fn location(&self, model: &Model, volumes: &[InstallVolume]) -> Node {
        let language = locale(model);
        let local = model.get("local.location");
        let path = if local.is_empty() {
            selected_volume(model, volumes).map_or(Text::WindowsDefault.get(language), |volume| {
                volume.path.as_str()
            })
        } else {
            local
        };
        let label = Node::column().gap(3.0).children([
            Node::label()
                .text(Text::InstallLocation.get(language))
                .font_size(12.0)
                .bold(true),
            Node::label()
                .text(path)
                .font_size(12.0)
                .color_role(ColorRole::Secondary)
                .wrap(true),
        ]);
        if volumes.len() > 1 {
            Node::grid()
                .columns([Track::Fr(1.0), Track::Pixels(88.0)])
                .gap(8.0)
                .child(label)
                .child(
                    Node::column().child(
                        Button::new(109, CHANGE_LOCATION, Text::Change.get(language))
                            .size(ButtonSize::Xs),
                    ),
                )
        } else {
            label
        }
    }

    fn location_view(&self, model: &Model, volumes: &[InstallVolume]) -> Node {
        let language = locale(model);
        let selected = selected_volume(model, volumes);
        let rows = volumes.iter().enumerate().map(|(index, volume)| {
            let id = FIRST_VOLUME + index as u64;
            let label = if volume.is_default {
                format!("{} · {}", volume.path, Text::Default.get(language))
            } else {
                volume.path.clone()
            };
            Node::from(
                Button::new(id, id, label)
                    .size(ButtonSize::S)
                    .selected(selected == Some(volume)),
            )
        });
        Node::column()
            .flex(1.0)
            .padding_xy(18.0, 13.0)
            .gap(8.0)
            .children([
                Node::heading(1)
                    .text(Text::InstallLocation.get(language))
                    .font_size(18.0)
                    .bold(true),
                Node::label()
                    .text(Text::ChooseStore.get(language))
                    .font_size(12.0)
                    .color_role(ColorRole::Secondary),
                Node::scroll_view()
                    .key(111)
                    .flex(1.0)
                    .gap(5.0)
                    .children(rows),
            ])
    }

    fn footer(&self, phase: &str, model: &Model) -> Node {
        let language = locale(model);
        let installing = phase == "installing";
        let (action, label, loading) = match phase {
            "license" => (ACCEPT_LICENSE, Text::AcceptLicense, false),
            "location" => (BACK, Text::Back, false),
            "preparing" => (PREPARE, Text::Preparing, true),
            "ready" => (INSTALL, Text::Install, false),
            "installing" => (INSTALL, Text::Installing, true),
            "done" => (QUIT, Text::Done, false),
            "error" => (PREPARE, Text::Retry, false),
            _ if self.offline => (PREPARE, Text::VerifyPackage, false),
            _ => (PREPARE, Text::CheckAndDownload, false),
        };
        let row = Node::row()
            .height(47.0)
            .padding_xy(18.0, 0.0)
            .align(Align::Center)
            .gap(7.0)
            .background_role(ColorRole::Sidebar)
            .child(
                Node::from(
                    Button::new(LANGUAGE, LANGUAGE, language.name())
                        .size(ButtonSize::S)
                        .variant(ButtonVariant::Ghost),
                )
                .accessible_name(Text::Language.get(language)),
            )
            .child(Node::spacer().flex(1.0));
        let row = if matches!(phase, "done" | "location") {
            row
        } else {
            row.child(
                Button::new(
                    102,
                    QUIT,
                    if phase == "license" {
                        Text::Cancel
                    } else {
                        Text::Exit
                    }
                    .get(language),
                )
                .size(ButtonSize::S)
                .variant(ButtonVariant::Ghost)
                .enabled(!installing),
            )
        };
        row.child(
            Button::new(101, action, label.get(language))
                .size(ButtonSize::S)
                .variant(ButtonVariant::Primary)
                .enabled(phase != "license" || model.get("license.read") == "yes")
                .loading(loading),
        )
    }
}

impl Scene for Setup {
    fn view(&self, model: &Model, _: &View) -> Node {
        let phase = self.phase(model);
        let timeline = self.timeline.snapshot();
        let body = match phase {
            "license" => self.license_view(model),
            "location" => self.location_view(model, &timeline.volumes),
            _ => self.package_view(model, phase, &timeline),
        };
        let language = locale(model);
        let mut screen = Node::column()
            .reading_direction(language.direction())
            .theme(Theme::Light)
            .background_role(ColorRole::Background)
            .children([
                self.title_bar(phase == "installing", language),
                body,
                self.footer(phase, model),
            ]);
        if model.get("language.open") == "yes" {
            let options = Locale::ALL.iter().enumerate().map(|(index, &option)| {
                let id = FIRST_LANGUAGE + index as u64;
                Button::new(id, id, option.name())
                    .size(ButtonSize::S)
                    .variant(ButtonVariant::Ghost)
                    .selected(language == option)
                    .into()
            });
            screen = screen.child(
                Popup::new(
                    GlobalId::new(LANGUAGE),
                    LANGUAGE,
                    Node::column()
                        .width(152.0)
                        .padding(6.0)
                        .gap(3.0)
                        .radius(8.0)
                        .background_role(ColorRole::Surface)
                        .border_role(ColorRole::Border)
                        .children(options),
                )
                .placement(Placement::Above)
                .on_dismiss(CLOSE_LANGUAGE),
            );
        }
        screen
    }

    fn update(&self, model: &mut Model, action: &Action, commands: &mut Vec<WindowCommand>) {
        let phase = self.phase(model);
        let busy = matches!(phase, "preparing" | "installing");
        if phase == "license" && action.id == LICENSE_END && action.kind == ActionKind::ScrollEnd {
            model.set("license.read", "yes");
            return;
        }
        if action.kind == ActionKind::Press {
            match action.id {
                LANGUAGE => {
                    let open = model.get("language.open") == "yes";
                    model.set("language.open", if open { "" } else { "yes" });
                }
                CLOSE_LANGUAGE => model.set("language.open", ""),
                id if (FIRST_LANGUAGE..FIRST_LANGUAGE + Locale::ALL.len() as u64).contains(&id) => {
                    let choice = Locale::ALL[(id - FIRST_LANGUAGE) as usize];
                    model.set("language", choice.tag());
                    model.set("language.open", "");
                }
                QUIT if phase != "installing" => commands.push(WindowCommand::Quit),
                DESKTOP_SHORTCUT if self.local && phase == "ready" => {
                    let checked = model.get(DESKTOP_OPTION) != "no";
                    model.set(DESKTOP_OPTION, if checked { "no" } else { "yes" });
                }
                RUN_AFTER_CLOSE if self.local && phase == "done" => {
                    let checked = model.get(RUN_OPTION) != "no";
                    model.set(RUN_OPTION, if checked { "no" } else { "yes" });
                    self.launch_after_close.set(!checked);
                }
                ACCEPT_LICENSE if phase == "license" && model.get("license.read") == "yes" => {
                    model.set("license.accepted", "yes");
                }
                CHANGE_LOCATION
                    if phase == "ready" && self.timeline.snapshot().volumes.len() > 1 =>
                {
                    model.set("phase", "location");
                }
                BACK if phase == "location" => model.set("phase", "ready"),
                id if phase == "location" && id >= FIRST_VOLUME => {
                    if let Some(volume) = self
                        .timeline
                        .snapshot()
                        .volumes
                        .get((id - FIRST_VOLUME) as usize)
                    {
                        model.set("volume", &volume.path);
                        model.set("phase", "ready");
                    }
                }
                PREPARE if matches!(phase, "" | "error") => {
                    let mut timeline = self.timeline.snapshot();
                    timeline.reset();
                    self.timeline.set(timeline);
                    model.set("phase", "preparing");
                    queue_job(commands, "prepare".into());
                }
                INSTALL if phase == "ready" => {
                    let mut timeline = self.timeline.snapshot();
                    let job = if self.local && model.get(DESKTOP_OPTION) != "no" {
                        INSTALL_WITH_DESKTOP.to_owned()
                    } else {
                        selected_volume(model, &timeline.volumes).map_or_else(
                            || "install".into(),
                            |volume| format!("install\n{}", volume.path),
                        )
                    };
                    timeline.install(InstallProgress::Verify);
                    self.timeline.set(timeline);
                    model.set("phase", "installing");
                    queue_job(commands, job);
                }
                _ => {}
            }
            return;
        }
        if action.id != WORKER || !busy {
            return;
        }
        match action.kind {
            ActionKind::WorkletSucceeded if phase == "preparing" => {
                model.set("version", action.value.as_str());
                model.set("phase", "ready");
            }
            ActionKind::WorkletSucceeded => {
                model.set("phase", "done");
                self.launch_after_close
                    .set(self.local && model.get(RUN_OPTION) != "no");
            }
            ActionKind::WorkletFailed => {
                model.set("error", action.value.as_str());
                model.set("phase", "error");
            }
            _ => {}
        }
    }
}

impl Setup {
    fn package_view(&self, model: &Model, phase: &str, timeline: &Timeline) -> Node {
        let language = locale(model);
        let version = model.get("version");
        let app = [("name", self.name.as_str())];
        let release = [("name", self.name.as_str()), ("version", version)];
        let (title, detail, mark, tint, ink) = match phase {
            "preparing" => (
                Text::PreparingPackage.get(language).into(),
                Text::GettingReady.render(language, &app),
                BuiltinIcon::ArrowDown,
                ColorRole::AccentSoft,
                ColorRole::Accent,
            ),
            "ready" => (
                Text::ReadyToInstall.get(language).into(),
                Text::VerifiedPackage.render(language, &release),
                BuiltinIcon::ArrowDown,
                ColorRole::AccentSoft,
                ColorRole::Accent,
            ),
            "installing" => (
                Text::InstallingApp.render(language, &app),
                if cfg!(target_os = "macos") {
                    Text::MacAuthorization.get(language).into()
                } else {
                    Text::WindowsAccount.render(language, &[("version", version)])
                },
                BuiltinIcon::ArrowDown,
                ColorRole::AccentSoft,
                ColorRole::Accent,
            ),
            "done" => (
                Text::InstalledTitle.get(language).into(),
                Text::InstalledApp.render(language, &release),
                BuiltinIcon::Check,
                ColorRole::PositiveSoft,
                ColorRole::Positive,
            ),
            "error" => (
                Text::SetupError.get(language).into(),
                error_detail(language, model.get("error")),
                BuiltinIcon::Error,
                ColorRole::Control,
                ColorRole::Danger,
            ),
            _ => (
                Text::InstallApp.render(language, &app),
                if model.get("local.webview2-download") == "yes" {
                    Text::OfflineExeDownloadIntro.get(language).into()
                } else if !model.get("local.location").is_empty() {
                    Text::OfflineExeIntro.get(language).into()
                } else if self.offline {
                    Text::OfflineIntro.get(language).into()
                } else {
                    Text::OnlineIntro.get(language).into()
                },
                BuiltinIcon::ArrowDown,
                ColorRole::AccentSoft,
                ColorRole::Accent,
            ),
        };
        let label = Node::label()
            .font_size(13.0)
            .color_role(ColorRole::Secondary)
            .text(detail)
            .wrap(true);
        let detail = if phase == "error" {
            Node::scroll_view()
                .key(105)
                .height(62.0)
                .child(Node::column().child(label))
        } else {
            label
        };
        let mark = Node::column().align(Align::Center).child(
            Node::row()
                .width(34.0)
                .height(34.0)
                .radius(9.0)
                .align(Align::Center)
                .justify_content(ffcrate::Distribution::Center)
                .background_role(tint)
                .child(mark.render(ffcrate::IconSize::M).color_role(ink)),
        );
        let summary = Node::grid()
            .columns([Track::Pixels(34.0), Track::Fr(1.0)])
            .gap(11.0)
            .children([
                mark,
                Node::column().gap(4.0).children([
                    Node::heading(1)
                        .text(title)
                        .font_size(18.0)
                        .bold(true)
                        .wrap(true),
                    detail,
                ]),
            ]);
        let busy = matches!(phase, "preparing" | "installing");
        let mut content = Node::column().gap(12.0).child(summary).child(timeline.view(
            self.offline,
            busy,
            phase == "error",
            language,
        ));
        if (cfg!(target_os = "windows") || self.local) && phase == "ready" {
            content = content.child(self.location(model, &timeline.volumes));
        }
        if self.local && matches!(phase, "ready" | "installing") {
            content = content.child(
                Checkbox::new(
                    DESKTOP_SHORTCUT,
                    DESKTOP_SHORTCUT,
                    Text::CreateDesktopShortcut.get(language),
                    model.get(DESKTOP_OPTION) != "no",
                )
                .enabled(phase == "ready"),
            );
        }
        if self.local && phase == "done" {
            content = content.child(Checkbox::new(
                RUN_AFTER_CLOSE,
                RUN_AFTER_CLOSE,
                Text::RunAfterSetupCloses.get(language),
                model.get(RUN_OPTION) != "no",
            ));
        }
        Node::column().flex(1.0).padding_xy(18.0, 12.0).children([
            Node::spacer().flex(1.0),
            content,
            Node::spacer().flex(1.0),
        ])
    }
}

fn selected_volume<'a>(model: &Model, volumes: &'a [InstallVolume]) -> Option<&'a InstallVolume> {
    let selected = model.get("volume");
    volumes
        .iter()
        .find(|volume| volume.path == selected)
        .or_else(|| volumes.iter().find(|volume| volume.is_default))
        .or_else(|| volumes.first())
}

fn queue_job(commands: &mut Vec<WindowCommand>, input: String) {
    commands.push(WindowCommand::Worklet(WorkletCommand::Spawn {
        lane: WORKER,
        program: WORKER,
        name: "Setup".into(),
    }));
    commands.push(WindowCommand::Worklet(WorkletCommand::Run {
        lane: WORKER,
        input,
    }));
}

fn error_detail(language: Locale, raw: &str) -> String {
    let (code, detail) = raw.split_once('\n').unwrap_or((raw, ""));
    let message = match code {
        "setup/no-verified-package" => Text::NoVerifiedPackage,
        "setup/no-new-package" => Text::NoNewPackage,
        "setup/store-unavailable" => Text::StoreUnavailable,
        "setup/verify-first" => Text::VerifyFirst,
        "setup/state-unavailable" => Text::StateUnavailable,
        "setup/webview2-failed" => Text::WebView2Failed,
        _ => return raw.split_whitespace().collect::<Vec<_>>().join(" "),
    };
    if detail.is_empty() {
        message.get(language).into()
    } else {
        format!(
            "{} {}",
            message.get(language),
            detail.split_whitespace().collect::<Vec<_>>().join(" ")
        )
    }
}

fn main() -> Result<(), String> {
    let owned;
    let config = if CONFIG.is_empty() {
        owned = fs::read(resources()?.join("setup.conf")).map_err(|e| e.to_string())?;
        owned.as_slice()
    } else {
        CONFIG
    };
    let manifest = Manifest::decode(config)?;
    let local = manifest.delivery == Delivery::OfflineExe;
    let webview2_supported = if local && !RUNTIME.is_empty() {
        cfg!(all(windows, feature = "webview2-runtime"))
    } else {
        cfg!(all(windows, feature = "webview2-bootstrapper"))
    };
    if manifest.webview2 && !webview2_supported {
        return Err("This setup binary does not include WebView2 deployment support.".into());
    }
    let stage = Mutex::new(None);
    let mut timeline = Timeline::new(manifest.sources.len());
    timeline.local_application = local;
    let timeline = SharedValue::new(timeline);
    let height = if local { 366 } else { 334 }
        + (manifest.sources.len().div_ceil(4).saturating_sub(2) as u32 * 23);
    let language = system_locale();
    let mut model = Model::default();
    model.set("language", language.tag());
    #[cfg(windows)]
    if local {
        model.set(
            "local.location",
            local::directory(&manifest)?.to_string_lossy().as_ref(),
        );
        if manifest.webview2 && RUNTIME.is_empty() {
            model.set("local.webview2-download", "yes");
        }
    }
    let title = Text::SetupTitle.render(language, &[("name", &manifest.name)]);
    let window = WindowSpec::new(title, "setup", 480, height).custom_chrome(true);
    let launch_after_close = SharedValue::new(false);
    let scene = Setup {
        name: manifest.name.clone(),
        offline: manifest.delivery.is_offline(),
        local,
        license: manifest.license.clone(),
        timeline: timeline.clone(),
        launch_after_close: launch_after_close.clone(),
    };
    let install_manifest = manifest.clone();
    Application::new(scene)
        .model(model)
        .worklet(WORKER, move |context, job| {
            run_job(&install_manifest, &stage, &timeline, &context, &job)
        })
        .run(window)?;
    #[cfg(windows)]
    if launch_after_close.snapshot() {
        local::launch_after_setup(&manifest);
    }
    Ok(())
}
