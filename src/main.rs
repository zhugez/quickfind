#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod actions;
mod appearance;
mod integration;
mod motion;
mod native;
mod settings;
mod settings_view;
mod web;
mod worker;
use appearance::Flavor;
use gpui::{prelude::*, *};
use gpui_component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    ActiveTheme, Root, Sizable,
};
use quickfind_core::{Entry, Kind};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
use worker::{Reply, Request};

const BRAND_ICON: &str = "brand/fynix-mark.png";

struct BrandAssets;
impl AssetSource for BrandAssets {
    fn load(&self, path: &str) -> Result<Option<std::borrow::Cow<'static, [u8]>>> {
        Ok((path == BRAND_ICON).then(|| {
            std::borrow::Cow::Borrowed(include_bytes!("../assets/brand/fynix-mark.png").as_slice())
        }))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(if path == "brand" {
            vec![BRAND_ICON.into()]
        } else {
            vec![]
        })
    }
}

fn display_location(path: &std::path::Path) -> String {
    use std::path::{Component, PathBuf};
    let parts: Vec<_> = path.components().collect();
    if parts.len() <= 4 {
        return path.display().to_string();
    }
    let root: PathBuf = parts
        .iter()
        .take_while(|part| matches!(part, Component::Prefix(_) | Component::RootDir))
        .collect();
    let tail: PathBuf = parts[parts.len() - 2..].iter().collect();
    root.join("…").join(tail).display().to_string()
}

struct Launcher {
    input: Entity<InputState>,
    tx: mpsc::Sender<Request>,
    worker: (worker::Run, Task<()>),
    _desktop: Option<native::Desktop>,
    settings: settings::Settings,
    settings_error: Option<String>,
    desktop_error: Option<String>,
    settings_page: bool,
    settings_focus: FocusHandle,
    generation: u64,
    results: Vec<Entry>,
    selected: usize,
    results_scroll: ScrollHandle,
    status: String,
    pending: bool,
    indexed: bool,
    flavor: Flavor,
    accent: usize,
    show_themes: bool,
    preview: Option<String>,
    launching: bool,
    launch_error: Option<String>,
    online_submitted: bool,
    index_status: String,
    resize_motion: motion::Transition,
    visibility_epoch: u64,
    actions_open: bool,
    action_selected: usize,
    action_target: Option<(u64, actions::Target)>,
    actions_scroll: ScrollHandle,
    _subscription: Subscription,
}
impl Launcher {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial_size = window.viewport_size();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search files and apps"));
        let (settings, settings_error) = match settings::Settings::load() {
            Ok(settings) => (settings, None),
            Err(err) => (
                settings::Settings::default(),
                Some(format!("Could not read settings: {err}")),
            ),
        };
        let (tx, worker) = Self::start_worker(&settings, cx);
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, state, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.query(state.read(cx).value().to_string(), false, cx);
                }
                InputEvent::PressEnter { .. } => this.enter(window, cx),
                _ => {}
            },
        );
        let desktop = if context_mode() {
            None
        } else {
            let (desktop, events) = native::start();
            cx.spawn_in(window, async move |this, cx| {
                while let Ok(event) = events.recv().await {
                    if this
                        .update_in(cx, |this, window, cx| {
                            match event {
                                native::DesktopEvent::Open => {
                                    native::restore(window);
                                    if !this.show_themes {
                                        this.input.update(cx, |input, cx| input.focus(window, cx));
                                    }
                                }
                                native::DesktopEvent::Quit => this.quit(window, cx),
                                native::DesktopEvent::Error(message) => {
                                    this.desktop_error = Some(message);
                                    native::restore(window);
                                }
                            }
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
            Some(desktop)
        };
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            if context_mode() {
                return true;
            }
            weak.update(cx, |this, _| {
                if this.can_hide_to_tray() {
                    this.actions_open = false;
                    this.cancel_resize_motion(window);
                    native::hide(window);
                    false
                } else {
                    true
                }
            })
            .unwrap_or(true)
        });
        let this = Self {
            input,
            tx,
            worker,
            _desktop: desktop,
            settings,
            settings_error,
            desktop_error: None,
            settings_page: false,
            settings_focus: cx.focus_handle().tab_stop(false),
            generation: 0,
            results: vec![],
            selected: 0,
            results_scroll: ScrollHandle::new(),
            status: "Indexing your folders…".into(),
            pending: false,
            indexed: false,
            flavor: Flavor::load(),
            accent: appearance::load_accent(),
            show_themes: false,
            preview: None,
            launching: false,
            launch_error: None,
            online_submitted: false,
            index_status: "Indexing your folders…".into(),
            visibility_epoch: 0,
            actions_open: false,
            action_selected: 0,
            action_target: None,
            actions_scroll: ScrollHandle::new(),
            resize_motion: motion::Transition::new(motion::Point2 {
                x: f32::from(initial_size.width),
                y: f32::from(initial_size.height),
            }),
            _subscription: subscription,
        };
        this.input.update(cx, |input, cx| input.focus(window, cx));
        this
    }

    fn can_hide_to_tray(&self) -> bool {
        self.settings.hide_to_tray && self.desktop_error.is_none()
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.actions_open = false;
        self.cancel_resize_motion(window);
        if context_mode() {
            self.quit(window, cx);
        } else if self.can_hide_to_tray() {
            native::hide(window);
        } else {
            window.minimize_window();
        }
    }

    fn cancel_resize_motion(&mut self, window: &Window) {
        self.visibility_epoch = self.visibility_epoch.wrapping_add(1);
        let size = window.viewport_size();
        self.resize_motion.snap_to(
            motion::Point2 {
                x: f32::from(size.width),
                y: f32::from(size.height),
            },
            Instant::now(),
        );
    }

    fn quit(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self._desktop.take();
        cx.quit();
    }

    fn start_worker(
        settings: &settings::Settings,
        cx: &mut Context<Self>,
    ) -> (mpsc::Sender<Request>, (worker::Run, Task<()>)) {
        let (scope, cache) = settings.scope();
        let (tx, rx, run) = worker::start(scope, cache);
        let task = cx.spawn(async move |this, cx| {
            while let Ok(reply) = rx.recv().await {
                if this
                    .update(cx, |this, cx| {
                        match reply {
                            Reply::Indexed {
                                count,
                                skipped,
                                capped,
                                cache_error,
                            } => {
                                this.indexed = true;
                                this.index_status = format!(
                                    "{count} items indexed{}{}",
                                    if capped { " · limit reached" } else { "" },
                                    if skipped > 0 {
                                        " · some paths skipped"
                                    } else {
                                        ""
                                    }
                                );
                                if let Some(error) = cache_error {
                                    this.settings_error = Some(error);
                                }
                                if web::Provider::parse(&this.input.read(cx).value().to_string())
                                    .is_none()
                                {
                                    this.status = this.index_status.clone();
                                }
                            }
                            Reply::Hits { id, hits }
                                if id == this.generation
                                    && !this.input.read(cx).value().trim().is_empty() =>
                            {
                                let previous =
                                    this.results.get(this.selected).map(|e| e.path.clone());
                                this.results = hits;
                                this.preview = None;
                                this.selected = previous
                                    .and_then(|p| this.results.iter().position(|e| e.path == p))
                                    .unwrap_or(0);
                                this.pending = false;
                                this.status = if this.online_submitted {
                                    format!("{} web results · Enter to open", this.results.len())
                                } else {
                                    this.index_status.clone()
                                };
                            }
                            Reply::WebError { id, message } if id == this.generation => {
                                this.pending = false;
                                this.status = message;
                                this.online_submitted = false;
                            }
                            _ => {}
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        (tx, (run, task))
    }
    fn query(&mut self, query: String, rebuild: bool, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = !query.trim().is_empty();
        self.online_submitted = false;
        self.preview = None;
        self.actions_open = false;
        self.launch_error = None;
        self.results.clear(); // Never execute a stale result while the new query is pending.
        self.selected = 0;
        self.results_scroll.set_offset(point(px(0.), px(0.)));
        if rebuild {
            self.indexed = false;
            self.status = "Refreshing index…".into();
        }
        if !rebuild && !self.pending {
            cx.notify();
            return;
        }
        if !rebuild && web::Provider::parse(&query).is_some() {
            self.pending = false;
            self.status = "Web search: press Enter to submit (sends query to provider).".into();
            cx.notify();
            return;
        }
        if self
            .tx
            .send(Request {
                id: self.generation,
                query,
                rebuild,
                web: None,
            })
            .is_err()
        {
            self.status = "Search worker stopped. Restart the app.".into();
            self.pending = false;
        }
        cx.notify();
    }
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_themes || self.launching || self.actions_open {
            return;
        }
        let q = self.input.read(cx).value().to_string();
        if q.trim().is_empty() {
            return;
        }
        if let Some((provider, query)) = web::Provider::parse(&q) {
            if !self.online_submitted {
                self.online_submitted = true;
                self.pending = true;
                self.status = "Searching web…".into();
                if !worker::submit_web(self.generation, provider, query.to_owned(), self.tx.clone())
                {
                    self.pending = false;
                    self.online_submitted = false;
                    self.status = "Search worker stopped.".into();
                }
                cx.notify();
                return;
            }
        }
        let raw = q.trim().trim_matches('"');
        let path = std::path::PathBuf::from(raw);
        if path.is_absolute() {
            self.launch(Entry::new(path, Kind::File), window, cx);
            return;
        }
        self.open_selected(window, cx);
    }
    fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.launching || self.show_themes {
            return;
        }
        if self.pending {
            self.launch_error =
                Some("Search is still running. Press Enter when results appear.".into());
            cx.notify();
            return;
        }
        if let Some(hit) = self.results.get(self.selected).cloned() {
            self.launch(hit, window, cx);
        } else {
            self.launch_error =
                Some("No result to open. Try a file name or paste its full path.".into());
            cx.notify();
        }
    }
    fn launch(&mut self, hit: Entry, window: &mut Window, cx: &mut Context<Self>) {
        if self.launching {
            return;
        }
        self.launching = true;
        self.launch_error = None;
        let generation = self.generation;
        let (tx, rx) = async_channel::bounded(1);
        let spawned = std::thread::Builder::new()
            .name("quickfind-shell".into())
            .spawn(move || {
                let result = if hit.kind == Kind::Web {
                    native::open_web(&hit.path.to_string_lossy())
                } else {
                    native::open(&hit.path)
                };
                let _ = tx.send_blocking(result);
            });
        if let Err(e) = spawned {
            self.launching = false;
            self.launch_error = Some(format!("Could not start launch worker: {e}"));
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err("Launch worker stopped unexpectedly.".into()));
            let _ = this.update_in(cx, |this, window, cx| {
                this.launching = false;
                match result {
                    Ok(()) => {
                        this.status = "Opened.".into();
                        if this.generation == generation {
                            this.dismiss(window, cx);
                        }
                    }
                    Err(err) => {
                        this.launch_error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn reveal_selected(&mut self, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        if let Some(hit) = self
            .results
            .get(self.selected)
            .filter(|hit| hit.kind != Kind::Web)
        {
            if let Err(err) = native::reveal(&hit.path) {
                self.status = err;
                cx.notify();
            }
        }
    }
    fn copy_selected(&mut self, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        if let Some(hit) = self.results.get(self.selected) {
            cx.write_to_clipboard(ClipboardItem::new_string(
                hit.path.to_string_lossy().into_owned(),
            ));
            self.status = "Copied path or URL.".into();
            cx.notify();
        }
    }
    fn selected_action_target(&self) -> Option<actions::Target> {
        if self.pending || self.show_themes {
            return None;
        }
        self.results
            .get(self.selected)
            .map(actions::Target::from_entry)
    }

    fn toggle_actions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.actions_open {
            self.actions_open = false;
            self.input.update(cx, |input, cx| input.focus(window, cx));
        } else if self.launching || self.show_themes {
            return;
        } else if self.selected_action_target().is_some() {
            self.actions_open = true;
            self.preview = None;
            self.action_target = self
                .selected_action_target()
                .map(|target| (self.generation, target));
            self.action_selected = 0;
            self.actions_scroll.set_offset(point(px(0.), px(0.)));
            self.input.update(cx, |input, cx| input.focus(window, cx));
        } else {
            self.status = "Select a result before opening its actions.".into();
        }
        cx.notify();
    }

    fn perform_action(
        &mut self,
        action: actions::Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending || self.launching {
            return;
        }
        let Some(entry) = self.results.get(self.selected).cloned() else {
            return;
        };
        let target = actions::Target::from_entry(&entry);
        if self.action_target.as_ref() != Some(&(self.generation, target.clone()))
            || !actions::available(&target).contains(&action)
        {
            self.actions_open = false;
            cx.notify();
            return;
        }
        self.actions_open = false;
        self.launch_error = None;
        if matches!(
            action,
            actions::Action::CopyPath | actions::Action::CopyName | actions::Action::CopyParent
        ) {
            match actions::execute(action, &target) {
                Ok(actions::Outcome::Copied(text)) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    self.status = if matches!(target, actions::Target::WebUrl(_)) {
                        "Copied URL."
                    } else {
                        "Copied."
                    }
                    .into();
                }
                Ok(actions::Outcome::Started) => {
                    self.status = "The copy action did not return text.".into()
                }
                Err(err) => self.launch_error = Some(err),
            }
            self.input.update(cx, |input, cx| input.focus(window, cx));
            cx.notify();
            return;
        }

        self.launching = true;
        let generation = self.generation;
        let visibility_epoch = self.visibility_epoch;
        let expected_target = target.clone();
        let (tx, rx) = async_channel::bounded(1);
        let spawned = std::thread::Builder::new()
            .name("fynix-action".into())
            .spawn(move || {
                let result = actions::execute(action, &target);
                let _ = tx.send_blocking(result);
            });
        if let Err(err) = spawned {
            self.launching = false;
            self.launch_error = Some(format!("Could not start action worker: {err}"));
            self.input.update(cx, |input, cx| input.focus(window, cx));
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err("Action worker stopped unexpectedly.".into()));
            let _ = this.update_in(cx, |this, window, cx| {
                this.launching = false;
                if this.generation != generation
                    || this.visibility_epoch != visibility_epoch
                    || this.selected_action_target().as_ref() != Some(&expected_target)
                {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(actions::Outcome::Started) => {
                        this.status = match action {
                            actions::Action::Open => "Opened.",
                            actions::Action::Reveal => "Revealed in Explorer.",
                            actions::Action::Terminal => "Terminal opened.",
                            actions::Action::Editor => "Editor opened.",
                            actions::Action::PiAgent => {
                                "Pi Agent terminal requested. Check its window for startup errors."
                            }
                            actions::Action::CopyPath
                            | actions::Action::CopyName
                            | actions::Action::CopyParent => "Copied.",
                        }
                        .into();
                        if action == actions::Action::Open && this.generation == generation {
                            this.dismiss(window, cx);
                        } else {
                            this.input.update(cx, |input, cx| input.focus(window, cx));
                        }
                    }
                    Ok(actions::Outcome::Copied(_)) => {
                        this.status = "The action returned unexpected clipboard data.".into()
                    }
                    Err(err) => {
                        this.launch_error = Some(err);
                        this.input.update(cx, |input, cx| input.focus(window, cx));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn preview_selected(&mut self, cx: &mut Context<Self>) {
        if self.pending || self.show_themes {
            return;
        }
        if self.preview.is_some() {
            self.preview = None;
            cx.notify();
            return;
        }
        if let Some(hit) = self
            .results
            .get(self.selected)
            .filter(|h| h.kind != Kind::Web)
        {
            let path = hit.path.clone();
            let id = self.generation;
            let selected = self.selected;
            self.preview = Some("Loading preview…".into());
            cx.notify();
            cx.spawn(async move |this, cx| {
                let value = cx
                    .background_executor()
                    .spawn(async move {
                        quickfind_core::preview::read(&path)
                            .unwrap_or_else(|e| format!("Preview unavailable: {e}"))
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.generation == id && this.selected == selected && this.preview.is_some()
                    {
                        this.preview = Some(value);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }
    fn move_action(&mut self, down: bool) {
        if let Some(target) = self.selected_action_target() {
            let last = actions::available(&target).len().saturating_sub(1);
            self.action_selected = if down {
                (self.action_selected + 1).min(last)
            } else {
                self.action_selected.saturating_sub(1)
            };
            self.actions_scroll.scroll_to_item(self.action_selected);
        }
    }

    fn run_selected_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(action) = self.selected_action_target().and_then(|target| {
            actions::available(&target)
                .get(self.action_selected)
                .copied()
        }) {
            self.perform_action(action, window, cx);
        }
    }

    // GPUI dispatches the focused Input's key bindings before key-down listeners, so
    // the panel claims Enter/Up/Down/Escape in the action capture phase. Otherwise
    // Input emits PressEnter and the result opens instead of the selected action.
    fn capture_panel_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.actions_open {
            return;
        }
        match key {
            "up" => self.move_action(false),
            "down" => self.move_action(true),
            "enter" => self.run_selected_action(window, cx),
            _ => self.toggle_actions(window, cx),
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Leave text editing and IME composition to the real GPUI input component.
        if event.keystroke.is_ime_in_progress() {
            return;
        }
        let stroke = &event.keystroke;
        if stroke.key == "k"
            && stroke.modifiers.control
            && !stroke.modifiers.alt
            && !stroke.modifiers.shift
            && !stroke.modifiers.platform
        {
            self.toggle_actions(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.actions_open {
            match stroke.key.as_str() {
                "up" => self.move_action(false),
                "down" => self.move_action(true),
                "enter" => self.run_selected_action(window, cx),
                "escape" => self.toggle_actions(window, cx),
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let input_focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        match event.keystroke.key.as_str() {
            "enter" if input_focused => self.enter(window, cx),
            key @ ("up" | "down")
                if input_focused && !self.show_themes && !self.results.is_empty() =>
            {
                self.preview = None;
                self.selected = if key == "up" {
                    self.selected.saturating_sub(1)
                } else {
                    (self.selected + 1).min(self.results.len() - 1)
                };
                self.results_scroll.scroll_to_item(self.selected);
            }
            "escape" => {
                if self.show_themes {
                    self.toggle_options(window, cx);
                } else if self.preview.is_some() {
                    self.preview = None;
                } else {
                    self.dismiss(window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn toggle_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.actions_open = false;
        self.show_themes = !self.show_themes;
        if self.show_themes {
            if self.input.read(cx).focus_handle(cx).is_focused(window)
                || window.focused(cx).is_none()
            {
                self.settings_focus.focus(window);
            }
        } else {
            self.settings_page = false;
            self.input.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    fn button(
        id: &'static str,
        label: &'static str,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Button {
        Button::new(id)
            .small()
            .ghost()
            .label(label)
            .text_color(cx.theme().muted_foreground)
            .on_click(cx.listener(move |this, _, window, cx| action(this, window, cx)))
    }

    fn options(&self, cx: &Context<Self>) -> impl IntoElement {
        let p = self.flavor.palette();
        let hover = if self.flavor == Flavor::Latte {
            p.surface
        } else {
            p.surface1
        };
        let themes = Flavor::ALL
            .into_iter()
            .enumerate()
            .map(|(i, flavor)| {
                let chosen = self.flavor == flavor;
                div()
                    .id(("flavor", i))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(chosen, |s| s.bg(rgb(p.surface)))
                    .hover(move |s| s.bg(rgb(hover)))
                    .child(
                        div()
                            .w(px(12.))
                            .h(px(12.))
                            .rounded_md()
                            .bg(rgb(flavor.palette().accent)),
                    )
                    .child(flavor.name())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.flavor = flavor;
                        flavor.apply(this.accent, Some(window), cx);
                        if let Err(err) = flavor.save() {
                            this.status = err;
                        }
                        cx.notify();
                    }))
            })
            .collect::<Vec<_>>();
        let accents = appearance::ACCENTS
            .iter()
            .enumerate()
            .map(|(i, (name, _))| {
                let color = self.flavor.accent(i);
                let chosen = self.accent == i;
                div()
                    .id(("accent", i))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(chosen, |s| s.bg(rgb(p.surface)))
                    .hover(move |s| s.bg(rgb(hover)))
                    .child(div().w(px(12.)).h(px(12.)).rounded_md().bg(rgb(color)))
                    .child(*name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.accent = i;
                        this.flavor.apply(i, Some(window), cx);
                        if let Err(err) = appearance::save_accent(i) {
                            this.status = err;
                        }
                        cx.notify();
                    }))
            })
            .collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .py_2()
            .text_sm()
            .bg(rgb(p.mantle))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(img(BRAND_ICON).size(px(24.)))
                            .child(div().font_weight(FontWeight::SEMIBOLD).child("Fynix")),
                    )
                    .when(!context_mode(), |s| {
                        s.child(Self::button(
                            "desktop-settings",
                            "Desktop settings",
                            cx,
                            |this, window, cx| {
                                this.settings_page = true;
                                this.settings_focus.focus(window);
                                cx.notify();
                            },
                        ))
                    })
                    .child(Self::button(
                        "refresh",
                        "Refresh index",
                        cx,
                        |this, _, cx| {
                            let q = this.input.read(cx).value().to_string();
                            this.query(q, true, cx);
                        },
                    )),
            )
            .child(div().flex().flex_wrap().gap_1().children(themes))
            .child(div().flex().flex_wrap().gap_1().children(accents))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(rgb(p.subtext))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(self.status.clone()),
                    )
                    .child(Self::button("quit", "Quit", cx, Self::quit)),
            )
    }
}

const ROW_HEIGHT: f32 = 48.;
const BAR_HEIGHT: f32 = 52.;

impl Render for Launcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.flavor.palette();
        let query = self.input.read(cx).value();
        let generation = self.generation;
        let show_results = !query.trim().is_empty() && !self.show_themes;
        let has_results = !self.results.is_empty();
        let row_tint = if self.flavor == Flavor::Latte {
            p.mantle
        } else {
            p.surface
        };
        let (gutter, gap, kind_width) = (px(16.), px(12.), px(40.));
        let text_width =
            (window.viewport_size().width - gutter * 2. - gap - kind_width).max(px(0.));
        let rows = self
            .results
            .iter()
            .enumerate()
            .map(|(i, hit)| {
                let launch_hit = hit.clone();
                let selected = self.selected == i;
                let location = if hit.kind == Kind::Web {
                    hit.path.display().to_string()
                } else {
                    display_location(hit.path.parent().unwrap_or(&hit.path))
                };
                div()
                    .id(("result", i))
                    .relative()
                    .flex()
                    .items_center()
                    .gap(gap)
                    .px(gutter)
                    .h(px(ROW_HEIGHT))
                    .rounded(px(8.))
                    .when(selected, |s| {
                        s.bg(rgb(row_tint)).child(
                            div()
                                .absolute()
                                .left_1()
                                .top_2()
                                .bottom_2()
                                .w(px(2.))
                                .rounded_sm()
                                .bg(rgb(self.flavor.accent(self.accent))),
                        )
                    })
                    .hover(move |s| s.bg(rgb(row_tint)))
                    .cursor_pointer()
                    .child(
                        div()
                            .w(text_width)
                            .flex_none()
                            .child(
                                div()
                                    .w_full()
                                    .text_size(px(16.))
                                    .line_height(px(21.))
                                    .truncate()
                                    .child(hit.name.clone()),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_size(px(13.))
                                    .line_height(px(18.))
                                    .text_color(rgb(p.subtext))
                                    .truncate()
                                    .child(location),
                            ),
                    )
                    .child(
                        div()
                            .w(kind_width)
                            .flex_none()
                            .text_right()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .text_color(rgb(p.subtext))
                            .child(hit.kind.label()),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.generation == generation
                            && !this.pending
                            && !this.show_themes
                            && this
                                .results
                                .get(i)
                                .is_some_and(|hit| hit.path == launch_hit.path)
                        {
                            this.selected = i;
                            this.launch(launch_hit.clone(), window, cx);
                        }
                    }))
            })
            .collect::<Vec<_>>();
        let notice = if web::Provider::parse(&query).is_some() {
            self.status.clone()
        } else if !self.indexed {
            self.index_status.clone()
        } else if self.pending {
            "Searching…".into()
        } else {
            "No matches. Try a shorter name.".into()
        };
        let list_cap = window.display(cx).map_or(px(ROW_HEIGHT * 8.), |display| {
            (display.bounds().size.height * 0.65 - px(110.))
                .clamp(px(ROW_HEIGHT * 2.), px(ROW_HEIGHT * 8.))
        });
        // Grow downward from a fixed top edge, so keep the expanded window above the taskbar.
        let list_cap = native::work_area_bottom(window).map_or(list_cap, |bottom| {
            list_cap
                .min((px(bottom) - window.bounds().origin.y - px(110.)).max(px(ROW_HEIGHT * 2.)))
        });

        // The large input supplies its own 16 px inset, matching the result gutter.
        let bar = div()
            .flex()
            .items_center()
            .h(px(BAR_HEIGHT))
            .pr_2()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(!self.show_themes, |bar| {
                        bar.child(
                            Input::new(&self.input)
                                .large()
                                .appearance(false)
                                .text_size(px(18.))
                                .line_height(px(24.)),
                        )
                    })
                    .when(self.show_themes, |bar| {
                        bar.child(div().pl_4().font_weight(FontWeight::SEMIBOLD).child(
                            if self.settings_page {
                                "Desktop settings"
                            } else {
                                "Settings"
                            },
                        ))
                    }),
            )
            .child(Self::button(
                "options",
                if self.show_themes { "Done" } else { "Settings" },
                cx,
                Self::toggle_options,
            ));

        let action_target = self.selected_action_target();
        if self.actions_open
            && self.action_target.as_ref()
                != action_target
                    .as_ref()
                    .map(|target| (self.generation, target.clone()))
                    .as_ref()
        {
            self.actions_open = false;
        }
        let output = div()
            .border_t_1()
            .border_color(rgb(p.surface1))
            .when(!has_results && self.launch_error.is_none(), |s| {
                s.child(
                    div()
                        .px_4()
                        .py_2()
                        .text_sm()
                        .text_color(rgb(p.subtext))
                        .child(notice),
                )
            })
            .when(
                has_results && self.preview.is_none() && !self.actions_open,
                |s| {
                    s.child(
                        div()
                            .id("results")
                            .max_h(list_cap)
                            .overflow_y_scroll()
                            .track_scroll(&self.results_scroll)
                            .children(rows),
                    )
                },
            )
            .when(self.actions_open, |s| {
                s.when_some(action_target.as_ref(), |s, target| {
                    s.child(
                        div()
                            .px_4()
                            .py_2()
                            .text_sm()
                            .text_color(rgb(p.subtext))
                            .child("Actions · Up/Down to select · Enter to run · Esc to return")
                            .child(Self::button(
                                "close-actions",
                                "Back · Ctrl+K",
                                cx,
                                Self::toggle_actions,
                            )),
                    )
                    .child(
                        div()
                            .id("actions-list")
                            .max_h(list_cap)
                            .overflow_y_scroll()
                            .track_scroll(&self.actions_scroll)
                            .children(actions::available(target).iter().copied().enumerate().map(
                                |(i, action)| {
                                    let expected = target.clone();
                                    div()
                                        .id(("context-action", i))
                                        .h(px(ROW_HEIGHT))
                                        .px_4()
                                        .flex()
                                        .items_center()
                                        .when(self.action_selected == i, |s| s.bg(rgb(row_tint)))
                                        .hover(move |s| s.bg(rgb(row_tint)))
                                        .cursor_pointer()
                                        .child(action.label(target))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if this.actions_open
                                                && this.generation == generation
                                                && this.selected_action_target().as_ref()
                                                    == Some(&expected)
                                            {
                                                this.perform_action(action, window, cx);
                                            }
                                        }))
                                },
                            )),
                    )
                })
            })
            .when_some(self.preview.clone(), |s, preview| {
                s.child(
                    div()
                        .id("preview-text")
                        .max_h(list_cap)
                        .overflow_y_scroll()
                        .px_3()
                        .py_2()
                        .text_sm()
                        .child(preview),
                )
            })
            .when_some(self.launch_error.clone(), |s, error| {
                s.child(
                    div()
                        .px_3()
                        .py_2()
                        .text_sm()
                        .text_color(rgb(p.red))
                        .child(error),
                )
            })
            .when(has_results && !self.actions_open, |s| {
                s.child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_1()
                        .px_2()
                        .py_1()
                        .border_t_1()
                        .border_color(rgb(p.surface1))
                        .pl_4()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(13.))
                                .line_height(px(18.))
                                .text_color(rgb(p.subtext))
                                .child(self.status.clone()),
                        )
                        .child(Self::button(
                            "actions",
                            if self.actions_open {
                                "Back · Ctrl+K"
                            } else {
                                "Actions · Ctrl+K"
                            },
                            cx,
                            Self::toggle_actions,
                        ))
                        .child(Self::button(
                            "open",
                            if self.launching { "Opening…" } else { "Open" },
                            cx,
                            Self::enter,
                        ))
                        .when(
                            self.results
                                .get(self.selected)
                                .is_some_and(|hit| hit.kind != Kind::Web),
                            |s| {
                                s.child(Self::button(
                                    "preview",
                                    if self.preview.is_some() {
                                        "Back"
                                    } else {
                                        "Preview"
                                    },
                                    cx,
                                    |this, _, cx| {
                                        this.actions_open = false;
                                        this.preview_selected(cx);
                                    },
                                ))
                                .child(Self::button(
                                    "reveal",
                                    "Reveal",
                                    cx,
                                    |this, _, cx| this.reveal_selected(cx),
                                ))
                            },
                        )
                        .child(Self::button("copy", "Copy", cx, |this, _, cx| {
                            this.copy_selected(cx)
                        })),
                )
            });

        let resize_view = cx.weak_entity();
        div()
            .size_full()
            .overflow_hidden()
            .bg(rgb(p.base))
            .text_color(rgb(p.text))
            .track_focus(&self.settings_focus)
            .capture_key_down(cx.listener(Self::key))
            .capture_action(
                cx.listener(|this, _: &gpui_component::input::Enter, window, cx| {
                    this.capture_panel_key("enter", window, cx)
                }),
            )
            .capture_action(
                cx.listener(|this, _: &gpui_component::input::MoveUp, window, cx| {
                    this.capture_panel_key("up", window, cx)
                }),
            )
            .capture_action(
                cx.listener(|this, _: &gpui_component::input::MoveDown, window, cx| {
                    this.capture_panel_key("down", window, cx)
                }),
            )
            .capture_action(
                cx.listener(|this, _: &gpui_component::input::Escape, window, cx| {
                    this.capture_panel_key("escape", window, cx)
                }),
            )
            .on_children_prepainted(move |children, window, cx| {
                let Some(content) = children.first() else {
                    return;
                };
                let viewport = window.viewport_size();
                let target = motion::Point2 {
                    x: f32::from(viewport.width),
                    y: f32::from(content.size.height),
                };
                let now = Instant::now();
                let Ok((next, active, epoch)) = resize_view.update(cx, |this, _| {
                    let previous = this.resize_motion.target();
                    let reduced_motion = native::reduced_motion();
                    if (previous.x - target.x).abs() >= 1.0 || (previous.y - target.y).abs() >= 1.0
                    {
                        this.resize_motion.retarget(
                            now,
                            target,
                            Duration::from_millis(180),
                            reduced_motion,
                        );
                    }
                    if reduced_motion {
                        this.resize_motion.snap_to(target, now);
                    }
                    let (next, active) = this.resize_motion.advance(now);
                    (next, active, this.visibility_epoch)
                }) else {
                    return;
                };
                if (f32::from(viewport.width) - next.x.round()).abs() >= 0.5
                    || (f32::from(viewport.height) - next.y.round()).abs() >= 0.5
                {
                    let view = resize_view.clone();
                    window.defer(cx, move |window, cx| {
                        if view
                            .update(cx, |this, _| this.visibility_epoch == epoch)
                            .unwrap_or(false)
                        {
                            window.resize(size(px(next.x.round()), px(next.y.round())));
                        }
                    });
                }
                if active {
                    window.request_animation_frame();
                }
            })
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .child(bar)
                    .when(self.show_themes, |s| {
                        s.child(
                            div()
                                .border_t_1()
                                .border_color(rgb(p.surface1))
                                .when(self.settings_page, |s| {
                                    s.child(self.desktop_settings(list_cap, cx))
                                })
                                .when(!self.settings_page, |s| s.child(self.options(cx))),
                        )
                    })
                    .when(show_results, |s| s.child(output)),
            )
    }
}
#[cfg(test)]
mod tests {
    use super::display_location;
    use std::path::{Component, PathBuf};

    #[test]
    fn deep_locations_keep_the_root_and_last_folders() {
        let root = std::env::temp_dir();
        let path = root.join("one").join("two").join("project").join("docs");
        let root_prefix: PathBuf = root
            .components()
            .take_while(|part| matches!(part, Component::RootDir | Component::Prefix(_)))
            .collect();
        let expected = root_prefix.join("…").join("project").join("docs");
        assert_eq!(display_location(&path), expected.display().to_string());
    }
}

fn context_mode() -> bool {
    std::env::args_os().any(|a| a == "--context")
}

fn main() {
    // Diagnostic entry point exercises exactly the same shell implementation as the UI.
    let mut args = std::env::args_os().skip(1);
    if let Some(flag) = args.next() {
        if flag == "--open" {
            let result = args
                .next()
                .ok_or_else(|| "Expected a path".to_string())
                .and_then(|p| native::open(std::path::Path::new(&p)));
            std::process::exit(if result.is_ok() { 0 } else { 1 });
        }
    }
    let startup = std::env::args_os().any(|a| a == "--startup") && !context_mode();
    let _instance = if context_mode() {
        None
    } else {
        let Some(instance) = native::single_instance() else {
            if !startup {
                native::wake();
            }
            return;
        };
        Some(instance)
    };
    Application::new()
        .with_assets(BrandAssets)
        .run(move |cx: &mut App| {
            gpui_component::init(cx);
            Flavor::load().apply(appearance::load_accent(), None, cx);
            let mut bounds = Bounds::centered(None, size(px(580.), px(BAR_HEIGHT)), cx);
            if let Some(display) = cx.primary_display() {
                let screen = display.bounds();
                bounds.size.width = bounds.size.width.min(screen.size.width - px(24.));
                bounds.origin.x = screen.center().x - bounds.size.width / 2.;
                bounds.origin.y = screen.top() + screen.size.height * 0.24;
            }
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: None,
                    is_resizable: false,
                    show: !startup,
                    focus: !startup,
                    ..Default::default()
                },
                |window, cx| {
                    window.set_window_title("Fynix");
                    let view = cx.new(|cx| Launcher::new(window, cx));
                    cx.new(|cx| Root::new(view, window, cx))
                },
            )
            .expect("Unable to open GPUI launcher");
            if !startup {
                cx.activate(true);
            }
        });
}
