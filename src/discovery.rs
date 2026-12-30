use std::net::SocketAddrV6;

pub fn remote(local: SocketAddrV6, candidate: SocketAddrV6) -> bool {
    local.ip() != candidate.ip() || local.port() != candidate.port()
}

pub fn label(name: &str, addr: SocketAddrV6) -> String {
    format!("{name} · {addr}")
}

#[derive(Default)]
pub struct Health {
    pub mdns: bool,
    pub peers: bool,
    pub bluetooth: bool,
}

impl Health {
    pub fn empty_message(&self) -> &'static str {
        match (self.mdns, self.peers, self.bluetooth) {
            (false, false, _) => "搜索失败，mDNS 和无线设备查询均不可用，请检查 Owly 服务及网络",
            (true, true, true) => "没有发现附近设备，请重试",
            _ => "部分搜索功能不可用，未发现设备，请检查蓝牙及无线服务",
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_name_different_endpoints() {
        let local = "[fe80::1%2]:8771".parse().unwrap();
        let a = "[fe80::2%2]:8771".parse().unwrap();
        let b = "[fe80::3%2]:8771".parse().unwrap();
        assert!(!remote(local, local));
        assert!(remote(local, a) && remote(local, b));
        assert_ne!(label("Mac", a), label("Mac", b));
    }
    #[test]
    fn distinguishes_failures_from_empty_results() {
        for mdns in [false, true] {
            for peers in [false, true] {
                for bluetooth in [false, true] {
                    let msg = Health {
                        mdns,
                        peers,
                        bluetooth,
                    }
                    .empty_message();
                    assert_eq!(msg.starts_with("搜索失败"), !mdns && !peers);
                    assert_eq!(msg.starts_with("没有发现"), mdns && peers && bluetooth);
                    assert_eq!(
                        msg.starts_with("部分"),
                        (mdns || peers) && !(mdns && peers && bluetooth)
                    );
                }
            }
        }
    }
}
