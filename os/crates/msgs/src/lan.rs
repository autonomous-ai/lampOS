//! Direct physical LAN and loopback admission shared by Control and the SDK bridge.

/// Whether `ip` is local whatever interface it came by: loopback only (the
/// lamp itself, or an ssh tunnel the owner gave), and an IPv4 address
/// carried in IPv6 by the same rule. The rest of the lamp's own network is
/// judged by the interface a connection arrives on ([`is_local_peer`]): a
/// private range or a link-local address by itself is not local, since a
/// VPN (WireGuard, a tailnet, ZeroTier) hands out 10/8, fc00::/7 and its
/// own fe80:: from anywhere (Thirteen's P2s on #4521; docs/control.md, "The
/// wire").
pub fn is_local(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_loopback(),
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_local(std::net::IpAddr::V4(v4));
            }
            v6.is_loopback()
        }
    }
}

/// Whether network interface `iface` is a physical LAN, Ethernet or
/// Wi-Fi: Ethernet-type (`/sys/class/net/IFACE/type` 1) with a device
/// behind it (`/sys/class/net/IFACE/device`). A WireGuard, tun or tailnet
/// interface has neither; a ZeroTier or other tap, a bridge, docker's and a
/// veth are Ethernet-type with no device; their names are left out as well.
pub fn is_physical(iface: &str) -> bool {
    const VIRTUAL: [&str; 9] = [
        "lo",
        "wg",
        "tun",
        "tap",
        "zt",
        "tailscale",
        "docker",
        "veth",
        "br-",
    ];
    if VIRTUAL.iter().any(|name| iface.starts_with(name)) {
        return false;
    }
    let net = std::path::Path::new("/sys/class/net").join(iface);
    std::fs::read_to_string(net.join("type")).is_ok_and(|kind| kind.trim() == "1")
        && net.join("device").exists()
}

/// The subnets the lamp reaches directly, by its routes with no gateway:
/// its own network, whatever addresses it uses. lamp-75c9's office LAN is
/// 172.168.20.0/23 (30 Oct), which is none of the private ranges.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct OnLink {
    v4: Vec<(String, u32, u32)>,
    v6: Vec<(String, u128, u8)>,
}

impl OnLink {
    /// Read now from `/proc/net/route` and `/proc/net/ipv6_route`; none if
    /// they can't be read.
    pub fn read() -> Self {
        let text = |path| std::fs::read_to_string(path).unwrap_or_default();
        Self::parse(
            &text("/proc/net/route"),
            &text("/proc/net/ipv6_route"),
            is_physical,
        )
    }

    /// From the two tables' text: an IPv4 route with no gateway and a mask,
    /// an IPv6 route with no next hop and a prefix, each on an interface
    /// `physical` says is a LAN ([`is_physical`]): never `lo`, a VPN's or a
    /// bridge's.
    pub fn parse(v4: &str, v6: &str, physical: impl Fn(&str) -> bool) -> Self {
        let hex32 = |word: &str| u32::from_str_radix(word, 16).ok();
        let v4 = v4
            .lines()
            .skip(1)
            .filter_map(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let (iface, destination, gateway, mask) = (
                    fields.first()?,
                    fields.get(1)?,
                    fields.get(2)?,
                    fields.get(7)?,
                );
                // Each is the address's bytes in network order, printed as
                // the host's own number: on a little-endian lamp, read back.
                let address = |word: &str| hex32(word).map(|n| u32::from_be_bytes(n.to_ne_bytes()));
                let (destination, gateway, mask) =
                    (address(destination)?, hex32(gateway)?, address(mask)?);
                (*iface != "lo" && physical(iface) && gateway == 0 && mask != 0)
                    .then(|| ((*iface).to_owned(), destination, mask))
            })
            .collect();
        let v6 = v6
            .lines()
            .filter_map(|line| {
                let fields: Vec<&str> = line.split_whitespace().collect();
                let (destination, length, next_hop, iface) = (
                    fields.first()?,
                    fields.get(1)?,
                    fields.get(4)?,
                    fields.get(9)?,
                );
                let destination = u128::from_str_radix(destination, 16).ok()?;
                let length = u8::from_str_radix(length, 16).ok()?;
                let next_hop = u128::from_str_radix(next_hop, 16).ok()?;
                (*iface != "lo" && physical(iface) && next_hop == 0 && (1..=128).contains(&length))
                    .then(|| ((*iface).to_owned(), destination, length))
            })
            .collect();
        Self { v4, v6 }
    }

    /// Whether `ip` is in one of the subnets.
    pub fn holds(&self, ip: std::net::IpAddr) -> bool {
        self.iface_of(ip).is_some()
    }

    /// The physical interface whose subnet holds `ip`, if one does.
    pub fn iface_of(&self, ip: std::net::IpAddr) -> Option<&str> {
        match ip {
            std::net::IpAddr::V4(v4) => {
                let ip = u32::from(v4);
                self.v4
                    .iter()
                    .find(|(_, net, mask)| ip & mask == net & mask)
                    .map(|(iface, _, _)| iface.as_str())
            }
            std::net::IpAddr::V6(v6) => {
                if let Some(v4) = v6.to_ipv4_mapped() {
                    return self.iface_of(std::net::IpAddr::V4(v4));
                }
                let ip = u128::from(v6);
                self.v6
                    .iter()
                    .find(|(_, net, length)| {
                        let mask = u128::MAX << (128 - u32::from(*length));
                        ip & mask == net & mask
                    })
                    .map(|(iface, _, _)| iface.as_str())
            }
        }
    }

    /// Whether `ip` is in a subnet on `iface`.
    pub fn holds_on(&self, iface: &str, ip: std::net::IpAddr) -> bool {
        match ip {
            std::net::IpAddr::V4(v4) => {
                let ip = u32::from(v4);
                self.v4
                    .iter()
                    .any(|(on, net, mask)| on == iface && ip & mask == net & mask)
            }
            std::net::IpAddr::V6(v6) => {
                if let Some(v4) = v6.to_ipv4_mapped() {
                    return self.holds_on(iface, std::net::IpAddr::V4(v4));
                }
                let ip = u128::from(v6);
                self.v6.iter().any(|(on, net, length)| {
                    let mask = u128::MAX << (128 - u32::from(*length));
                    on == iface && ip & mask == net & mask
                })
            }
        }
    }
}

/// The name of the network interface with index `index`, by
/// `/sys/class/net/*/ifindex`: an IPv6 link-local peer's scope.
pub fn iface_named(index: u32) -> Option<String> {
    std::fs::read_dir("/sys/class/net")
        .ok()?
        .flatten()
        .find_map(|entry| {
            let at = std::fs::read_to_string(entry.path().join("ifindex")).ok()?;
            (at.trim().parse::<u32>().ok()? == index)
                .then(|| entry.file_name().to_string_lossy().into_owned())
        })
}

/// Whether a connection from `peer`, which arrived on the lamp's own
/// address `local`, is from the lamp's own network: loopback (the lamp
/// itself, or the owner's ssh tunnel); a link-local peer on a physical
/// interface, by its scope (`scope_name`, `physical`); or a peer on-link on
/// the same physical interface the connection came in on (`on_link` holds
/// only those). Judged by the interface it arrived on, never by the
/// address alone: ZeroTier's `zt*` has its own link-local addresses, and a
/// VPN its own private ones (Thirteen's P2s on #4521).
pub fn is_local_peer(
    peer: std::net::SocketAddr,
    local: std::net::SocketAddr,
    on_link: &OnLink,
    scope_name: impl Fn(u32) -> Option<String>,
    physical: impl Fn(&str) -> bool,
) -> bool {
    if is_local(peer.ip()) {
        return true;
    }
    if let std::net::SocketAddr::V6(v6) = peer
        && (v6.ip().segments()[0] & 0xffc0) == 0xfe80
    {
        let scope = match (v6.scope_id(), local) {
            (0, std::net::SocketAddr::V6(local)) => local.scope_id(),
            (scope, _) => scope,
        };
        return scope != 0 && scope_name(scope).is_some_and(|iface| physical(&iface));
    }
    on_link
        .iface_of(local.ip())
        .is_some_and(|iface| on_link.holds_on(iface, peer.ip()))
}
