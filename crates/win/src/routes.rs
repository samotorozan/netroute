//! Native IPv4 routes (Valve bypass) and interface metrics. Needs elevation.
//!
//! Routes created here live only in the active store: they disappear on reboot.

use crate::{WinError, check};
use std::net::Ipv4Addr;
use windows::Win32::Foundation::ERROR_OBJECT_ALREADY_EXISTS;
use windows::Win32::NetworkManagement::IpHelper::{
    CreateIpForwardEntry2, DeleteIpForwardEntry2, FreeMibTable, GetIpForwardTable2,
    GetIpInterfaceEntry, InitializeIpForwardEntry, MIB_IPFORWARD_ROW2, MIB_IPFORWARD_TABLE2,
    MIB_IPINTERFACE_ROW, SetIpInterfaceEntry,
};
use windows::Win32::Networking::WinSock::{AF_INET, IN_ADDR, IN_ADDR_0, MIB_IPPROTO_NETMGMT};

/// Parses `a.b.c.d/len` into the network address and prefix length.
pub fn parse_prefix(s: &str) -> Result<(Ipv4Addr, u8), WinError> {
    let bad = || WinError::BadPrefix(s.to_owned());
    let (ip, len) = s.split_once('/').ok_or_else(bad)?;
    let ip: Ipv4Addr = ip.parse().map_err(|_| bad())?;
    let len: u8 = len.parse().map_err(|_| bad())?;
    if len > 32 {
        return Err(bad());
    }
    Ok((ip, len))
}

fn in_addr(ip: Ipv4Addr) -> IN_ADDR {
    IN_ADDR {
        S_un: IN_ADDR_0 {
            S_addr: u32::from(ip).to_be(),
        },
    }
}

/// Adds `prefix` via `next_hop` on interface `if_index`. An existing identical route is fine.
pub fn add(prefix: &str, if_index: u32, next_hop: Ipv4Addr, metric: u32) -> Result<(), WinError> {
    let (net, len) = parse_prefix(prefix)?;
    let mut row = MIB_IPFORWARD_ROW2::default();
    // SAFETY: `row` is a valid, writable MIB_IPFORWARD_ROW2.
    unsafe { InitializeIpForwardEntry(&mut row) };
    row.InterfaceIndex = if_index;
    row.DestinationPrefix.PrefixLength = len;
    row.DestinationPrefix.Prefix.si_family = AF_INET;
    row.DestinationPrefix.Prefix.Ipv4.sin_family = AF_INET;
    row.DestinationPrefix.Prefix.Ipv4.sin_addr = in_addr(net);
    row.NextHop.si_family = AF_INET;
    row.NextHop.Ipv4.sin_family = AF_INET;
    row.NextHop.Ipv4.sin_addr = in_addr(next_hop);
    row.Metric = metric;
    row.Protocol = MIB_IPPROTO_NETMGMT;
    // SAFETY: `row` is fully initialized above.
    let rc = unsafe { CreateIpForwardEntry2(&row) };
    if rc == ERROR_OBJECT_ALREADY_EXISTS {
        return Ok(());
    }
    check("CreateIpForwardEntry2", rc.0)
}

/// Deletes every route to exactly `prefix`, on any interface. Returns how many were removed.
pub fn delete_all(prefix: &str) -> Result<usize, WinError> {
    let (net, len) = parse_prefix(prefix)?;
    delete_matching(|n, l| n == net && l == len)
}

/// Deletes routes to any of `prefixes` in one table pass. Returns how many were removed.
pub fn delete_many(prefixes: &[String]) -> Result<usize, WinError> {
    let parsed = prefixes
        .iter()
        .map(|p| parse_prefix(p))
        .collect::<Result<Vec<_>, _>>()?;
    delete_matching(|n, l| parsed.iter().any(|&(pn, pl)| pn == n && pl == l))
}

fn delete_matching(want: impl Fn(Ipv4Addr, u8) -> bool) -> Result<usize, WinError> {
    let mut table: *mut MIB_IPFORWARD_TABLE2 = std::ptr::null_mut();
    // SAFETY: Windows allocates the table; we free it with FreeMibTable below.
    check(
        "GetIpForwardTable2",
        unsafe { GetIpForwardTable2(AF_INET, &mut table) }.0,
    )?;
    let mut removed = 0;
    let mut first_err = None;
    // SAFETY: on success `table` points to NumEntries rows laid out after the header.
    unsafe {
        let rows =
            std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        for row in rows {
            let p = &row.DestinationPrefix;
            let net = Ipv4Addr::from(u32::from_be(p.Prefix.Ipv4.sin_addr.S_un.S_addr));
            if p.Prefix.si_family == AF_INET && want(net, p.PrefixLength) {
                match check("DeleteIpForwardEntry2", DeleteIpForwardEntry2(row).0) {
                    Ok(()) => removed += 1,
                    Err(e) => {
                        first_err.get_or_insert(e);
                    }
                }
            }
        }
        FreeMibTable(table.cast());
    }
    match first_err {
        Some(e) if removed == 0 => Err(e),
        _ => Ok(removed),
    }
}

/// Sets a fixed IPv4 interface metric (turns off automatic metric).
pub fn set_interface_metric(if_index: u32, metric: u32) -> Result<(), WinError> {
    let mut row = MIB_IPINTERFACE_ROW {
        Family: AF_INET,
        InterfaceIndex: if_index,
        ..Default::default()
    };
    // SAFETY: Family and InterfaceIndex are set, as GetIpInterfaceEntry requires.
    check(
        "GetIpInterfaceEntry",
        unsafe { GetIpInterfaceEntry(&mut row) }.0,
    )?;
    if !row.UseAutomaticMetric && row.Metric == metric {
        return Ok(());
    }
    row.UseAutomaticMetric = false;
    row.Metric = metric;
    row.SitePrefixLength = 0; // must be 0 for IPv4 when setting
    // SAFETY: `row` came from GetIpInterfaceEntry and is still valid.
    check(
        "SetIpInterfaceEntry",
        unsafe { SetIpInterfaceEntry(&mut row) }.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_prefixes() {
        assert_eq!(
            parse_prefix("155.133.248.0/24").expect("ok"),
            (Ipv4Addr::new(155, 133, 248, 0), 24)
        );
        for bad in ["155.133.248.0", "1.2.3/24", "1.2.3.4/33", "x/1"] {
            assert!(parse_prefix(bad).is_err(), "{bad}");
        }
    }
}
