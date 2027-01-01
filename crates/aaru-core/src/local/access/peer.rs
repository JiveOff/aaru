//! Which program is at the other end of a connection inside this computer.

use std::net::SocketAddr;

/// The name of its file. `peer`: its end of the connection, and `here`: ours. Only asks the
/// system: the program itself is not touched.
pub fn program(peer: SocketAddr, here: SocketAddr) -> Option<String> {
    system::program(peer, here)
}

#[cfg(windows)]
mod system {
    use std::net::SocketAddr;
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_CONNECTIONS,
    };
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };

    /// The size of a row, in numbers of 32 bits.
    const ROW: usize = size_of::<MIB_TCPROW_OWNER_PID>() / size_of::<u32>();

    pub fn program(peer: SocketAddr, here: SocketAddr) -> Option<String> {
        let table = connections()?;
        let (count, rows) = table.split_first()?;
        // State, address and port of its end, address and port of ours, process.
        let mut rows = rows.as_chunks::<ROW>().0.iter().take(*count as usize);
        // The port is in the order of the network, in the first two bytes.
        let port = |field: u32| u16::from_be(field as u16);
        let row = rows.find(|row| port(row[2]) == peer.port() && port(row[4]) == here.port())?;
        let path = path(row[5])?;
        Some(Path::new(&path).file_name()?.to_string_lossy().into_owned())
    }

    /// The number of rows, then the rows.
    fn connections() -> Option<Vec<u32>> {
        let mut table: Vec<u32> = Vec::new();
        // It may grow between two calls.
        for _ in 0..5 {
            let mut size = size_of_val(table.as_slice()) as u32;
            let buffer = if table.is_empty() {
                ptr::null_mut()
            } else {
                table.as_mut_ptr().cast()
            };
            // SAFETY: `size` is that of `buffer`, which is only written to within it.
            let error = unsafe {
                GetExtendedTcpTable(
                    buffer,
                    &mut size,
                    0,
                    u32::from(AF_INET),
                    TCP_TABLE_OWNER_PID_CONNECTIONS,
                    0,
                )
            };
            match error {
                NO_ERROR if !table.is_empty() => return Some(table),
                ERROR_INSUFFICIENT_BUFFER => table = vec![0; size as usize / 4 + 16 * ROW],
                _ => return None,
            }
        }
        None
    }

    fn path(process: u32) -> Option<String> {
        let mut path = [0_u16; 1024];
        let mut length = path.len() as u32;
        // SAFETY: `length` is that of `path`, and the handle is valid, then closed once.
        let found = unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
            if process.is_null() {
                return None;
            }
            let found = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                path.as_mut_ptr(),
                &mut length,
            );
            CloseHandle(process);
            found
        };
        (found != 0).then(|| String::from_utf16_lossy(&path[..length as usize]))
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::fs;
    use std::net::SocketAddr;

    pub fn program(peer: SocketAddr, here: SocketAddr) -> Option<String> {
        let ports = (peer.port(), here.port());
        // A program may use an IPv6 socket to reach an IPv4 address.
        let tables = ["/proc/net/tcp", "/proc/net/tcp6"];
        let socket = tables.iter().find_map(|table| {
            let table = fs::read_to_string(table).ok()?;
            socket(&table, ports)
        })?;
        let programs = fs::read_dir("/proc").ok()?.flatten();
        let mut programs = programs.map(|program| program.path());
        let has_it = |link: fs::DirEntry| {
            fs::read_link(link.path()).is_ok_and(|to| to.to_string_lossy() == socket)
        };
        let program = programs.find(|program| {
            let links = fs::read_dir(program.join("fd"));
            links.is_ok_and(|links| links.flatten().any(has_it))
        })?;
        let file = fs::read_link(program.join("exe")).ok()?;
        Some(file.file_name()?.to_string_lossy().into_owned())
    }

    /// As it is called among the files of its program.
    pub(super) fn socket(table: &str, (peer, here): (u16, u16)) -> Option<String> {
        let port = |address: &str| u16::from_str_radix(address.rsplit(':').next()?, 16).ok();
        table.lines().skip(1).find_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let ports = (port(fields.get(1)?)?, port(fields.get(2)?)?);
            (ports == (peer, here)).then(|| Some(format!("socket:[{}]", fields.get(9)?)))?
        })
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod system {
    use std::net::SocketAddr;

    pub fn program(_: SocketAddr, _: SocketAddr) -> Option<String> {
        None
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::net::{Ipv4Addr, TcpListener, TcpStream};

    #[test]
    fn finds_the_program_of_a_connection() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let here = listener.local_addr().unwrap();
        let client = TcpStream::connect(here).unwrap();
        let own = std::env::current_exe().unwrap();
        let own = own.file_name().unwrap().to_string_lossy().into_owned();
        let found = super::program(client.local_addr().unwrap(), here);
        assert_eq!(found, Some(own));
    }
}
