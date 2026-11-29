#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod native;
mod worker;
mod web;
mod appearance;
use appearance::Flavor;
use gpui::{prelude::*, *};
use gpui_component::{input::{Input, InputEvent, InputState}, Root};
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
    flavor: Flavor,
    accent: usize,
    show_themes: bool,
    preview: Option<String>,
    launching: bool,
    launch_error: Option<String>,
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
                        Reply::Hits { id, hits } if id == this.generation => { let previous=this.results.get(this.selected).map(|e|e.path.clone());
                            this.results = hits; this.preview=None; this.selected = previous.and_then(|p|this.results.iter().position(|e|e.path==p)).unwrap_or(0); this.pending = false; this.status = if this.online_submitted { format!("{} web results · Enter to open", this.results.len()) } else { this.index_status.clone() }; }
                        Reply::WebError { id, message } if id == this.generation => { this.pending = false; this.status = message; this.online_submitted = false; }
                        _ => {}
                    }
                    cx.notify();
                }).is_err() { break; }
            }
        }).detach();
        let hotkeys = if std::env::args_os().any(|a|a=="--context") { async_channel::bounded::<()>(1).1 } else { native::start() };
        cx.spawn_in(window, async move |this, cx| {
            while hotkeys.recv().await.is_ok() {
                if this.update_in(cx, |this, window, cx| {
                    native::restore(window);
                    this.input.update(cx, |input, cx| input.focus(window, cx));
                    cx.notify();
                }).is_err() { break; }
            }
        }).detach();
        let mut this = Self { input, tx, generation: 0, results: vec![], selected: 0, status: "Indexing your folders…".into(), pending: true, indexed: false, flavor: Flavor::load(), accent: appearance::load_accent(), show_themes: false, preview: None, launching: false, launch_error: None, online_submitted: false, index_status: "Indexing your folders…".into(), _subscription: subscription };
        this.query(String::new(), false, cx);
        this.input.update(cx, |input, cx| input.focus(window, cx));
        this
    }
    fn query(&mut self, query: String, rebuild: bool, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = true;
        self.online_submitted = false;
        self.preview = None;
        self.launch_error = None;
        self.results.clear(); // Never execute a stale result while the new query is pending.
        self.selected = 0;
        if rebuild { self.indexed = false; self.status = "Refreshing index…".into(); }
        if !rebuild && web::Provider::parse(&query).is_some() { self.pending = false; self.status = "Web search: press Enter to submit (sends query to provider).".into(); cx.notify(); return; }
        if self.tx.send(Request { id: self.generation, query, rebuild, web: None }).is_err() { self.status = "Search worker stopped. Restart the app.".into(); self.pending = false; }
        cx.notify();
    }
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_themes || self.launching { return; }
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
        let raw=q.trim().trim_matches('"');
        let path=std::path::PathBuf::from(raw);
        if path.is_absolute(){self.launch(Entry::new(path,Kind::File),window,cx);return;}
        self.open_selected(window, cx);
    }
    fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.launching || self.show_themes { return; }
        if self.pending {self.launch_error=Some("Search is still running. Press Enter when results appear.".into());cx.notify();return;}
        if let Some(hit)=self.results.get(self.selected).cloned(){self.launch(hit,window,cx);}
        else {self.launch_error=Some("No result to open. Try a file name or paste its full path.".into());cx.notify();}
    }
    fn launch(&mut self, hit:Entry, window:&mut Window, cx:&mut Context<Self>){
        if self.launching{return;}
        self.launching=true;self.launch_error=None;
        let generation=self.generation;
        let(tx,rx)=async_channel::bounded(1);
        let spawned=std::thread::Builder::new().name("quickfind-shell".into()).spawn(move||{
            let result=if hit.kind==Kind::Web{native::open_web(&hit.path.to_string_lossy())}else{native::open(&hit.path)};
            let _=tx.send_blocking(result);
        });
        if let Err(e)=spawned{self.launching=false;self.launch_error=Some(format!("Could not start launch worker: {e}"));cx.notify();return;}
        cx.spawn_in(window,async move|this,cx|{
            let result=rx.recv().await.unwrap_or_else(|_|Err("Launch worker stopped unexpectedly.".into()));
            let _=this.update_in(cx,|this,window,cx|{
                this.launching=false;
                match result{
                    Ok(())=>{this.status="Opened.".into();if this.generation==generation{
                        if std::env::args_os().any(|a|a=="--context"){cx.quit();}else{window.minimize_window();}
                    }},
                    Err(err)=>{this.launch_error=Some(err);}
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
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
    fn preview_selected(&mut self,cx:&mut Context<Self>){
        if self.pending||self.show_themes{return;}
        if self.preview.is_some(){self.preview=None;cx.notify();return;}
        if let Some(hit)=self.results.get(self.selected).filter(|h|h.kind!=Kind::Web){
            let path=hit.path.clone();let id=self.generation;let selected=self.selected;
            self.preview=Some("Loading preview…".into());cx.notify();
            cx.spawn(async move |this,cx|{
                let value=cx.background_executor().spawn(async move{quickfind_core::preview::read(&path).unwrap_or_else(|e|format!("Preview unavailable: {e}"))}).await;
                let _=this.update(cx,|this,cx|{if this.generation==id&&this.selected==selected&&this.preview.is_some(){this.preview=Some(value);cx.notify();}});
            }).detach();
        }
    }
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Leave text editing and IME composition to the real GPUI input component.
        if event.keystroke.is_ime_in_progress() { return; }
        match event.keystroke.key.as_str() {
            "enter" => { self.enter(window,cx); }
            "up" => { self.preview=None; self.selected = self.selected.saturating_sub(1); }
            "down" => { self.preview=None; self.selected = (self.selected + 1).min(self.results.len().saturating_sub(1)); }
            "escape" => { if self.preview.is_some(){self.preview=None;}else if self.show_themes { self.show_themes=false; } else if std::env::args_os().any(|a|a=="--context"){cx.quit();}else { window.minimize_window(); } },
            _ => return,
        }
        cx.stop_propagation(); cx.notify();
    }
    fn button(&self, id: &'static str, label: &'static str, cx: &Context<Self>, action: fn(&mut Self, &mut Window, &mut Context<Self>)) -> impl IntoElement {
        let hover = self.flavor.palette().surface;
        div().id(id).px_2().py_1().rounded_md().cursor_pointer().text_xs()
            .hover(move |s| s.bg(rgb(hover))).child(label)
            .on_click(cx.listener(move |this, _, window, cx| action(this, window, cx)))
    }
}
impl Render for Launcher {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.flavor.palette();
        let (bg,fg,muted,border,active,hover)=(p.base,p.text,p.subtext,p.surface1,p.surface,p.surface);
        let themes = Flavor::ALL.into_iter().enumerate().map(|(i, flavor)| {
            let chosen = self.flavor == flavor;
            div().id(("flavor",i)).flex().items_center().gap_2().px_2().py_1().rounded_md().cursor_pointer()
                .when(chosen, |s|s.bg(rgb(p.surface)))
                .hover(move |s|s.bg(rgb(p.surface1)))
                .child(div().w(px(12.)).h(px(12.)).rounded_md().bg(rgb(flavor.palette().accent)))
                .child(flavor.name())
                .on_click(cx.listener(move |this,_,window,cx|{
                    this.flavor=flavor;
                    flavor.apply(this.accent,Some(window),cx);
                    if let Err(err)=flavor.save(){this.status=err;}
                    cx.notify();
                }))
        }).collect::<Vec<_>>();
        let accents = appearance::ACCENTS.iter().enumerate().map(|(i,(name,_))| {
            let color=self.flavor.accent(i); let chosen=self.accent==i;
            div().id(("accent",i)).flex().items_center().gap_2().px_2().py_2().rounded_md().cursor_pointer()
                .when(chosen,|s|s.bg(rgb(p.surface))).hover(move |s|s.bg(rgb(p.surface1)))
                .child(div().w(px(12.)).h(px(12.)).rounded_md().bg(rgb(color)))
                .child(*name)
                .on_click(cx.listener(move |this,_,window,cx|{
                    this.accent=i;this.flavor.apply(i,Some(window),cx);
                    if let Err(err)=appearance::save_accent(i){this.status=err;}cx.notify();
                }))
        }).collect::<Vec<_>>();
        let rows = self.results.iter().enumerate().map(|(i, hit)| {
            let launch_hit=hit.clone();
            let path = hit.path.display().to_string();
            let selected = self.selected == i;
            let accent = if selected { self.flavor.accent(self.accent) } else { p.subtext };
            div().id(("result", i)).flex().items_center().gap_3().px_3().py_2().h(px(44.)).rounded_md()
                .when(selected, |s| s.bg(rgb(active))).hover(|s| s.bg(rgb(hover))).cursor_pointer()
                .child(div().flex().items_center().justify_center().w(px(36.)).h(px(26.)).text_xs().text_color(rgb(accent)).child(hit.kind.label()))
                .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.))
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).truncate().child(hit.name.clone()))
                    .child(div().text_xs().text_color(rgb(muted)).truncate().child(path)))
                .when(selected, |s| s.child(div().text_xs().text_color(rgb(muted)).child("↵")))
                .on_click(cx.listener(move |this, _, window, cx| { if !this.pending&&!this.show_themes{this.selected=i; this.launch(launch_hit.clone(),window,cx);} }))
        }).collect::<Vec<_>>();
        let empty = if !self.indexed { "Building local index…" } else if self.pending { "Searching…" } else if web::Provider::parse(&self.input.read(cx).value().to_string()).is_some() { "Press Enter to search the web. Results open in your browser." } else { "No matches. Try a shorter name or remove a filter." };
        div().size_full().bg(rgb(bg)).text_color(rgb(fg)).flex().flex_col().p_3().gap_2()
            .capture_key_down(cx.listener(Self::key))
            .child(div().flex().items_center().justify_between().text_xs().text_color(rgb(muted))
                .child(div().font_weight(FontWeight::MEDIUM).text_color(rgb(fg)).child("QuickFind"))
                .child(div().flex().gap_1()
                    .child(self.button("theme", self.flavor.name(), cx, |this, _, cx| { this.show_themes=!this.show_themes;cx.notify(); }))
                    .child(self.button("refresh", "Refresh", cx, |this, _, cx| { let q = this.input.read(cx).value().to_string(); this.query(q, true, cx); }))
                    .child(self.button("quit", "Quit", cx, |_, _, cx| cx.quit()))))
            .child(div().w_full().child(Input::new(&self.input)))
            .when(self.show_themes, |s|s.child(div().flex_1().flex().flex_col().gap_3().p_3().bg(rgb(p.mantle)).rounded_md()
                .child(div().text_lg().font_weight(FontWeight::MEDIUM).child("Appearance"))
                .child(div().text_sm().text_color(rgb(muted)).child("Catppuccin flavor"))
                .child(div().flex().gap_2().children(themes))
                .child(div().text_sm().text_color(rgb(muted)).child("Accent color"))
                .child(div().flex().flex_wrap().gap_2().text_sm().children(accents))
                .child(self.button("done","Done",cx,|this,window,cx|{this.show_themes=false;this.input.update(cx,|input,cx|input.focus(window,cx));cx.notify();}))))
            .when(!self.show_themes && self.preview.is_none(), |s|s.child(div().text_xs().text_color(rgb(muted)).px_1().child("ext:pdf · path:projects · app: terminal · exa: rust"))
            .child(div().flex_1().flex().flex_col().gap_1().overflow_hidden().when(rows.is_empty(), |s| s.child(div().p_4().text_sm().text_color(rgb(muted)).child(empty))).children(rows)))
            .when(!self.show_themes&&self.preview.is_some(),|s|s.child(div().flex_1().overflow_hidden().p_3().bg(rgb(p.mantle)).rounded_md().text_sm().child(self.preview.clone().unwrap_or_default())))
            .when(self.launch_error.is_some(),|s|s.child(div().p_2().rounded_md().bg(rgb(p.mantle)).text_sm().text_color(rgb(p.text)).child(self.launch_error.clone().unwrap_or_default())))
            .child(div().border_t_1().border_color(rgb(border)).pt_2().flex().items_center().justify_between().gap_2().text_xs().text_color(rgb(muted))
                .child(div().flex_1().truncate().child(self.status.clone()))
                .child(self.button("open",if self.launching{"Opening…"}else{"Open"},cx,|this,window,cx|this.enter(window,cx)))
                .child(self.button("preview","Preview",cx,|this,_,cx|this.preview_selected(cx)))
                .child(self.button("copy", "Copy", cx, |this, _, cx| this.copy_selected(cx)))
                .child(self.button("reveal", "Reveal", cx, |this, _, cx| this.reveal_selected(cx)))
                .child("↑ ↓ Select · ↵ Open · Esc Hide"))
    }
}
fn main() {
    // Diagnostic entry point exercises exactly the same shell implementation as the UI.
    let mut args=std::env::args_os().skip(1);
    if let Some(flag)=args.next(){if flag=="--open"{let result=args.next().ok_or_else(||"Expected a path".to_string()).and_then(|p|native::open(std::path::Path::new(&p)));std::process::exit(if result.is_ok(){0}else{1});}}
    let context_mode = std::env::args_os().any(|a|a=="--context");
    let _instance = if context_mode { None } else { let Some(instance)=native::single_instance() else { return; }; Some(instance) };
    Application::new().run(|cx: &mut App| {
        gpui_component::init(cx);
        Flavor::load().apply(appearance::load_accent(),None,cx);
        let bounds = Bounds::centered(None, size(px(650.), px(545.)), cx);
        cx.open_window(WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), titlebar: None, is_resizable: false, ..Default::default() }, |window, cx| {
            window.set_window_title("QuickFind Preview");
            let view = cx.new(|cx| Launcher::new(window, cx));
            cx.new(|cx| Root::new(view, window, cx))
        }).expect("Unable to open GPUI launcher");
        cx.activate(true);
    });
}
