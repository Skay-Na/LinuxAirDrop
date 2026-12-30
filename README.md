# Linux AirDrop

桌面客户端用 Rust 2024 编写。使用 StatusNotifierItem 让 GNOME 按屏幕缩放渲染 SVG。Ubuntu 上左键单击或右击显示菜单，双击选择文件发送，中键切换 AirDrop 开关。点击托盘菜单中的「显示主窗口」或启动应用即可打开窗口。支持拖入本地文件、选择文件、搜索设备和取消发送。对方接受后通知显示进度和「取消发送」，主窗口也提供进度条和取消按钮。接收请求需在 14 秒内确认。接收路径为 XDG 下载目录下的 AirDrop。

## 环境与构建

需要 Linux、Rust stable（2024 edition）、GTK 3、libdbusmenu-gtk3、会话 D-Bus、BlueZ 和用户级 systemd。无线收发还需要安装 Owly 0.5.0 的 owlyd、系统 D-Bus 及授权规则，使用支持并发模式的网卡并先连接 Wi-Fi。桌面托盘需要 AppIndicator 支持。

Ubuntu 24.04 的运行库与测试工具可用以下命令安装。Rust 工具链需包含 rustfmt 和 Clippy。

```bash
sudo apt install libgtk-3-0t64 libdbusmenu-gtk3-4 dbus-daemon desktop-file-utils
# 如需上海交大镜像，在首次拉取前执行以下两行
mkdir -p .cargo
cp -n packaging/sjtu.toml .cargo/config.toml
cargo fetch --locked
CARGO_NET_OFFLINE=true scripts/check.sh
```

## 安装到当前用户

完成 Release 构建后，在没有进行中传输时执行。安装器会替换同名桌面入口和用户服务文件（包括符号链接），保留原链接目标。安装到 ~/.local/lib/linux-airdrop，图标相对可执行文件查找。

```bash
python3 scripts/install.py
systemctl --user daemon-reload
systemctl --user enable ubuntu-airdrop.service
systemctl --user restart ubuntu-airdrop.service
"$HOME/.local/lib/linux-airdrop/bin/linux-airdrop" --activate
```

## 设计与测试

- src/selection.rs 保留原始路径字节，拒绝非 UTF-8 文件名和同名条目。只打包已打开的普通文件，不递归目录。句柄固定文件身份，无法冻结对同一文件的原地写入。
- src/engine.rs 管理无线租约和传输，压缩每 64 KiB 检查取消，等待旧会话退出在后台进行。src/discovery.rs 区分设备端点和发现通道状态。诊断可用 `journalctl --user -u ubuntu-airdrop.service` 查看。
- src/main.rs、gtk.rs、desktop.rs 和 tray.rs 管理 GTK、会话总线、通知和托盘。icons/ 存放 SVG，packaging/ 存放安装模板。
- vendor/owly/ 是固定版本的必要源码子集，来源、变更和许可见 UPSTREAM 与 LICENSE。无需另行克隆上游。docs/ENGINEERING_AUDIT.md 记录初次审计。
- scripts/check.sh 执行格式检查、Clippy、隔离 D-Bus 测试、IPv6 TLS 回环、Release 构建及临时用户安装验证。实机还应验证同名设备、蓝牙关闭、超时、多文件传输、大文件取消及快速关开。
