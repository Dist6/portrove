use serde::Serialize;
use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io,
    mem::{size_of, zeroed},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::Path,
    process::Command,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{
        DUPLICATE_SAME_ACCESS, DuplicateHandle, ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA, HANDLE,
        INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
    },
    NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
        TCP_TABLE_OWNER_PID_LISTENER,
    },
    Networking::WinSock::{AF_INET, AF_INET6},
    Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        JobObjects::*,
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::*,
    },
};

pub fn hidden_command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

pub fn random_id() -> io::Result<String> {
    let mut bytes = [0_u8; 16];
    let result = unsafe {
        BCryptGenRandom(
            null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if result < 0 {
        return Err(io::Error::other(format!("BCryptGenRandom: {result:#x}")));
    }
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain([0]).collect()
}

fn handle(raw: HANDLE) -> io::Result<OwnedHandle> {
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

fn inheritable(file: &File) -> io::Result<OwnedHandle> {
    let mut duplicated = null_mut();
    let current = unsafe { GetCurrentProcess() };
    let ok = unsafe {
        DuplicateHandle(
            current,
            file.as_raw_handle(),
            current,
            &mut duplicated,
            0,
            1,
            DUPLICATE_SAME_ACCESS,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    handle(duplicated)
}

pub struct Job(OwnedHandle);

// Hold the original process object even if Windows later reuses its PID.
// SYNCHRONIZE only lets us observe exit, never modify or stop the bridge.
pub struct ProcessWatch(OwnedHandle);

impl ProcessWatch {
    pub fn open(pid: u32) -> io::Result<Self> {
        handle(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) }).map(Self)
    }

    pub fn exited(&self) -> bool {
        unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) == WAIT_OBJECT_0 }
    }
}

pub struct ChildProcess(OwnedHandle);

impl ChildProcess {
    pub fn exit_code(&self) -> Option<u32> {
        let handle = self.0.as_raw_handle();
        let mut code = 0;
        (unsafe {
            WaitForSingleObject(handle, 0) == WAIT_OBJECT_0
                && GetExitCodeProcess(handle, &mut code) != 0
        })
        .then_some(code)
    }
}

impl Job {
    pub fn new() -> io::Result<Self> {
        let job = handle(unsafe { CreateJobObjectW(null(), null()) })?;
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(job))
    }

    pub fn spawn(
        &self,
        program: &Path,
        args: &str,
        cwd: &Path,
        log: &File,
        overrides: &[(&str, String)],
    ) -> io::Result<ChildProcess> {
        let input = inheritable(&File::open("NUL")?)?;
        let output = inheritable(log)?;
        let handles = [input.as_raw_handle(), output.as_raw_handle()];
        let jobs = [self.0.as_raw_handle()];

        let mut bytes = 0;
        unsafe { InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut bytes) };
        let mut buffer = vec![0_usize; bytes.div_ceil(size_of::<usize>())];
        let list = buffer.as_mut_ptr().cast();
        if unsafe { InitializeProcThreadAttributeList(list, 2, 0, &mut bytes) } == 0 {
            return Err(io::Error::last_os_error());
        }

        let result = (|| {
            // Assign the job at creation time so a supervisor crash can't strand a suspended child.
            for (attribute, values) in [
                (PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles[..]),
                (PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs[..]),
            ] {
                if unsafe {
                    UpdateProcThreadAttribute(
                        list,
                        0,
                        attribute as usize,
                        values.as_ptr().cast(),
                        std::mem::size_of_val(values),
                        null_mut(),
                        null(),
                    )
                } == 0
                {
                    return Err(io::Error::last_os_error());
                }
            }

            let mut startup = STARTUPINFOEXW::default();
            startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            startup.StartupInfo.hStdInput = handles[0];
            startup.StartupInfo.hStdOutput = handles[1];
            startup.StartupInfo.hStdError = handles[1];
            startup.lpAttributeList = list;
            let mut process = PROCESS_INFORMATION::default();
            let mut command = OsString::from("\"");
            command.push(program);
            command.push("\" ");
            command.push(args);
            let mut command = wide(command);
            let app = wide(program);
            let directory = wide(cwd);
            let env = environment(overrides, program.ends_with("cmd.exe"));
            let ok = unsafe {
                CreateProcessW(
                    app.as_ptr(),
                    command.as_mut_ptr(),
                    null(),
                    null(),
                    1,
                    EXTENDED_STARTUPINFO_PRESENT | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
                    env.as_ptr().cast(),
                    directory.as_ptr(),
                    &startup.StartupInfo,
                    &mut process,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            drop(handle(process.hThread)?);
            Ok(ChildProcess(handle(process.hProcess)?))
        })();

        unsafe { DeleteProcThreadAttributeList(list) };
        result
    }

    pub fn stop(&self) -> io::Result<()> {
        if unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn pids(&self) -> io::Result<Vec<u32>> {
        let mut storage = vec![0_usize; 32];
        loop {
            let ok = unsafe {
                QueryInformationJobObject(
                    self.0.as_raw_handle(),
                    JobObjectBasicProcessIdList,
                    storage.as_mut_ptr().cast(),
                    (storage.len() * size_of::<usize>()) as u32,
                    null_mut(),
                )
            };
            let head = storage.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>();
            if ok != 0 {
                let count = unsafe { (*head).NumberOfProcessIdsInList as usize };
                let offset = std::mem::offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList);
                if count > (storage.len() * size_of::<usize>() - offset) / size_of::<usize>() {
                    return Err(io::Error::other("Windows returned an invalid PID list."));
                }
                let first = unsafe { storage.as_ptr().cast::<u8>().add(offset).cast::<usize>() };
                return Ok((0..count)
                    .map(|index| unsafe { *first.add(index) as u32 })
                    .collect());
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_MORE_DATA as i32) || storage.len() >= 131_072 {
                return Err(error);
            }
            storage.resize(storage.len() * 2, 0);
        }
    }

    pub fn cpu_ticks(&self) -> Option<i64> {
        let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { zeroed() };
        let ok = unsafe {
            QueryInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                null_mut(),
            )
        };
        (ok != 0).then_some(info.TotalUserTime + info.TotalKernelTime)
    }
}

// cmd.exe drops inherited variables longer than 8191 characters. Stale
// toolchain directories can push PATH over that limit on developer machines.
fn command_path(path: OsString) -> OsString {
    if path.encode_wide().count() <= 8191 {
        return path;
    }
    let dirs = std::env::split_paths(&path).filter(|dir| {
        !dir.is_absolute()
            || dir.to_string_lossy().starts_with(r"\\")
            || !matches!(dir.try_exists(), Ok(false))
    });
    std::env::join_paths(dirs).unwrap_or(path)
}

fn environment(overrides: &[(&str, String)], for_cmd: bool) -> Vec<u16> {
    let mut entries: Vec<_> = std::env::vars_os()
        .filter(|(key, _)| {
            !overrides
                .iter()
                .any(|(name, _)| key.eq_ignore_ascii_case(name))
        })
        .collect();
    entries.extend(
        overrides
            .iter()
            .map(|(key, value)| (OsString::from(key), OsString::from(value))),
    );
    entries.sort_by_cached_key(|(key, _)| key.to_string_lossy().to_uppercase());
    let mut block = Vec::new();
    for (mut key, mut value) in entries {
        if for_cmd && key.eq_ignore_ascii_case("PATH") {
            value = command_path(value);
        }
        key.push("=");
        key.push(value);
        block.extend(wide(key));
    }
    block.push(0);
    block
}

pub fn working_set(pid: u32) -> u64 {
    let Ok(process) =
        handle(unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid) })
    else {
        return 0;
    };
    let mut counters: PROCESS_MEMORY_COUNTERS = unsafe { zeroed() };
    let bytes = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    counters.cb = bytes;
    if unsafe { GetProcessMemoryInfo(process.as_raw_handle(), &mut counters, bytes) } == 0 {
        return 0;
    }
    counters.WorkingSetSize as u64
}

pub fn process_age(pid: u32) -> Option<u64> {
    use windows_sys::Win32::Foundation::FILETIME;
    let process = handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) }).ok()?;
    let mut times = [FILETIME::default(); 4];
    if unsafe {
        GetProcessTimes(
            process.as_raw_handle(),
            &mut times[0],
            &mut times[1],
            &mut times[2],
            &mut times[3],
        )
    } == 0
    {
        return None;
    }
    let start = ((u64::from(times[0].dwHighDateTime) << 32) | u64::from(times[0].dwLowDateTime))
        / 10_000_000;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs()
        + 11644473600;
    now.checked_sub(start)
}

pub fn process_name(pid: u32) -> Option<String> {
    let process = handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) }).ok()?;
    let mut path = vec![0_u16; 32768];
    let mut size = path.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut size)
    };
    if ok == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&path[..size as usize]);
    Path::new(&path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

pub fn process_inventory() -> Result<serde_json::Value, String> {
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error().to_string());
    }
    let snapshot = handle(raw).map_err(|error| error.to_string())?;
    let mut entry: PROCESSENTRY32W = unsafe { zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut ok = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    let mut processes = Vec::new();
    while ok != 0 {
        let pid = entry.th32ProcessID;
        let name = String::from_utf16_lossy(
            &entry.szExeFile[..entry
                .szExeFile
                .iter()
                .position(|ch| *ch == 0)
                .unwrap_or(entry.szExeFile.len())],
        );
        processes.push(serde_json::json!({ "pid": pid, "parent_pid": entry.th32ParentProcessID, "name": name, "ram": working_set(pid) }));
        ok = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    Ok(serde_json::json!(processes))
}

#[derive(Clone, Copy, Serialize)]
pub struct Listener {
    pub ip: IpAddr,
    pub port: u16,
    pub pid: u32,
}

impl Listener {
    pub fn local_addr(self) -> SocketAddr {
        let ip = match self.ip {
            IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
            ip => ip,
        };
        SocketAddr::new(ip, self.port)
    }
}

fn tcp_table<T>(family: u32, row: impl Fn(T) -> Listener) -> Vec<Listener> {
    let mut bytes = 0;
    let mut table = Vec::<u32>::new();
    loop {
        let address = if table.is_empty() {
            null_mut()
        } else {
            table.as_mut_ptr().cast()
        };
        match unsafe {
            GetExtendedTcpTable(
                address,
                &mut bytes,
                0,
                family,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        } {
            0 => break,
            ERROR_INSUFFICIENT_BUFFER => {
                table.resize((bytes as usize).div_ceil(size_of::<u32>()), 0)
            }
            _ => return Vec::new(),
        }
    }
    let Some(count) = table.first() else {
        return Vec::new();
    };
    let rows = unsafe { table.as_ptr().add(1).cast::<T>() };
    (0..*count as usize)
        .map(|index| row(unsafe { rows.add(index).read_unaligned() }))
        .collect()
}

pub fn listeners() -> Vec<Listener> {
    let mut rows = tcp_table(AF_INET as u32, |r: MIB_TCPROW_OWNER_PID| Listener {
        ip: IpAddr::V4(Ipv4Addr::from(r.dwLocalAddr.to_ne_bytes())),
        port: u16::from_be(r.dwLocalPort as u16),
        pid: r.dwOwningPid,
    });
    rows.extend(tcp_table(AF_INET6 as u32, |r: MIB_TCP6ROW_OWNER_PID| {
        Listener {
            ip: IpAddr::V6(Ipv6Addr::from(r.ucLocalAddr)),
            port: u16::from_be(r.dwLocalPort as u16),
            pid: r.dwOwningPid,
        }
    }));
    rows.sort_by_key(|r| (r.port, r.pid, r.ip));
    rows
}

#[cfg(feature = "slint-ui")]
pub fn private_ipv4() -> Vec<Ipv4Addr> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetIpAddrTable, MIB_IPADDRROW_XP};
    let mut len = 0;
    if unsafe { GetIpAddrTable(null_mut(), &mut len, 0) } != ERROR_INSUFFICIENT_BUFFER {
        return vec![];
    }
    let mut buf = vec![0u32; (len as usize).div_ceil(4)];
    if buf.is_empty() || unsafe { GetIpAddrTable(buf.as_mut_ptr().cast(), &mut len, 0) } != 0 {
        return vec![];
    }
    let mut ips: Vec<_> = buf[1..]
        .as_chunks::<{ size_of::<MIB_IPADDRROW_XP>() / 4 }>()
        .0
        .iter()
        .take(buf[0] as usize)
        .map(|row| Ipv4Addr::from(row[0].to_ne_bytes()))
        .filter(Ipv4Addr::is_private)
        .collect();
    ips.sort_unstable();
    ips.dedup();
    ips
}
