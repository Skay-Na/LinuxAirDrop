//! Session bus integration. No external helper processes.
use std::{collections::HashMap, time::Duration};
use zbus::{Connection, Proxy, zvariant::Value};

pub async fn activate() -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let systemd = Proxy::new(
        &bus,
        "org.freedesktop.systemd1",
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
    )
    .await?;
    systemd
        .call_method("StartUnit", &("ubuntu-airdrop.service", "replace"))
        .await?;
    for _ in 0..30 {
        if bus
            .call_method(
                Some("org.kay.UbuntuAirDrop"),
                "/org/kay/UbuntuAirDrop",
                Some("org.kay.UbuntuAirDrop"),
                "ShowDrop",
                &(0i32, 0i32),
            )
            .await
            .is_ok()
        {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Err(zbus::Error::Failure("AirDrop 启动超时".into()))
}
async fn send(msg: &str) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let body = msg
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    bus.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &(
            "Ubuntu AirDrop",
            0u32,
            "network-wireless-symbolic",
            "Ubuntu AirDrop",
            body,
            Vec::<String>::new(),
            HashMap::<String, Value<'_>>::new(),
            -1i32,
        ),
    )
    .await?;
    Ok(())
}
pub fn notify(msg: &str) {
    let msg = msg.to_owned();
    std::thread::spawn(move || {
        if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            && let Err(e) = rt.block_on(send(&msg))
        {
            eprintln!("通知失败 {e}")
        }
    });
}

// GNOME supports actions and replacement IDs but may ignore the value hint.
use futures_util::StreamExt;
use tokio::sync::watch;
pub struct Banner(watch::Sender<u8>);
impl Banner {
    pub fn start(op: u64, count: usize) -> Self {
        let ui = super::TX.with(|v| v.get().unwrap().clone());
        let (tx, rx) = watch::channel(0);
        std::thread::spawn(move || {
            if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                && let Err(e) = rt.block_on(track(op, count, rx, ui))
            {
                eprintln!("进度通知失败 {e}")
            }
        });
        Self(tx)
    }
    pub fn update(&self, p: u8) {
        self.0.send_replace(p);
    }
}
fn progress_text(percent: u8) -> String {
    let n = usize::from(percent) / 10;
    format!("{}{}  {percent}%", "▰".repeat(n), "▱".repeat(10 - n))
}
async fn track(
    op: u64,
    count: usize,
    mut progress: watch::Receiver<u8>,
    ui: std::sync::mpsc::Sender<super::Event>,
) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let proxy = Proxy::new(
        &bus,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    )
    .await?;
    let mut actions = proxy.receive_signal("ActionInvoked").await?;
    let mut closed = proxy.receive_signal("NotificationClosed").await?;
    let mut id = 0u32;
    let mut last = None;
    let mut timer = tokio::time::interval(Duration::from_millis(500));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let title = format!("AirDrop 正在发送 {count} 个文件");
    loop {
        tokio::select! {
            changed=progress.changed()=>if changed.is_err(){break},
            Some(signal)=closed.next()=>{
                if let Ok((current,_))=signal.body().deserialize::<(u32,u32)>() && current==id{return Ok(())}
            },
            Some(signal)=actions.next()=>{
                if let Ok((current,key))=signal.body().deserialize::<(u32,String)>() && current==id && key=="cancel" {
                    let _=ui.send(super::Event::CancelSend(op));
                    break
                }
            },
            _=timer.tick()=>{
                if progress.has_changed().is_err(){break}
                let p=*progress.borrow();
                if last==Some(p){continue}
                let mut hints=HashMap::from([("value",Value::from(i32::from(p))),("resident",Value::from(true))]);
                if id!=0 {hints.insert("suppress-sound",Value::from(true));}
                id=proxy.call("Notify",&("Ubuntu AirDrop",id,"document-send-symbolic",title.as_str(),progress_text(p),["cancel","取消发送"].as_slice(),hints,0i32)).await?;
                last=Some(p);
            }
        }
    }
    if id != 0 {
        proxy.call_method("CloseNotification", &(id,)).await?;
    }
    Ok(())
}
#[test]
fn banner_progress() {
    assert_eq!(progress_text(0), "▱▱▱▱▱▱▱▱▱▱  0%");
    assert_eq!(progress_text(53), "▰▰▰▰▰▱▱▱▱▱  53%");
    assert_eq!(progress_text(100), "▰▰▰▰▰▰▰▰▰▰  100%");
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Mock(tokio::sync::mpsc::UnboundedSender<(u32, String)>);
    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Mock {
        #[allow(clippy::too_many_arguments)]
        fn notify(
            &self,
            _app: &str,
            id: u32,
            _icon: &str,
            _title: &str,
            body: &str,
            actions: Vec<String>,
            _hints: HashMap<String, zbus::zvariant::OwnedValue>,
            _timeout: i32,
        ) -> u32 {
            assert_eq!(actions, ["cancel", "取消发送"]);
            self.0.send((id, body.into())).unwrap();
            42
        }
        fn close_notification(&self, id: u32) {
            self.0.send((id, "closed".into())).unwrap();
        }
    }
    #[tokio::test]
    #[ignore = "run under dbus-run-session with AIRDROP_TEST_BUS=1"]
    async fn notification_cancel() {
        assert_eq!(std::env::var("AIRDROP_TEST_BUS").as_deref(), Ok("1"));
        tokio::time::timeout(Duration::from_secs(5), async {
            let (tx, mut calls) = tokio::sync::mpsc::unbounded_channel();
            let path = "/org/freedesktop/Notifications";
            let iface = "org.freedesktop.Notifications";
            let mock = zbus::connection::Builder::session()
                .unwrap()
                .name(iface)
                .unwrap()
                .serve_at(path, Mock(tx))
                .unwrap()
                .build()
                .await
                .unwrap();
            let (ui, events) = std::sync::mpsc::channel();
            let (progress, rx) = watch::channel(0);
            let worker = tokio::spawn(track(7, 2, rx, ui));
            assert_eq!(calls.recv().await, Some((0, progress_text(0))));
            progress.send_replace(68);
            assert_eq!(calls.recv().await, Some((42, progress_text(68))));
            mock.emit_signal(
                None::<&str>,
                path,
                iface,
                "ActionInvoked",
                &(42u32, "cancel"),
            )
            .await
            .unwrap();
            worker.await.unwrap().unwrap();
            assert!(matches!(events.try_recv(), Ok(crate::Event::CancelSend(7))));
            assert_eq!(calls.recv().await, Some((42, "closed".into())));
        })
        .await
        .unwrap()
    }
}
