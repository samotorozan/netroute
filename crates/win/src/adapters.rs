//! Adapter discovery and byte counters.

use crate::{WinError, check};
use netroute_core::adapters::{Adapter, classify};
use std::net::Ipv4Addr;
use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
    GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, GetIfEntry2, IP_ADAPTER_ADDRESSES_LH,
    MIB_IF_ROW2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR, SOCKADDR_IN};

/// Lists IPv4-capable adapters with their GUID, alias, kind, state, address and gateway.
pub fn list() -> Result<Vec<Adapter>, WinError> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 16 * 1024;
    // u64 storage keeps the buffer aligned for IP_ADAPTER_ADDRESSES_LH.
    let mut buf: Vec<u64>;
    loop {
        buf = vec![0u64; (size as usize).div_ceil(8)];
        let head = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: `buf` holds at least `size` writable, 8-byte aligned bytes; Windows
        // fills it with a linked list that stays inside the buffer.
        let rc =
            unsafe { GetAdaptersAddresses(AF_INET.0 as u32, flags, None, Some(head), &mut size) };
        if rc == ERROR_BUFFER_OVERFLOW.0 {
            continue;
        }
        check("GetAdaptersAddresses", rc)?;
        break;
    }

    let mut out = Vec::new();
    let mut cur = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !cur.is_null() {
        // SAFETY: `cur` points into `buf`, which outlives this loop; every pointer
        // and string in the node was written by GetAdaptersAddresses.
        let a = unsafe { &*cur };
        let text = |p: windows::core::PWSTR| unsafe { p.to_string() }.unwrap_or_default();
        // SAFETY: AdapterName is a NUL-terminated ANSI GUID string.
        let guid = unsafe { a.AdapterName.to_string() }.unwrap_or_default();
        let description = text(a.Description);
        out.push(Adapter {
            guid,
            alias: text(a.FriendlyName),
            kind: classify(a.IfType, &description),
            description,
            // SAFETY: both union views are plain integers; IfIndex is valid for IPv4.
            if_index: unsafe { a.Anonymous1.Anonymous.IfIndex },
            up: a.OperStatus == IfOperStatusUp,
            // SAFETY: list pointers are null or point to nodes inside `buf`.
            ipv4: unsafe { a.FirstUnicastAddress.as_ref() }
                .and_then(|u| unsafe { ipv4(u.Address.lpSockaddr) }),
            gateway: unsafe { a.FirstGatewayAddress.as_ref() }
                .and_then(|g| unsafe { ipv4(g.Address.lpSockaddr) }),
        });
        cur = a.Next;
    }
    Ok(out)
}

/// # Safety
/// `sa` must be null or point to a valid SOCKADDR.
unsafe fn ipv4(sa: *const SOCKADDR) -> Option<String> {
    if sa.is_null() {
        return None;
    }
    // SAFETY: caller guarantees validity; we only reinterpret after checking the family.
    unsafe {
        if (*sa).sa_family != AF_INET {
            return None;
        }
        let sin = &*sa.cast::<SOCKADDR_IN>();
        let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.S_un.S_addr));
        (!ip.is_unspecified()).then(|| ip.to_string())
    }
}

/// Raw `in + out` octet counter of an interface (by index).
pub fn octets(if_index: u32) -> Result<u64, WinError> {
    let (i, o) = octets_in_out(if_index)?;
    Ok(i.wrapping_add(o))
}

/// Raw `(in, out)` octet counters of an interface (by index).
pub fn octets_in_out(if_index: u32) -> Result<(u64, u64), WinError> {
    let mut row = MIB_IF_ROW2 {
        InterfaceIndex: if_index,
        ..Default::default()
    };
    // SAFETY: `row` is a valid MIB_IF_ROW2 with InterfaceIndex set, as the API requires.
    let rc = unsafe { GetIfEntry2(&mut row) };
    if rc != ERROR_SUCCESS {
        return Err(WinError::Api {
            call: "GetIfEntry2",
            code: rc.0,
        });
    }
    Ok((row.InOctets, row.OutOctets))
}
