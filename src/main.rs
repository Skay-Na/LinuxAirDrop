mod desktop;
mod discovery;
mod selection;
mod tray;
use desktop::notify;
mod engine;
use engine::{Notice, Peer, Session, Task};
use owly_airdrop::{
    driver::{
        receiver::{ReceiverEvent, Request},
        sender::Event as Update,
    },
    proto::{messages::Offer, sender::Outcome},
};
mod gtk;
use gtk::*;
use std::{
    cell::{Cell, OnceCell},
    ffi::CStr,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
const BUS: &CStr = c"org.kay.UbuntuAirDrop";
const PATH: &CStr = c"/org/kay/UbuntuAirDrop";
thread_local! {
static TX:OnceCell<Sender<Event>>=const{OnceCell::new()};
static STATE:Cell<&'static str>=const{Cell::new("off")};
}
enum Event {
    Action(usize),
    CancelSend(u64),
    Files(Vec<PathBuf>),
    Reply(usize, i32),
    Engine(u64, u64, Notice),
}
fn post(e: Event) {
    TX.with(|tx| {
        let _ = tx.get().unwrap().send(e);
    });
}
extern "C" fn action(_: P, d: P) {
    post(Event::Action(d as usize))
}
extern "C" fn hide(w: P, _: P, _: P) -> i32 {
    unsafe { gtk_widget_hide(w) };
    1
}
extern "C" fn reply(w: P, r: i32, _: P) {
    post(Event::Reply(w as usize, r))
}
extern "C" fn dropped(_: P, _: P, _: i32, _: i32, d: P, _: u32, _: u32, _: P) {
    unsafe {
        let uris = gtk_selection_data_get_uris(d);
        if uris.is_null() {
            return;
        }
        let mut files = vec![];
        let mut p = uris;
        while !(*p).is_null() {
            let s = g_filename_from_uri(*p, NIL, NIL);
            if !s.is_null() {
                files.push(selection::native_path(CStr::from_ptr(s)));
                g_free(s as P)
            }
            p = p.add(1)
        }
        g_strfreev(uris);
        post(Event::Files(files))
    }
}
extern "C" fn method(_: P, _: S, _: S, _: S, m: S, v: P, i: P, _: P) {
    unsafe {
        match string(m).as_str() {
            "Toggle" => post(Event::Action(1)),
            "ChooseFiles" => post(Event::Action(2)),
            "OpenFolder" => post(Event::Action(3)),
            "QueueFiles" => {
                let a = g_variant_get_child_value(v, 0);
                let mut files = vec![];
                for k in 0..g_variant_n_children(a) {
                    let f = g_variant_get_child_value(a, k);
                    files.push(PathBuf::from(string(g_variant_get_string(f, NIL))));
                    g_variant_unref(f)
                }
                g_variant_unref(a);
                post(Event::Files(files))
            }
            _ => post(Event::Action(0)),
        }
        g_dbus_method_invocation_return_value(i, NIL)
    }
}
extern "C" fn property(_: P, _: S, _: S, _: S, _: S, _: P, _: P) -> P {
    unsafe { g_variant_new_string(cs(STATE.get()).as_ptr()) }
}
fn bus() -> P {
    unsafe {
        let c = g_bus_get_sync(2, NIL, NIL);
        assert!(!c.is_null());
        let n=g_dbus_node_info_new_for_xml(c"<node><interface name='org.kay.UbuntuAirDrop'><method name='Toggle'/><method name='OpenFolder'/><method name='ShowDrop'><arg type='i' direction='in'/><arg type='i' direction='in'/></method><method name='ChooseFiles'/><method name='QueueFiles'><arg type='as' direction='in'/></method><property name='State' type='s' access='read'/></interface></node>".as_ptr(),NIL);
        let mut vt = [0usize; 11];
        vt[0] = method as P as usize;
        vt[1] = property as P as usize;
        assert_ne!(
            g_dbus_connection_register_object(
                c,
                PATH.as_ptr(),
                g_dbus_node_info_lookup_interface(n, BUS.as_ptr()),
                &vt,
                NIL,
                NIL,
                NIL
            ),
            0
        );
        g_bus_own_name_on_connection(c, BUS.as_ptr(), 0, NIL, NIL, NIL, NIL);
        c
    }
}
struct App {
    rx: Receiver<Event>,
    window: P,
    label: P,
    toggle: P,
    item: P,
    tray: tray::Tray,
    bus: P,
    targets: P,
    bar: P,
    cancel_button: P,
    banner: Option<desktop::Banner>,
    radio: Option<Session>,
    closing: Option<thread::JoinHandle<()>>,
    session: u64,
    op: u64,
    transfer: Option<u64>,
    files: Vec<selection::Selected>,
    devices: Vec<Peer>,
    buttons: Vec<P>,
    folder: String,
    host: String,
    request: Option<Request>,
    prompt: P,
    deadline: Option<Instant>,
    chooser: P,
    confirm: P,
}
fn connect(w: P, name: &CStr, f: P, d: usize) {
    unsafe {
        g_signal_connect_data(w, name.as_ptr(), f, d as P, NIL, 0);
    }
}
fn button(parent: P, s: &str, i: usize) -> P {
    unsafe {
        let b = gtk_button_new_with_label(cs(s).as_ptr());
        gtk_container_add(parent, b);
        connect(b, c"clicked", action as P, i);
        b
    }
}
impl App {
    fn new(rx: Receiver<Event>) -> Self {
        unsafe {
            let window = gtk_window_new(0);
            gtk_window_set_title(window, c"Linux AirDrop".as_ptr());
            gtk_window_set_default_size(window, 420, 260);
            let layout = gtk_box_new(1, 12);
            gtk_container_set_border_width(layout, 24);
            gtk_container_add(window, layout);
            let label = gtk_label_new(std::ptr::null());
            gtk_label_set_line_wrap(label, 1);
            gtk_label_set_max_width_chars(label, 48);
            gtk_container_add(layout, label);
            gtk_container_add(layout, gtk_label_new(cs("将文件拖到此窗口发送").as_ptr()));
            let targets = gtk_box_new(1, 6);
            gtk_container_add(layout, targets);
            let menu = gtk_menu_new();
            gtk_menu_attach_to_widget(menu, window, NIL);
            let mut toggle = NIL;
            let mut item = NIL;
            let bar = gtk_progress_bar_new();
            gtk_container_add(layout, bar);
            let cancel_button = button(layout, "停止搜索", 4);
            gtk_widget_set_no_show_all(bar, 1);
            gtk_widget_set_no_show_all(cancel_button, 1);
            for (i, s) in [
                (0, "显示主窗口"),
                (1, "开启 AirDrop"),
                (2, "选择文件发送…"),
                (3, "打开接收文件夹"),
                (5, "退出"),
            ] {
                let m = gtk_menu_item_new_with_label(cs(s).as_ptr());
                gtk_menu_shell_append(menu, m);
                connect(m, c"activate", action as P, i);
                if i > 0 && i < 5 {
                    let b = button(layout, s, i);
                    if i == 1 {
                        toggle = b;
                        item = m
                    }
                }
            }
            gtk_widget_show_all(menu);
            let tray = tray::Tray::new(menu);
            connect(window, c"delete-event", hide as P, 0);
            gtk_drag_dest_set(window, 7, NIL, 0, 1);
            gtk_drag_dest_add_uri_targets(window);
            connect(window, c"drag-data-received", dropped as P, 0);
            let dir = string(g_get_user_special_dir(2));
            let dir = if dir.is_empty() {
                format!("{}/Downloads", std::env::var("HOME").unwrap())
            } else {
                dir
            };
            let mut a = Self {
                rx,
                window,
                label,
                toggle,
                item,
                tray,
                bus: bus(),
                targets,
                bar,
                cancel_button,
                banner: None,
                radio: None,
                closing: None,
                session: 0,
                op: 0,
                transfer: None,
                files: vec![],
                devices: vec![],
                buttons: vec![],
                folder: format!("{dir}/AirDrop"),
                host: string(g_get_host_name()),
                request: None,
                prompt: NIL,
                deadline: None,
                chooser: NIL,
                confirm: NIL,
            };
            a.state("off", "AirDrop 已关闭");
            a
        }
    }
    fn show(&self) {
        unsafe {
            gtk_widget_show_all(self.window);
            gtk_window_present(self.window)
        }
    }
    fn label(&self, s: &str) {
        unsafe { gtk_label_set_text(self.label, cs(s).as_ptr()) }
    }
    fn state(&mut self, s: &'static str, msg: &str) {
        unsafe {
            self.label(msg);
            STATE.set(s);
            if s != "sending" {
                self.banner = None;
            }
            gtk_widget_set_visible(self.bar, (s == "sending").into());
            gtk_widget_set_visible(
                self.cancel_button,
                matches!(s, "sending" | "discovering").into(),
            );
            if s == "sending" {
                gtk_progress_bar_set_fraction(self.bar, 0.0)
            }
            gtk_button_set_label(
                self.cancel_button,
                cs(if s == "sending" {
                    "取消发送"
                } else {
                    "停止搜索"
                })
                .as_ptr(),
            );
            let on = s != "off";
            let text = cs(if on {
                "关闭 AirDrop"
            } else {
                "开启 AirDrop"
            });
            gtk_button_set_label(self.toggle, text.as_ptr());
            gtk_menu_item_set_label(self.item, text.as_ptr());
            let name = if on {
                "airdrop-on.svg"
            } else {
                "airdrop-off.svg"
            };
            let icon = std::env::current_exe().ok().and_then(|exe| {
                exe.ancestors()
                    .skip(2)
                    .take(2)
                    .map(|dir| dir.join("icons").join(name))
                    .find(|p| p.is_file())
            });
            self.tray.update(
                icon.and_then(|path| path.into_os_string().into_string().ok())
                    .unwrap_or_else(|| "network-wireless-symbolic".into()),
            );
            let v = g_variant_new_parsed(
                c"('org.kay.UbuntuAirDrop', {'State': <%s>}, @as [])".as_ptr(),
                cs(s).as_ptr(),
            );
            g_dbus_connection_emit_signal(
                self.bus,
                std::ptr::null(),
                PATH.as_ptr(),
                c"org.freedesktop.DBus.Properties".as_ptr(),
                c"PropertiesChanged".as_ptr(),
                v,
                NIL,
            );
        }
    }
    fn clear_targets(&mut self) {
        for w in self.buttons.drain(..) {
            unsafe { gtk_widget_destroy(w) }
        }
        self.devices.clear()
    }
    fn cancel(&mut self) {
        self.op += 1;
        if let Some(r) = &self.radio {
            let _ = r.submit(self.op, Task::Cancel);
        }
        self.files.clear();
        self.clear_targets();
        if matches!(STATE.get(), "sending" | "discovering") {
            self.state(
                "on",
                if STATE.get() == "discovering" {
                    "已取消选择文件"
                } else {
                    "发送已取消"
                },
            )
        }
    }
    fn stop(&mut self) {
        self.cancel();
        if let Some(r) = self.radio.take() {
            self.closing = Some(r.close())
        }
        self.session += 1;
        self.transfer = None;
        self.request = None;
        self.deadline = None;
        for p in [&mut self.prompt, &mut self.confirm, &mut self.chooser] {
            if !p.is_null() {
                unsafe { gtk_widget_destroy(*p) };
                *p = NIL
            }
        }
        self.state("off", "AirDrop 已关闭")
    }
    fn start(&mut self) -> Result<(), String> {
        std::fs::create_dir_all(&self.folder).map_err(|e| e.to_string())?;
        self.session += 1;
        self.radio = Some(
            Session::start(
                self.session,
                self.folder.clone().into(),
                self.host.clone(),
                self.closing.take(),
            )
            .map_err(|e| e.to_string())?,
        );
        self.state("starting", "正在启动 AirDrop…");
        Ok(())
    }
    fn browse(&mut self) -> Result<(), String> {
        self.op += 1;
        self.radio
            .as_ref()
            .ok_or("无线服务未启动")?
            .submit(self.op, Task::Browse)?;
        self.state(
            "discovering",
            "正在搜索附近设备，请在对方设备上开启 AirDrop",
        );
        self.show();
        Ok(())
    }
    fn choose(&mut self) {
        unsafe {
            if self.chooser.is_null() {
                let w = gtk_file_chooser_dialog_new(
                    cs("选择要发送的文件").as_ptr(),
                    self.window,
                    0,
                    cs("取消").as_ptr(),
                    -6i32,
                    cs("发送").as_ptr(),
                    -3i32,
                    NIL,
                );
                gtk_file_chooser_set_select_multiple(w, 1);
                connect(w, c"response", reply as P, 0);
                self.chooser = w;
            }
            gtk_window_present(self.chooser)
        }
    }
    fn question(&self, msg: &str) -> P {
        unsafe {
            let w = gtk_message_dialog_new(NIL, 0, 2, 4, c"%s".as_ptr(), cs(msg).as_ptr());
            gtk_dialog_set_default_response(w, -9);
            connect(w, c"response", reply as P, 0);
            gtk_window_present(w);
            w
        }
    }
    fn answer(&mut self, yes: bool) {
        if !self.prompt.is_null() {
            unsafe { gtk_widget_destroy(self.prompt) };
            self.prompt = NIL
        }
        let timely = self.deadline.take().is_some_and(|t| Instant::now() < t);
        if let Some(request) = self.request.take() {
            if yes && timely {
                self.transfer = Some(request.id);
                request.accept();
                self.state("receiving", "正在接收文件…")
            } else {
                request.decline()
            }
        }
    }
    fn response(&mut self, w: P, r: i32) {
        unsafe {
            if w == self.chooser {
                self.chooser = NIL;
                if r == -3 {
                    let head = gtk_file_chooser_get_filenames(w);
                    let mut n = head;
                    let mut fs = vec![];
                    while !n.is_null() {
                        fs.push(selection::native_path(CStr::from_ptr((*n).data as S)));
                        g_free((*n).data);
                        n = (*n).next
                    }
                    g_slist_free(head);
                    post(Event::Files(fs))
                }
                gtk_widget_destroy(w)
            } else if w == self.prompt {
                self.answer(r == -8)
            } else if w == self.confirm {
                self.confirm = NIL;
                gtk_widget_destroy(w);
                if r == -8 {
                    self.stop()
                }
            }
        }
    }
    fn handle(&mut self, e: Event) -> Result<(), String> {
        match e {
            Event::Action(0) => self.show(),
            Event::Action(1) => {
                if self.radio.is_none() {
                    self.start()?
                } else if matches!(STATE.get(), "receiving" | "sending" | "discovering")
                    || !self.prompt.is_null()
                {
                    if self.confirm.is_null() {
                        self.confirm = self.question("关闭 AirDrop 将中止当前传输，确定关闭吗？")
                    }
                } else {
                    self.stop()
                }
            }
            Event::Action(2) => self.choose(),
            Event::Action(3) => {
                if let Err(e) = std::fs::create_dir_all(&self.folder) {
                    notify(&e.to_string());
                    return Ok(());
                }
                unsafe {
                    let uri = g_filename_to_uri(cs(&self.folder).as_ptr(), std::ptr::null(), NIL);
                    if !uri.is_null() {
                        g_app_info_launch_default_for_uri_async(uri, NIL, NIL, NIL, NIL);
                        g_free(uri as P)
                    }
                }
            }
            Event::Action(4) => {
                if matches!(STATE.get(), "discovering" | "sending") {
                    self.cancel()
                }
            }
            Event::CancelSend(op) => {
                if self.op == op && STATE.get() == "sending" {
                    self.cancel()
                }
            }
            Event::Action(5) => unsafe { gtk_main_quit() },
            Event::Action(i) => {
                if let Some(peer) = self.devices.get(i.saturating_sub(10)).cloned() {
                    self.clear_targets();
                    self.op += 1;
                    let msg = format!("等待 {} 接收…", discovery::label(&peer.name, peer.addr));
                    self.radio
                        .as_ref()
                        .ok_or("无线服务未启动")?
                        .submit(self.op, Task::Send(peer, self.files.clone()))?;
                    self.state("sending", &msg);
                }
            }
            Event::Reply(w, r) => self.response(w as P, r),
            Event::Files(fs) => {
                if !self.files.is_empty() || !self.prompt.is_null() || STATE.get() == "receiving" {
                    notify("请等待当前传输结束");
                    return Ok(());
                }
                self.files = match selection::select(fs) {
                    Ok(files) => files,
                    Err(e) => {
                        notify(&e.to_string());
                        return Ok(());
                    }
                };
                self.show();
                match STATE.get() {
                    "off" => self.start()?,
                    "on" => self.browse()?,
                    _ => (),
                }
            }
            Event::Engine(session, op, n) => {
                if session != self.session || (op != 0 && op != self.op) {
                    return Ok(());
                }
                match n {
                    Notice::Ready => {
                        self.state("on", &format!("可被发现为 {}", self.host));
                        if self.files.is_empty() {
                            notify(&format!("AirDrop 已开启 · {}", self.host))
                        } else {
                            self.browse()?
                        }
                    }
                    Notice::Stopped(e) => {
                        return Err(if e.is_empty() {
                            "无线服务已退出".into()
                        } else {
                            e
                        });
                    }
                    Notice::Found(peer) => {
                        if !self.devices.iter().any(|p| p.addr == peer.addr) {
                            self.buttons.push(button(
                                self.targets,
                                &discovery::label(&peer.name, peer.addr),
                                10 + self.devices.len(),
                            ));
                            self.devices.push(peer);
                            self.label("选择接收设备");
                            unsafe {
                                gtk_button_set_label(self.cancel_button, cs("取消选择").as_ptr())
                            }
                            unsafe { gtk_widget_show_all(self.targets) }
                        }
                    }
                    Notice::Scanned(health) => {
                        if self.devices.is_empty() {
                            self.files.clear();
                            self.state("on", health.empty_message())
                        }
                    }
                    Notice::Progress(Update::Accepted) => {
                        self.label("对方已接受，正在发送…");
                        self.banner = Some(desktop::Banner::start(self.op, self.files.len()));
                    }
                    Notice::Progress(Update::Progress(p)) => {
                        let fraction = (p.sent as f64 / p.total.max(1) as f64).min(1.0);
                        let percent = (fraction * 100.0) as u8;
                        unsafe { gtk_progress_bar_set_fraction(self.bar, fraction) }
                        if let Some(b) = &self.banner {
                            b.update(percent)
                        }
                        self.label(&format!(
                            "正在发送  {percent}%  ·  {:.1} / {:.1} MB",
                            p.sent as f64 / 1e6,
                            p.total as f64 / 1e6
                        ))
                    }
                    Notice::Sent(result) => self.finish_send(match result {
                        Outcome::Delivered => "文件发送完成".into(),
                        Outcome::Declined => "对方已拒绝或未回应".into(),
                        Outcome::Failed(e) => format!("发送失败 {e}"),
                    }),
                    Notice::Error(e) => self.finish_send(format!("传输失败 {e}")),
                    Notice::Incoming(event, time) => self.incoming(*event, time),
                }
            }
        }
        Ok(())
    }
    fn finish_send(&mut self, msg: String) {
        self.files.clear();
        self.state("on", &msg);
        notify(&msg)
    }
    fn incoming(&mut self, event: ReceiverEvent, time: Instant) {
        match event {
            ReceiverEvent::Request(r) => {
                let deadline = time + Duration::from_secs(14);
                if STATE.get() != "on" || self.request.is_some() || Instant::now() >= deadline {
                    r.decline();
                    return;
                }
                let mut msg = format!("是否接收来自 {:?} 的内容？", r.ask.sender_computer_name);
                match &r.ask.offer {
                    Offer::Files(files) => {
                        msg.push_str(&format!(" 共 {} 个文件", files.len()));
                        for f in files.iter().take(8) {
                            msg.push_str(&format!("\n{:?}", f.name))
                        }
                    }
                    Offer::Urls(urls) => {
                        for u in urls.iter().take(8) {
                            msg.push_str(&format!("\n{u:?}"))
                        }
                    }
                }
                self.deadline = Some(deadline);
                self.request = Some(r);
                self.prompt = self.question(&msg.chars().take(1800).collect::<String>());
            }
            ReceiverEvent::Withdrawn { id } => {
                if self.request.as_ref().is_some_and(|r| r.id == id) {
                    self.answer(false)
                }
                self.received(id, "对方已撤回请求".into())
            }
            ReceiverEvent::Received { id, paths } => self.received(
                id,
                format!("已收到 {} 个文件 · {}", paths.len(), self.folder),
            ),
            ReceiverEvent::Urls { id, urls } => self.received(id, format!("已收到链接 {urls:?}")),
            ReceiverEvent::Failed { id, reason } => self.received(id, format!("接收失败 {reason}")),
            ReceiverEvent::Discovered { .. } => (),
        }
    }
    fn received(&mut self, id: u64, msg: String) {
        if self.transfer == Some(id) {
            self.transfer = None;
            self.state("on", &msg);
            notify(&msg)
        }
    }
}
extern "C" fn tick(p: P) -> i32 {
    // GTK dispatch is single-threaded. Signal callbacks only enqueue events.
    let a = unsafe { &mut *(p as *mut App) };
    for _ in 0..128 {
        let Ok(e) = a.rx.try_recv() else { break };
        if let Err(msg) = a.handle(e) {
            a.stop();
            a.label(&msg);
            notify(&msg)
        }
    }
    if a.deadline.is_some_and(|t| Instant::now() >= t) {
        a.answer(false)
    }
    1
}
extern "C" fn quit(_: P) -> i32 {
    unsafe { gtk_main_quit() };
    0
}
fn main() {
    if std::env::args().any(|a| a == "--activate") {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        if let Err(e) = rt.block_on(desktop::activate()) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    unsafe {
        gtk_init(NIL, NIL);
        let (tx, rx) = mpsc::channel();
        TX.with(|t| t.set(tx).unwrap());
        let mut app = Box::new(App::new(rx));
        if std::env::args().any(|s| s == "--show") {
            app.show()
        }
        g_timeout_add(50, tick, (&raw mut *app).cast());
        for sig in [2, 15] {
            g_unix_signal_add(sig, quit, NIL);
        }
        gtk_main();
        app.stop();
        if let Some(w) = app.closing.take() {
            let _ = w.join();
        }
    }
}
