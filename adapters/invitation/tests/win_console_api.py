"""Small Windows-only ctypes binding for the system ConPTY API."""
import ctypes as c
from ctypes import wintypes as w
from contextlib import contextmanager

K = c.WinDLL("kernel32", use_last_error=True)
SIZE_T = c.c_size_t
VOID_P = c.c_void_p
HANDLE_P = c.POINTER(w.HANDLE)
DWORD_P = c.POINTER(w.DWORD)
WAIT_OBJECT_0 = 0
WAIT_TIMEOUT = 258
EXTENDED_STARTUPINFO_PRESENT = 0x00080000
CREATE_SUSPENDED = 0x00000004
STARTF_USESTDHANDLES = 0x00000100
GENERIC_READ_WRITE = 0xC0000000
FILE_SHARE_READ_WRITE = 3
OPEN_EXISTING = 3
INVALID_HANDLE_VALUE = c.c_void_p(-1).value
PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE = 0x00020016
JOB_OBJECT_EXTENDED_LIMIT_INFORMATION = 9
JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x00002000


class SECURITY_ATTRIBUTES(c.Structure):
    _fields_ = [
        ("nLength", w.DWORD), ("lpSecurityDescriptor", VOID_P),
        ("bInheritHandle", w.BOOL),
    ]


class COORD(c.Structure):
    _fields_ = [("X", w.SHORT), ("Y", w.SHORT)]


class STARTUPINFO(c.Structure):
    _fields_ = [
        ("cb", w.DWORD), ("lpReserved", w.LPWSTR), ("lpDesktop", w.LPWSTR),
        ("lpTitle", w.LPWSTR), ("dwX", w.DWORD), ("dwY", w.DWORD),
        ("dwXSize", w.DWORD), ("dwYSize", w.DWORD),
        ("dwXCountChars", w.DWORD), ("dwYCountChars", w.DWORD),
        ("dwFillAttribute", w.DWORD), ("dwFlags", w.DWORD),
        ("wShowWindow", w.WORD), ("cbReserved2", w.WORD),
        ("lpReserved2", c.POINTER(w.BYTE)), ("hStdInput", w.HANDLE),
        ("hStdOutput", w.HANDLE), ("hStdError", w.HANDLE),
    ]


class STARTUPINFOEX(c.Structure):
    _fields_ = [("StartupInfo", STARTUPINFO), ("lpAttributeList", VOID_P)]


class PROCESS_INFORMATION(c.Structure):
    _fields_ = [
        ("hProcess", w.HANDLE), ("hThread", w.HANDLE),
        ("dwProcessId", w.DWORD), ("dwThreadId", w.DWORD),
    ]


class BASIC_LIMIT(c.Structure):
    _fields_ = [
        ("PerProcessUserTimeLimit", c.c_int64), ("PerJobUserTimeLimit", c.c_int64),
        ("LimitFlags", w.DWORD), ("MinimumWorkingSetSize", SIZE_T),
        ("MaximumWorkingSetSize", SIZE_T), ("ActiveProcessLimit", w.DWORD),
        ("Affinity", SIZE_T), ("PriorityClass", w.DWORD), ("SchedulingClass", w.DWORD),
    ]


class IO_COUNTERS(c.Structure):
    _fields_ = [(name, c.c_uint64) for name in (
        "ReadOperationCount", "WriteOperationCount", "OtherOperationCount",
        "ReadTransferCount", "WriteTransferCount", "OtherTransferCount",
    )]


class EXTENDED_LIMIT(c.Structure):
    _fields_ = [
        ("BasicLimitInformation", BASIC_LIMIT), ("IoInfo", IO_COUNTERS),
        ("ProcessMemoryLimit", SIZE_T), ("JobMemoryLimit", SIZE_T),
        ("PeakProcessMemoryUsed", SIZE_T), ("PeakJobMemoryUsed", SIZE_T),
    ]


def api(name, result, *arguments):
    function = getattr(K, name)
    function.restype = result
    function.argtypes = arguments
    return function


create_pipe = api("CreatePipe", w.BOOL, HANDLE_P, HANDLE_P, VOID_P, w.DWORD)
create_console = api("CreatePseudoConsole", c.c_long, COORD, w.HANDLE,
                     w.HANDLE, w.DWORD, HANDLE_P)
close_console = api("ClosePseudoConsole", None, w.HANDLE)
init_attributes = api("InitializeProcThreadAttributeList", w.BOOL, VOID_P,
                      w.DWORD, w.DWORD, c.POINTER(SIZE_T))
update_attributes = api("UpdateProcThreadAttribute", w.BOOL, VOID_P, w.DWORD,
                        SIZE_T, VOID_P, SIZE_T, VOID_P, c.POINTER(SIZE_T))
delete_attributes = api("DeleteProcThreadAttributeList", None, VOID_P)
create_process = api("CreateProcessW", w.BOOL, w.LPCWSTR, w.LPWSTR,
                     VOID_P, VOID_P, w.BOOL, w.DWORD, VOID_P, w.LPCWSTR,
                     c.POINTER(STARTUPINFO), c.POINTER(PROCESS_INFORMATION))
close_handle = api("CloseHandle", w.BOOL, w.HANDLE)
read_file = api("ReadFile", w.BOOL, w.HANDLE, VOID_P, w.DWORD, DWORD_P, VOID_P)
write_file = api("WriteFile", w.BOOL, w.HANDLE, VOID_P, w.DWORD, DWORD_P, VOID_P)
wait_process = api("WaitForSingleObject", w.DWORD, w.HANDLE, w.DWORD)
exit_code = api("GetExitCodeProcess", w.BOOL, w.HANDLE, DWORD_P)
resume_thread = api("ResumeThread", w.DWORD, w.HANDLE)
terminate_process = api("TerminateProcess", w.BOOL, w.HANDLE, w.UINT)
create_job = api("CreateJobObjectW", w.HANDLE, VOID_P, w.LPCWSTR)
set_job = api("SetInformationJobObject", w.BOOL, w.HANDLE, c.c_int, VOID_P, w.DWORD)
assign_job = api("AssignProcessToJobObject", w.BOOL, w.HANDLE, w.HANDLE)
get_std_handle = api("GetStdHandle", w.HANDLE, w.DWORD)
set_std_handle = api("SetStdHandle", w.BOOL, w.DWORD, w.HANDLE)
create_file = api("CreateFileW", w.HANDLE, w.LPCWSTR, w.DWORD, w.DWORD,
                  c.POINTER(SECURITY_ATTRIBUTES), w.DWORD, w.DWORD, w.HANDLE)
get_console_mode = api("GetConsoleMode", w.BOOL, w.HANDLE, DWORD_P)
write_console = api("WriteConsoleW", w.BOOL, w.HANDLE, w.LPCWSTR, w.DWORD,
                    DWORD_P, VOID_P)


def require(result, operation):
    if not result:
        # Numeric error only, never arguments or child command-line data.
        raise AssertionError(f"{operation} failed with Win32 error {c.get_last_error()}")
    return result


def pipe():
    read, write = w.HANDLE(), w.HANDLE()
    require(create_pipe(c.byref(read), c.byref(write), None, 0), "CreatePipe")
    return read.value, write.value


def console_modes():
    modes = []
    for number in (-10, -11, -12):
        mode = w.DWORD()
        require(get_console_mode(get_std_handle(number), c.byref(mode)),
                f"GetConsoleMode({number})")
        modes.append(mode.value)
    return tuple(modes)


@contextmanager
def bind_console_handles():
    # GitHub runners can start with redirected/invalid standard handles.
    # Open the buffers of this process's already-attached ConPTY explicitly;
    # never create a new console, redirect to pipes, or change its modes.
    attributes = SECURITY_ATTRIBUTES(c.sizeof(SECURITY_ATTRIBUTES), None, True)
    handles = []
    old = [get_std_handle(number) for number in (-10, -11, -12)]
    try:
        for number, device in ((-10, "CONIN$"), (-11, "CONOUT$"), (-12, "CONOUT$")):
            handle = create_file(device, GENERIC_READ_WRITE, FILE_SHARE_READ_WRITE,
                                 c.byref(attributes), OPEN_EXISTING, 0, None)
            require(handle not in (None, INVALID_HANDLE_VALUE), f"CreateFileW({device})")
            handles.append(handle)
            require(set_std_handle(number, handle), f"SetStdHandle({number})")
        yield tuple(handles)
    finally:
        for number, previous in zip((-10, -11, -12), old):
            set_std_handle(number, previous)
        for handle in handles:
            close_handle(handle)


def console_message(handle, message):
    text = message + "\r\n"
    written = w.DWORD()
    require(write_console(handle, text, len(text), c.byref(written), None), "WriteConsoleW")
    require(written.value == len(text), "complete console message")


def run_console_child(argv, handles):
    """Use the same native console with explicit inheritable console handles."""
    import subprocess

    info = STARTUPINFO()
    info.cb = c.sizeof(info)
    info.dwFlags = STARTF_USESTDHANDLES
    info.hStdInput, info.hStdOutput, info.hStdError = handles
    proc = PROCESS_INFORMATION()
    command = c.create_unicode_buffer(subprocess.list2cmdline(argv))
    require(create_process(argv[0], command, None, None, True, 0,
                           None, None, c.byref(info), c.byref(proc)),
            "CreateProcessW(real CLI)")
    try:
        # This observer and the real child belong to the parent's kill-on-
        # close job. The outer fixture enforces its bounded settlement.
        require(wait_process(proc.hProcess, 0xFFFFFFFF) == WAIT_OBJECT_0,
                "WaitForSingleObject(real CLI)")
        status = w.DWORD()
        require(exit_code(proc.hProcess, c.byref(status)), "GetExitCodeProcess(real CLI)")
        return status.value
    finally:
        close_handle(proc.hThread)
        close_handle(proc.hProcess)


def job():
    handle = require(create_job(None, None), "CreateJobObjectW")
    try:
        limits = EXTENDED_LIMIT()
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        require(set_job(handle, JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                        c.byref(limits), c.sizeof(limits)), "SetInformationJobObject")
        return handle
    except BaseException:
        close_handle(handle)
        raise


def spawn(console, argv, job_handle):
    """Attach the observer and its child to one native pseudoconsole."""
    import subprocess

    size = SIZE_T()
    init_attributes(None, 1, 0, c.byref(size))
    require(size.value, "attribute list size")
    storage = c.create_string_buffer(size.value)
    attributes = c.cast(storage, VOID_P)
    require(init_attributes(attributes, 1, 0, c.byref(size)), "InitializeProcThreadAttributeList")
    proc = PROCESS_INFORMATION()
    try:
        require(update_attributes(attributes, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
                                  console, c.sizeof(w.HANDLE), None, None),
                "UpdateProcThreadAttribute")
        info = STARTUPINFOEX()
        info.StartupInfo.cb = c.sizeof(info)
        info.lpAttributeList = attributes
        command = c.create_unicode_buffer(subprocess.list2cmdline(argv))
        require(create_process(argv[0], command, None, None, False,
                               EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED,
                               None, None, c.byref(info.StartupInfo), c.byref(proc)),
                "CreateProcessW")
        # The child cannot create any descendant before it is in the
        # fixture-owned kill-on-close job.
        require(assign_job(job_handle, proc.hProcess), "AssignProcessToJobObject")
        require(resume_thread(proc.hThread) != 0xFFFFFFFF, "ResumeThread")
        return proc.hProcess
    except BaseException:
        if proc.hProcess:
            terminate_process(proc.hProcess, 1)
            wait_process(proc.hProcess, 5000)
            close_handle(proc.hProcess)
        raise
    finally:
        if proc.hThread:
            close_handle(proc.hThread)
        delete_attributes(attributes)
