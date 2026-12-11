//! Shared test-only process and logical-store resource sampling.

#[cfg(windows)]
use windows_sys::Win32::Foundation::FILETIME;
#[cfg(windows)]
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

/// 递归统计测试目录的普通文件逻辑长度，跳过符号链接和特殊文件。
pub(super) fn directory_bytes(path: &std::path::Path) -> std::io::Result<u64> {
    std::fs::read_dir(path)?.try_fold(0_u64, |total, entry| {
        let entry = entry?;
        let kind = entry.file_type()?;
        let bytes = if kind.is_dir() {
            directory_bytes(&entry.path())?
        } else if kind.is_file() {
            entry.metadata()?.len()
        } else {
            0
        };
        total.checked_add(bytes).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "logical byte count overflow",
            )
        })
    })
}

#[cfg(unix)]
pub(super) fn process_cpu_micros() -> u128 {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // 安全边界：getrusage 会初始化当前进程的可写结构体。
    let result = unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) };
    assert_eq!(result, 0, "getrusage failed");
    // 安全边界：返回值为成功时，usage 已完成初始化。
    let usage = unsafe { usage.assume_init() };
    let micros = |time: libc::timeval| {
        u128::try_from(time.tv_sec).unwrap_or_default() * 1_000_000
            + u128::try_from(time.tv_usec).unwrap_or_default()
    };
    micros(usage.ru_utime) + micros(usage.ru_stime)
}

#[cfg(windows)]
pub(super) fn process_cpu_micros() -> u128 {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // 安全边界：Windows API 将四个 FILETIME 写入调用方提供的结构体。
    let result = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    assert_ne!(result, 0, "GetProcessTimes failed");
    let micros = |time: FILETIME| {
        let ticks = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
        u128::from(ticks / 10)
    };
    micros(kernel) + micros(user)
}

#[cfg(not(any(unix, windows)))]
pub(super) fn process_cpu_micros() -> u128 {
    0
}

#[cfg(unix)]
pub(super) fn process_peak_rss_bytes() -> u64 {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // 安全边界：getrusage 会初始化当前进程的可写结构体。
    let result = unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) };
    assert_eq!(result, 0, "getrusage failed");
    // 安全边界：返回值为成功时，usage 已完成初始化。
    let usage = unsafe { usage.assume_init() };
    let rss = u64::try_from(usage.ru_maxrss).unwrap_or_default();
    if cfg!(target_os = "macos") {
        rss
    } else {
        rss.saturating_mul(1024)
    }
}

#[cfg(windows)]
pub(super) fn process_peak_rss_bytes() -> u64 {
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..PROCESS_MEMORY_COUNTERS::default()
    };
    let size = counters.cb;
    // 安全边界：Windows API 将进程工作集计数写入已初始化的结构体。
    let result = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    assert_ne!(result, 0, "GetProcessMemoryInfo failed");
    counters.PeakWorkingSetSize as u64
}

#[cfg(not(any(unix, windows)))]
pub(super) fn process_peak_rss_bytes() -> u64 {
    0
}
