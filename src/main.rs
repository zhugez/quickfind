#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod native;
mod worker;
mod web;
use gpui::{prelude::*, *};
use gpui_component::{input::{Input, InputEvent, InputState}, Root, Theme, ThemeMode};
use quickfind_core::{Entry, Kind};
use std::sync::mpsc;
use worker::{Reply, Request};

struct Launcher {
    input: Entity<InputState>,
    tx: mpsc::Sender<Request>,
    generation: u64,
    results: Vec<Entry>,
    selected: usize,
    status: String,
    pending: bool,
    indexed: bool,
    dark: bool,
    online_submitted: bool,
    index_status: String,
    _subscription: Subscription,
}
impl Launcher {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find files, folders, applications…"));
        let (tx, rx) = worker::start();
        let subscription = cx.subscribe_in(&input, window, |this, state, event: &InputEvent, window, cx| {
            match event {
                InputEvent::Change => this.query(state.read(cx).value().to_string(), false, cx),
                InputEvent::PressEnter { .. } => this.enter(window, cx),
                _ => {}
            }
        });
        cx.spawn(async move |this, cx| {
            while let Ok(reply) = rx.recv().await {
                if this.update(cx, |this, cx| {
                    match reply {
                        Reply::Indexed { count, skipped, capped } => {
                            this.indexed = true;
                            this.index_status = format!("{count} items indexed{}{}", if capped { " · limit reached" } else { "" }, if skipped > 0 { " · some paths skipped" } else { "" });
                            if web::Provider::parse(&this.input.read(cx).value().to_string()).is_none() { this.status = this.index_status.clone(); }
                        }
                        Reply::Hits { id, hits } if id == this.generation => { this.results = hits; this.selected = 0; this.pending = false; this.status = if this.online_submitted { format!("{} web results · Enter to open", this.results.len()) } else { this.index_status.clone() }; }
                        Reply::WebError { id, message } if id == this.generation => { this.pending = false; this.status = message; this.online_submitted = false; }
                        _ => {}
                    }
                    cx.notify();
                }).is_err() { break; }
            }
        }).detach();
        let hotkeys = native::start();
        cx.spawn_in(window, async move |this, cx| {
            while hotkeys.recv().await.is_ok() {
                if this.update_in(cx, |this, window, cx| {
                    native::restore(window);
                    this.input.update(cx, |input, cx| input.focus(window, cx));
                    cx.notify();
                }).is_err() { break; }
            }
        }).detach();
        let mut this = Self { input, tx, generation: 0, results: vec![], selected: 0, status: "Indexing your folders…".into(), pending: true, indexed: false, dark: true, online_submitted: false, index_status: "Indexing your folders…".into(), _subscription: subscription };
        this.query(String::new(), false, cx);
        this.input.update(cx, |input, cx| input.focus(window, cx));
        this
    }
    fn query(&mut self, query: String, rebuild: bool, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = true;
        self.online_submitted = false;
        self.results.clear(); // Never execute a stale result while the new query is pending.
        self.selected = 0;
        if rebuild { self.indexed = false; self.status = "Refreshing index…".into(); }
        if !rebuild && web::Provider::parse(&query).is_some() { self.pending = false; self.status = "Web search: press Enter to submit (sends query to provider).".into(); cx.notify(); return; }
        if self.tx.send(Request { id: self.generation, query, rebuild, web: None }).is_err() { self.status = "Search worker stopped. Restart the app.".into(); self.pending = false; }
        cx.notify();
    }
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.input.read(cx).value().to_string();
        if let Some((provider, query)) = web::Provider::parse(&q) {
            if !self.online_submitted {
                self.online_submitted = true;
                self.pending = true;
                self.status = "Searching web…".into();
                if !worker::submit_web(self.generation, provider, query.to_owned(), self.tx.clone()) {
                    self.pending = false; self.online_submitted = false; self.status = "Search worker stopped.".into();
                }
                cx.notify(); return;
            }
        }
        self.open_selected(window, cx);
    }
    fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending { return; }
        if let Some(hit) = self.results.get(self.selected) {
            match if hit.kind == Kind::Web { native::open_web(&hit.path.to_string_lossy()) } else { native::open(&hit.path) } {
                Ok(()) => window.minimize_window(),
                Err(err) => { self.status = err; cx.notify(); }
            }
        }
    }
    fn reveal_selected(&mut self, cx: &mut Context<Self>) {
        if self.pending { return; }
        if let Some(hit) = self.results.get(self.selected).filter(|hit| hit.kind != Kind::Web) {
            if let Err(err) = native::reveal(&hit.path) { self.status = err; cx.notify(); }
        }
    }
    fn copy_selected(&mut self, cx: &mut Context<Self>) {
        if self.pending { return; }
        if let Some(hit) = self.results.get(self.selected) {
            cx.write_to_clipboard(ClipboardItem::new_string(hit.path.to_string_lossy().into_owned()));
            self.status = "Copied path or URL.".into(); cx.notify();
        }
    }
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Leave text editing and IME composition to the real GPUI input component.
        if event.keystroke.is_ime_in_progress() { return; }
        match event.keystroke.key.as_str() {
            "up" => { self.selected = self.selected.saturating_sub(1); }
            "down" => { self.selected = (self.selected + 1).min(self.results.len().saturating_sub(1)); }
            "escape" => window.minimize_window(),
            _ => return,
        }
        cx.stop_propagation(); cx.notify();
    }
    fn button(&self, id: &'static str, label: &'static str, cx: &Context<Self>, action: fn(&mut Self, &mut Window, &mut Context<Self>)) -> impl IntoElement {
        div().id(id).px_2().py_1().rounded_md().cursor_pointer().text_xs()
            .hover(|s| s.bg(rgb(0x343944))).child(label)
            .on_click(cx.listener(move |this, _, window, cx| action(this, window, cx)))
    }
}
impl Render for Launcher {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (bg, fg, muted, border, active, chip, hover) = if self.dark {
            (0x17191e, 0xf1f3f7, 0xa1a7b2, 0x343944, 0x30384b, 0x262b35, 0x252a32)
        } else { (0xf8f9fc, 0x242933, 0x626a79, 0xd8dce5, 0xdce7ff, 0xe9edf5, 0xe6ebf2) };
        let rows = self.results.iter().enumerate().map(|(i, hit)| {
            let path = hit.path.display().to_string();
            let selected = self.selected == i;
            let accent = match hit.kind { Kind::App => 0x8aa7f7, Kind::Folder => 0xe1b05e, Kind::File => 0x9aa6b7, Kind::Web => 0xa78bfa };
            div().id(("result", i)).flex().items_center().gap_3().px_3().py_2().h(px(43.)).rounded_md()
                .when(selected, |s| s.bg(rgb(active))).hover(|s| s.bg(rgb(hover))).cursor_pointer()
                .child(div().flex().items_center().justify_center().w(px(42.)).h(px(30.)).rounded_md().bg(rgb(chip)).text_xs().text_color(rgb(accent)).child(hit.kind.label()))
                .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.))
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).truncate().child(hit.name.clone()))
                    .child(div().text_xs().text_color(rgb(muted)).truncate().child(path)))
                .when(selected, |s| s.child(div().text_xs().text_color(rgb(muted)).child("↵")))
                .on_click(cx.listener(move |this, _, window, cx| { this.selected = i; this.open_selected(window, cx); }))
        }).collect::<Vec<_>>();
        let empty = if !self.indexed { "Building local index…" } else if self.pending { "Searching…" } else if web::Provider::parse(&self.input.read(cx).value().to_string()).is_some() { "Press Enter to search the web. Results open in your browser." } else { "No matching files or applications." };
        div().size_full().bg(rgb(bg)).text_color(rgb(fg)).flex().flex_col().p_3().gap_2()
            .capture_key_down(cx.listener(Self::key))
            .child(div().flex().items_center().justify_between().text_xs().text_color(rgb(muted))
                .child("QUICKFIND / PREVIEW")
                .child(div().flex().gap_1()
                    .child(self.button("theme", if self.dark { "Light" } else { "Dark" }, cx, |this, window, cx| {
                        this.dark = !this.dark; Theme::change(if this.dark { ThemeMode::Dark } else { ThemeMode::Light }, Some(window), cx); cx.notify();
                    }))
                    .child(self.button("refresh", "Refresh", cx, |this, _, cx| { let q = this.input.read(cx).value().to_string(); this.query(q, true, cx); }))
                    .child(self.button("quit", "Quit", cx, |_, _, cx| cx.quit()))))
            .child(div().w_full().child(Input::new(&self.input)))
            .child(div().text_xs().text_color(rgb(muted)).px_1().child("ext:pdf · path:projects · app: terminal · exa: rust"))
            .child(div().flex_1().flex().flex_col().gap_1().overflow_hidden().when(rows.is_empty(), |s| s.child(div().p_4().text_sm().text_color(rgb(muted)).child(empty))).children(rows))
            .child(div().border_t_1().border_color(rgb(border)).pt_2().flex().items_center().justify_between().gap_2().text_xs().text_color(rgb(muted))
                .child(div().flex_1().truncate().child(self.status.clone()))
                .child(self.button("copy", "Copy", cx, |this, _, cx| this.copy_selected(cx)))
                .child(self.button("reveal", "Reveal", cx, |this, _, cx| this.reveal_selected(cx)))
                .child("↑ ↓ Select · ↵ Open · Esc Hide"))
    }
}
fn main() {
    Application::new().run(|cx: &mut App| {
        gpui_component::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        let bounds = Bounds::centered(None, size(px(650.), px(480.)), cx);
        cx.open_window(WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), titlebar: None, is_resizable: false, ..Default::default() }, |window, cx| {
            window.set_window_title("QuickFind Preview");
            let view = cx.new(|cx| Launcher::new(window, cx));
            cx.new(|cx| Root::new(view, window, cx))
        }).expect("Unable to open GPUI launcher");
        cx.activate(true);
    });
}
