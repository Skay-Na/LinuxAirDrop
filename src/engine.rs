//! One radio lease and one Tokio runtime per active session.
//! Discovery follows Owly v0.5.0 (T4T5, MIT, see owly/LICENSE).
#[path = "../vendor/owly/bluez.rs"]
mod bluez;
use futures_util::StreamExt;
use owly_airdrop::{
    driver::{
        mdns::Mdns,
        receiver::{Options, Receiver, ReceiverEvent},
        sender::{Event as Update, Sender, compressor, prepare_opened},
        tls::Identity,
    },
    proto::{
        ble::Advert,
        mdns::{self, BrowseEvent, RECEIVER_FLAGS, SUPPORTS_DVZIP, Service},
        receiver::Config,
        sender::{self, Outcome},
    },
};
use owly_awdl::MacAddr;
use owlyd::api::{self, LinkInfo, RadioProxy};
use std::{
    collections::HashSet,
    io,
    net::SocketAddrV6,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};
use tokio::{sync::mpsc, time::timeout};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone)]
pub struct Peer {
    pub name: String,
    pub addr: SocketAddrV6,
    flags: u32,
}
pub enum Task {
    Browse,
    Send(Peer, Vec<crate::selection::Selected>),
    Cancel,
}
pub enum Notice {
    Ready,
    Incoming(Box<ReceiverEvent>, Instant),
    Found(Peer),
    Scanned,
    Progress(Update),
    Sent(Outcome),
    Error(String),
    Stopped(String),
}
#[derive(Clone)]
struct Sink {
    tx: std::sync::mpsc::Sender<super::Event>,
    session: u64,
    op: u64,
}
impl Sink {
    fn emit(&self, n: Notice) {
        let _ = self.tx.send(super::Event::Engine(self.session, self.op, n));
    }
}
pub struct Session {
    tx: mpsc::UnboundedSender<(u64, Task)>,
    stop: tokio::sync::oneshot::Sender<()>,
    worker: thread::JoinHandle<()>,
}
impl Session {
    pub fn start(session: u64, dir: PathBuf, name: String) -> io::Result<Self> {
        let sink = Sink {
            tx: super::TX.with(|t| t.get().unwrap().clone()),
            session,
            op: 0,
        };
        let (tx, rx) = mpsc::unbounded_channel();
        let (stop, mut stopped) = tokio::sync::oneshot::channel();
        let worker = thread::Builder::new()
            .name("airdrop".into())
            .spawn(move || {
                let run = || -> Result<()> {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?;
                    rt.block_on(async {
                        let _ = rustls::crypto::ring::default_provider().install_default();
                        let (radio, id, link) = tokio::select! {
                        r=acquire()=>r?,
                        _=&mut stopped=>return Ok(()),
                        };
                        let result = tokio::select! {
                        r=serve(&radio,id,link,&sink,rx,dir,name)=>r,
                        _=stopped=>Ok(()),
                        };
                        timeout(Duration::from_secs(3), radio.release(id)).await??;
                        result
                    })
                };
                let msg = run().err().map(|e| e.to_string()).unwrap_or_default();
                sink.emit(Notice::Stopped(msg));
            })?;
        Ok(Self { tx, stop, worker })
    }
    pub fn submit(&self, op: u64, task: Task) -> std::result::Result<(), String> {
        self.tx
            .send((op, task))
            .map_err(|_| "无线服务已退出".into())
    }
    pub fn close(self) -> thread::JoinHandle<()> {
        let _ = self.stop.send(());
        self.worker
    }
}
async fn acquire() -> Result<(RadioProxy<'static>, u64, LinkInfo)> {
    let conn = api::connect(None).await?;
    let radio = RadioProxy::new(&conn).await?;
    let report: serde_json::Value = serde_json::from_str(&radio.probe().await?)?;
    let station = report["station"].as_str().ok_or("未检测到无线网卡")?;
    if report["mode"] != "concurrent" || !report["missing"].as_array().is_some_and(Vec::is_empty) {
        return Err("请检查 Owly 并发模式及网卡支持".into());
    }
    if std::fs::read_to_string(
        PathBuf::from("/sys/class/net")
            .join(station)
            .join("operstate"),
    )?
    .trim()
        != "up"
    {
        return Err("请先连接 Wi-Fi".into());
    }
    let (id, link) = radio.acquire(0).await?;
    let Some(link) = LinkInfo::from_dict(&link) else {
        radio.release(id).await?;
        return Err("无线接口信息不完整".into());
    };
    Ok((radio, id, link))
}
fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(bytes)
}
async fn serve(
    radio: &RadioProxy<'_>,
    id: u64,
    link: LinkInfo,
    sink: &Sink,
    mut rx: mpsc::UnboundedReceiver<(u64, Task)>,
    dir: PathBuf,
    name: String,
) -> Result<()> {
    let mut states = radio.receive_radio_state().await?;
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .ok_or("找不到用户目录")?
        .join("owly");
    let identity = Identity::load_or_generate(&state)?;
    let mut config = Config::new(&name);
    config.model_name = "Linux".into();
    let addr = SocketAddrV6::new(link.address.parse()?, 8771, 0, link.index);
    let (receiver, mut incoming) =
        Receiver::bind(addr, &identity, Options::new(config, dir)).await?;
    let burst = link.announce.map(|a| mdns::Burst {
        count: a.count,
        interval: a.interval,
        pause: a.pause,
    });
    let instance = mdns::service_id(random()?);
    let _registration = Mdns::new(link.index)
        .with_burst(burst)
        .register(Service {
            host: format!("owly-{instance}"),
            instance,
            port: addr.port(),
            addr: *addr.ip(),
            flags: RECEIVER_FLAGS,
        })
        .await?;
    tokio::spawn(receiver.run());
    sink.emit(Notice::Ready);
    // Replacing this future cancels the previous scan or upload immediately.
    let mut outgoing: std::pin::Pin<Box<dyn Future<Output = ()> + '_>> =
        Box::pin(std::future::pending());
    loop {
        tokio::select! {
        state=states.next()=>{let state=state.ok_or("无线服务连接中断")?;let args=state.args()?;if args.lease==id && args.state=="idle"{return Err(format!("无线连接已关闭 {}",args.reason).into())}},
        event=incoming.recv()=>match event.ok_or("接收服务已退出")?{ReceiverEvent::Discovered{..}=>(),e=>sink.emit(Notice::Incoming(Box::new(e),Instant::now()))},
        cmd=rx.recv()=>{let Some((op,task))=cmd else{return Ok(())};
        outgoing=Box::pin(operate(task,radio,link.index,&name,Sink{op,..sink.clone()}));},
        ()=&mut outgoing=>outgoing=Box::pin(std::future::pending()),
        }
    }
}
async fn operate(task: Task, radio: &RadioProxy<'_>, index: u32, name: &str, sink: Sink) {
    if matches!(task, Task::Cancel) {
        return;
    }
    let run = async {
        let _advert = match bluez::BluezAdvertiser::new().await {
            Ok(a) => a.advertise(Advert::anonymous(random()?)).await.ok(),
            Err(_) => None,
        };
        let sender = Sender::new(sender::Config::new(name, mdns::service_id(random()?)))?;
        match task {
            Task::Browse => {
                let _ = timeout(Duration::from_secs(18), scan(radio, index, &sender, &sink)).await;
                sink.emit(Notice::Scanned)
            }
            Task::Send(peer, files) => {
                upload(&sender, peer, files, &sink).await?;
            }
            Task::Cancel => (),
        }
        Ok::<_, io::Error>(())
    };
    if let Err(e) = run.await {
        sink.emit(Notice::Error(e.to_string()))
    }
}
async fn scan(radio: &RadioProxy<'_>, index: u32, sender: &Sender, sink: &Sink) {
    let mdns = async {
        let Ok(mut b) = Mdns::new(index).browse().await else {
            return;
        };
        while let Some(event) = b.events.recv().await {
            if let BrowseEvent::Found(r) = event {
                let addr = SocketAddrV6::new(r.addr, r.port, 0, index);
                if let Ok(Some(info)) = sender.discover(addr).await {
                    sink.emit(Notice::Found(Peer {
                        name: info.computer_name,
                        addr,
                        flags: r.flags,
                    }))
                }
            }
        }
    };
    let peers = async {
        let mut seen = HashSet::new();
        loop {
            for p in radio.peers().await.unwrap_or_default() {
                let Some(mac) = p
                    .get("mac")
                    .and_then(|v| v.downcast_ref::<String>().ok())
                    .and_then(|s| s.parse::<MacAddr>().ok())
                else {
                    continue;
                };
                if seen.contains(&mac) {
                    continue;
                }
                let addr = SocketAddrV6::new(mac.link_local(), 8770, 0, index);
                if let Ok(Ok(Some(info))) =
                    timeout(Duration::from_secs(3), sender.discover(addr)).await
                {
                    seen.insert(mac);
                    sink.emit(Notice::Found(Peer {
                        name: info.computer_name,
                        addr,
                        flags: RECEIVER_FLAGS | SUPPORTS_DVZIP,
                    }))
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    };
    tokio::join!(mdns, peers);
}

#[derive(Default)]
struct CancelGuard(std::sync::Arc<std::sync::atomic::AtomicBool>);
impl Drop for CancelGuard {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed)
    }
}

async fn upload(
    sender: &Sender,
    peer: Peer,
    files: Vec<crate::selection::Selected>,
    sink: &Sink,
) -> io::Result<()> {
    let codec = compressor(peer.flags);
    let cancel = CancelGuard::default();
    let flag = cancel.0.clone();
    static SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let permit = SLOT.acquire().await.map_err(io::Error::other)?;
    let (offer, file, len) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        prepare_opened(&files, codec, &flag)
    })
    .await
    .map_err(io::Error::other)??;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let transfer = sender.send_prepared(peer.addr, offer, Some((file, len)), codec, Some(tx));
    tokio::pin!(transfer);
    loop {
        tokio::select! {
        Some(p)=rx.recv()=>sink.emit(Notice::Progress(p)),
        result=&mut transfer=>{sink.emit(Notice::Sent(result?));break}
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::super::Event;
    use super::*;
    #[test]
    fn dropped_upload_stops_preparation() {
        let file = tempfile::NamedTempFile::new().unwrap();
        file.as_file().set_len(64 << 20).unwrap();
        let selected = crate::selection::select(vec![file.path().into()]).unwrap();
        let guard = CancelGuard::default();
        let flag = guard.0.clone();
        drop(guard);
        assert_eq!(
            prepare_opened(&selected, compressor(0), &flag)
                .unwrap_err()
                .kind(),
            io::ErrorKind::Interrupted
        );
    }
    async fn exchange(accept: bool) -> Result<()> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let temp = tempfile::tempdir()?;
        let dir = temp.path().join("inbox");
        std::fs::create_dir(&dir)?;
        let file = temp.path().join("测试 file.txt");
        let data = b"linux-airdrop\0test";
        std::fs::write(&file, data)?;
        let selected = crate::selection::select(vec![file.clone()])?;
        std::fs::rename(&file, temp.path().join("original"))?;
        std::fs::create_dir(&file)?;
        std::fs::write(file.join("unselected"), "other")?;
        let (server, mut requests) = Receiver::bind(
            "[::1]:0".parse()?,
            &Identity::generate()?,
            Options::new(Config::new("receiver"), dir.clone()),
        )
        .await?;
        let addr = server.local_addr()?;
        tokio::spawn(server.run());
        let sender = Sender::new(sender::Config::new("sender", mdns::service_id(random()?)))?;
        let info = sender.discover(addr).await?.ok_or("no peer")?;
        assert_eq!(info.computer_name, "receiver");
        let peer = Peer {
            name: info.computer_name,
            addr,
            flags: RECEIVER_FLAGS,
        };
        let (tx, events) = std::sync::mpsc::channel();
        let sink = Sink {
            tx,
            session: 1,
            op: 2,
        };
        let answer = async {
            while let Some(event) = requests.recv().await {
                match event {
                    ReceiverEvent::Request(r) => {
                        if accept {
                            r.accept()
                        } else {
                            r.decline();
                            return;
                        }
                    }
                    ReceiverEvent::Received { paths, .. } => {
                        assert!(accept);
                        assert_eq!(paths.len(), 1);
                        assert_eq!(std::fs::read(&paths[0]).unwrap(), data);
                        return;
                    }
                    ReceiverEvent::Failed { reason, .. } => panic!("{reason}"),
                    _ => (),
                }
            }
            panic!("unexpected close")
        };
        let (result, ()) = tokio::join!(upload(&sender, peer, selected, &sink), answer);
        result?;
        let event = events.try_iter().last().ok_or("no result")?;
        if accept {
            assert!(matches!(
                event,
                Event::Engine(1, 2, Notice::Sent(Outcome::Delivered))
            ))
        } else {
            assert!(matches!(
                event,
                Event::Engine(1, 2, Notice::Sent(Outcome::Declined))
            ));
            assert_eq!(std::fs::read_dir(dir)?.count(), 0)
        }
        Ok(())
    }
    #[tokio::test]
    async fn accept_file() -> Result<()> {
        timeout(Duration::from_secs(10), exchange(true)).await?
    }
    #[tokio::test]
    async fn decline_file() -> Result<()> {
        timeout(Duration::from_secs(10), exchange(false)).await?
    }
}
