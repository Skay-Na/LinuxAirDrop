# Linux AirDrop

桌面客户端用 Rust 2024 编写。使用 StatusNotifierItem 让 GNOME 按屏幕缩放渲染 SVG。Ubuntu 上左键单击或右击显示菜单，双击选择文件发送，中键切换 AirDrop 开关。点击托盘菜单中的「显示主窗口」或启动应用即可打开窗口。支持拖入本地文件、选择文件、搜索设备和取消发送。对方接受后通知显示进度和「取消发送」，主窗口也提供进度条和取消按钮。接收请求需在 14 秒内确认。接收路径为 XDG 下载目录下的 AirDrop。

## 开发

- `src/engine.rs` 直接链接本地 Owly 0.5.0 的 owly-airdrop、owly-awdl 和 owlyd。程序通过系统 D-Bus 向 owlyd 申请和释放无线接口，使用 Tokio 运行 mDNS、设备发现、TLS 及文件收发。每个请求独立确认，过期或繁忙时拒绝。通过会话编号和操作编号过滤取消后的事件。
- `owly/` 是单独的上游源码仓库，需保留。BlueZ 广播代码直接编译自其 owly-cli/src/bluez.rs 模块，运行时无需 owly 命令行程序。请保留提供 owlyd、D-Bus 和授权规则的系统软件包。system/ 仅为安装快照。
- `src/main.rs` 管理托盘、窗口和会话总线接口，`src/desktop.rs` 用 D-Bus 发送通知和激活应用。`src/gtk.rs` 声明 GTK 3、GLib、GIO 和 GLib 原生接口 的 C 接口。
- 图标路径在编译时确定。桌面入口和用户服务指向本机 bin/linux-airdrop。首次构建可使用 cargo fetch --locked 从配置的上海交大镜像获取依赖。
- `src/tray.rs` 通过 libdbusmenu-gtk3 和 libdbusmenu-glib 发布菜单，使用系统的 Ubuntu AppIndicators 扩展。

## 本机编译和部署

在项目根目录、没有正在进行的传输时运行。

```bash
set -e
source "$HOME/.cargo/env"
cargo test --offline
cargo clippy --offline --all-targets -- -D warnings
cargo build --release --offline
install -m755 target/release/linux-airdrop bin/linux-airdrop.new
mv -f bin/linux-airdrop.new bin/linux-airdrop
systemctl --user restart ubuntu-airdrop.service
bin/linux-airdrop --activate
```

## 验证

回环测试在临时目录中使用 IPv6、本地 TLS、设备发现和实际文件传输，覆盖接受、内容一致及拒绝后无文件落盘。通过 busctl --user get-property org.kay.UbuntuAirDrop /org/kay/UbuntuAirDrop org.kay.UbuntuAirDrop State 查询状态。首次启动默认关闭。测试实机收发时分别检查拒绝、超时、接收、多文件发送及取消。不要将本机 TLS 私钥加入源码仓库。
