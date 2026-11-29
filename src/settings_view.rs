use crate::{
    integration::{self, Integration},
    settings::Settings,
    Launcher,
};
use gpui::{prelude::*, *};

impl Launcher {
    fn save_desktop(&mut self, cx: &mut Context<Self>, update: impl FnOnce(&mut Settings)) {
        let mut next = self.settings.clone();
        update(&mut next);
        if let Err(err) = next.save() {
            self.settings_error = Some(format!("Could not save settings: {err}"));
            cx.notify();
            return;
        }
        let reindex = next.folders != self.settings.folders
            || next.drives != self.settings.drives
            || next.cache != self.settings.cache;
        self.settings = next;
        self.settings_error = None;
        if reindex {
            (self.tx, self.worker) = Self::start_worker(&self.settings, cx);
            self.indexed = false;
            self.index_status = "Indexing your folders…".into();
            self.status = self.index_status.clone();
            self.query(self.input.read(cx).value().to_string(), false, cx);
        }
        cx.notify();
    }

    fn add_folder(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let picked = picker.await;
            let _ = this.update(cx, |this, cx| match picked {
                Ok(Ok(Some(paths))) => this.save_desktop(cx, |settings| {
                    for path in paths {
                        if path.is_absolute() && !settings.folders.contains(&path) {
                            settings.folders.push(path);
                        }
                    }
                }),
                Ok(Ok(None)) => {}
                Ok(Err(err)) => {
                    this.settings_error = Some(format!("Could not choose folder: {err}"));
                    cx.notify();
                }
                Err(_) => {
                    this.settings_error = Some("The folder picker closed unexpectedly.".into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn integration_row(
        &self,
        setting: Integration,
        label: &'static str,
        id: &'static str,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let p = self.flavor.palette();
        let state = integration::enabled(setting);
        let name = match &state {
            Ok(true) => "Disable",
            Ok(false) => "Enable",
            Err(_) => "Retry",
        };
        let detail = match state {
            Ok(true) => "Enabled".into(),
            Ok(false) => "Disabled".into(),
            Err(err) => format!("Unavailable: {err}"),
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(label)
                    .child(div().text_xs().text_color(rgb(p.subtext)).child(detail)),
            )
            .child(Self::button(id, name, cx, move |this, _, cx| {
                this.settings_error = integration::enabled(setting)
                    .and_then(|enabled| integration::configure(setting, !enabled))
                    .err()
                    .map(|err| format!("Could not update {label}: {err}"));
                cx.notify();
            }))
    }

    pub(super) fn desktop_settings(&self, cap: Pixels, cx: &Context<Self>) -> impl IntoElement {
        let p = self.flavor.palette();
        let caption = |label: &'static str| div().text_xs().text_color(rgb(p.subtext)).child(label);
        let folders = self
            .settings
            .folders
            .iter()
            .cloned()
            .enumerate()
            .map(|(i, path)| {
                let label = path.display().to_string();
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(label))
                    .child(
                        gpui_component::button::Button::new(("remove-folder", i))
                            .label("Remove")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.settings_focus.focus(window);
                                this.save_desktop(cx, |settings| {
                                    settings.folders.retain(|folder| folder != &path);
                                })
                            })),
                    )
            });
        let toggle = |id, label, enabled, toggle: fn(&mut Settings), cx: &Context<Self>| {
            div()
                .flex()
                .justify_between()
                .items_center()
                .gap_2()
                .child(label)
                .child(Self::button(
                    id,
                    if enabled {
                        "On · Turn off"
                    } else {
                        "Off · Turn on"
                    },
                    cx,
                    move |this, _, cx| this.save_desktop(cx, toggle),
                ))
        };
        div()
            .id("desktop-settings-panel")
            .max_h(cap)
            .overflow_y_scroll()
            .bg(rgb(p.mantle))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .text_sm()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Search scope"),
                            )
                            .child(Self::button(
                                "appearance",
                                "Appearance",
                                cx,
                                |this, window, cx| {
                                    this.settings_page = false;
                                    this.settings_focus.focus(window);
                                    cx.notify();
                                },
                            )),
                    )
                    .when(self.settings.folders.is_empty(), |panel| {
                        panel.child(caption(if self.settings.drives {
                            "Searching fixed drives and Start menu apps."
                        } else {
                            "Searching standard user folders and Start menu apps."
                        }))
                    })
                    .children(folders)
                    .child(Self::button(
                        "add-folder",
                        "Add folder…",
                        cx,
                        Self::add_folder,
                    ))
                    .child(toggle(
                        "fixed-drives",
                        "Search all fixed drives",
                        self.settings.drives,
                        |s| s.drives = !s.drives,
                        cx,
                    ))
                    .child(toggle(
                        "disk-cache",
                        "Keep an index cache on disk",
                        self.settings.cache,
                        |s| s.cache = !s.cache,
                        cx,
                    ))
                    .child(
                        div()
                            .pt_2()
                            .border_t_1()
                            .border_color(rgb(p.surface1))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Windows"),
                    )
                    .child(toggle(
                        "hide-to-tray",
                        "Hide to tray when dismissed",
                        self.settings.hide_to_tray,
                        |s| s.hide_to_tray = !s.hide_to_tray,
                        cx,
                    ))
                    .child(self.integration_row(
                        Integration::Startup,
                        "Start at sign-in",
                        "startup",
                        cx,
                    ))
                    .child(self.integration_row(
                        Integration::Explorer,
                        "Explorer context menu",
                        "explorer",
                        cx,
                    ))
                    .child(caption("In Windows 11, look under Show more options."))
                    .when_some(
                        self.settings_error.clone().or(self.desktop_error.clone()),
                        |panel, err| panel.child(div().text_color(rgb(p.red)).child(err)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(p.subtext))
                            .child(self.index_status.clone()),
                    ),
            )
    }
}
