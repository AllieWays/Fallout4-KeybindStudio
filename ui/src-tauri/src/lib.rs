use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader};
use std::net::TcpStream;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindow};

#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;
#[cfg(windows)]
const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: i32 = 9;
#[cfg(windows)]
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x00002000;

#[cfg(windows)]
#[repr(C)]
struct IoCounters {
    read_operation_count: u64,
    write_operation_count: u64,
    other_operation_count: u64,
    read_transfer_count: u64,
    write_transfer_count: u64,
    other_transfer_count: u64,
}

#[cfg(windows)]
#[repr(C)]
struct JobObjectBasicLimitInformation {
    per_process_user_time_limit: i64,
    per_job_user_time_limit: i64,
    limit_flags: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[cfg(windows)]
#[repr(C)]
struct JobObjectExtendedLimitInformation {
    basic_limit_information: JobObjectBasicLimitInformation,
    io_info: IoCounters,
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_used: usize,
    peak_job_memory_used: usize,
}

#[cfg(windows)]
struct SidecarJob(isize);

#[cfg(windows)]
impl Drop for SidecarJob {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                CloseHandle(self.0);
            }
            self.0 = 0;
        }
    }
}

struct SidecarChild {
    child: Mutex<Option<Child>>,
    #[cfg(windows)]
    job: Mutex<Option<SidecarJob>>,
}

#[cfg(windows)]
fn attach_kill_on_close_job(child: &Child) -> Option<SidecarJob> {
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job == 0 {
            return None;
        }
        let mut info: JobObjectExtendedLimitInformation = std::mem::zeroed();
        info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
            &mut info as *mut _ as *mut std::ffi::c_void,
            std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
        );
        if ok == 0 {
            CloseHandle(job);
            return None;
        }
        let assigned = AssignProcessToJobObject(job, child.as_raw_handle() as isize);
        if assigned == 0 {
            CloseHandle(job);
            return None;
        }
        Some(SidecarJob(job))
    }
}

#[cfg(windows)]
fn kill_process_tree(pid: u32) {
    let mut cmd = Command::new("taskkill");
    cmd.args(["/F", "/T", "/PID", &pid.to_string()]);
    cmd.creation_flags(CREATE_NO_WINDOW);
    let _ = cmd.output();
}

fn spawn_backend_sidecar() -> SidecarChild {
    // Reuse an already-running backend on 127.0.0.1:8742 (e.g. dev mode)
    let already_up = "127.0.0.1:8742"
        .parse()
        .ok()
        .map(|addr| TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok())
        .unwrap_or(false);
    if already_up {
        return SidecarChild {
            child: Mutex::new(None),
            #[cfg(windows)]
            job: Mutex::new(None),
        };
    }

    let bin = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .and_then(|exe_dir| {
            [
                exe_dir.join("fo4ks-backend.exe"),
                exe_dir
                    .join("binaries")
                    .join("fo4ks-backend-x86_64-pc-windows-msvc.exe"),
            ]
            .into_iter()
            .find(|p| p.is_file())
        });

    let spawned = bin.and_then(|path| {
        let mut cmd = Command::new(path);
        cmd.arg("--no-browser");
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn().ok()
    });

    #[cfg(windows)]
    let job = spawned.as_ref().and_then(attach_kill_on_close_job);

    SidecarChild {
        child: Mutex::new(spawned),
        #[cfg(windows)]
        job: Mutex::new(job),
    }
}

const PIPE_NAME: &str = r"\\.\pipe\FO4KeybindStudio";
const HOTKEY_ID_CLICK_THROUGH: i32 = 1;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_NOREPEAT: u32 = 0x4000;
const VK_F9: u32 = 0x78;
const WM_HOTKEY: u32 = 0x0312;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_LAYERED: isize = 0x00080000;
const LWA_ALPHA: u32 = 0x00000002;

#[cfg(windows)]
#[repr(C)]
struct WinMsg {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

#[cfg(windows)]
extern "system" {
    fn RegisterHotKey(hwnd: isize, id: i32, fs_modifiers: u32, vk: u32) -> i32;
    fn GetMessageW(msg: *mut WinMsg, hwnd: isize, min: u32, max: u32) -> i32;
    fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
    fn SetLayeredWindowAttributes(hwnd: isize, cr_key: u32, b_alpha: u8, dw_flags: u32) -> i32;
    fn CreateJobObjectW(lp_job_attributes: *const std::ffi::c_void, lp_name: *const u16) -> isize;
    fn SetInformationJobObject(
        h_job: isize,
        job_object_information_class: i32,
        lp_job_object_information: *mut std::ffi::c_void,
        cb_job_object_information_length: u32,
    ) -> i32;
    fn AssignProcessToJobObject(h_job: isize, h_process: isize) -> i32;
    fn CloseHandle(h_object: isize) -> i32;
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OverlayModeState {
    always_on_top: bool,
    click_through: bool,
}

struct SharedOverlayState(Arc<Mutex<OverlayModeState>>);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePipePayload {
    pub version: u32,
    pub top_context: String,
    pub context_id: i32,
    pub context_stack: Vec<String>,
    pub open_menus: Vec<String>,
    pub in_combat: bool,
    pub in_power_armor: bool,
    pub sneaking: bool,
    pub weapon_drawn: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePipeSnapshot {
    pub connected: bool,
    pub pipe_name: String,
    pub state: Option<LivePipePayload>,
    pub last_update: u64,
}

impl Default for LivePipeSnapshot {
    fn default() -> Self {
        Self {
            connected: false,
            pipe_name: PIPE_NAME.to_string(),
            state: None,
            last_update: 0,
        }
    }
}

struct SharedPipeState(Arc<Mutex<LivePipeSnapshot>>);

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn spawn_pipe_reader(shared: Arc<Mutex<LivePipeSnapshot>>) {
    thread::spawn(move || loop {
        match OpenOptions::new().read(true).open(PIPE_NAME) {
            Ok(file) => {
                if let Ok(mut guard) = shared.lock() {
                    guard.connected = true;
                }
                let reader = BufReader::new(file);
                for line in reader.lines() {
                    match line {
                        Ok(raw) => {
                            let trimmed = raw.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            if let Ok(payload) = serde_json::from_str::<LivePipePayload>(trimmed) {
                                if let Ok(mut guard) = shared.lock() {
                                    guard.connected = true;
                                    guard.state = Some(payload);
                                    guard.last_update = now_epoch_ms();
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
                if let Ok(mut guard) = shared.lock() {
                    guard.connected = false;
                }
            }
            Err(_) => {
                if let Ok(mut guard) = shared.lock() {
                    guard.connected = false;
                }
                thread::sleep(Duration::from_millis(900));
            }
        }
    });
}

#[tauri::command]
fn get_live_state(pipe: State<'_, SharedPipeState>) -> LivePipeSnapshot {
    pipe.0
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn set_window_opacity(app: AppHandle, opacity: f32) -> Result<(), String> {
    let win: WebviewWindow = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;
    let clamped = opacity.clamp(0.25, 1.0);
    #[cfg(windows)]
    {
        let hwnd = win.hwnd().map_err(|e| e.to_string())?.0 as isize;
        let alpha = (clamped * 255.0).round() as u8;
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if (ex & WS_EX_LAYERED) == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED);
            }
            SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        }
    }
    Ok(())
}

#[tauri::command]
fn set_overlay_mode(
    app: AppHandle,
    overlay: State<'_, SharedOverlayState>,
    always_on_top: bool,
    click_through: bool,
) -> Result<(), String> {
    let win: WebviewWindow = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;
    win.set_always_on_top(always_on_top)
        .map_err(|e| e.to_string())?;
    win.set_ignore_cursor_events(click_through)
        .map_err(|e| e.to_string())?;
    if let Ok(mut guard) = overlay.0.lock() {
        guard.always_on_top = always_on_top;
        guard.click_through = click_through;
    }
    let _ = app.emit(
        "overlay-mode-changed",
        OverlayModeState {
            always_on_top,
            click_through,
        },
    );
    Ok(())
}

#[cfg(windows)]
fn spawn_click_through_hotkey(app: AppHandle, overlay: Arc<Mutex<OverlayModeState>>) {
    thread::spawn(move || unsafe {
        if RegisterHotKey(0, HOTKEY_ID_CLICK_THROUGH, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, VK_F9)
            == 0
        {
            return;
        }
        let mut msg = WinMsg {
            hwnd: 0,
            message: 0,
            wparam: 0,
            lparam: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
        };
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if msg.message == WM_HOTKEY && msg.wparam as i32 == HOTKEY_ID_CLICK_THROUGH {
                let next_state = if let Ok(mut guard) = overlay.lock() {
                    guard.click_through = !guard.click_through;
                    guard.clone()
                } else {
                    continue;
                };
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.set_ignore_cursor_events(next_state.click_through);
                }
                let _ = app.emit("overlay-mode-changed", next_state);
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let shared = Arc::new(Mutex::new(LivePipeSnapshot::default()));
    let overlay = Arc::new(Mutex::new(OverlayModeState {
        always_on_top: false,
        click_through: false,
    }));
    let sidecar = spawn_backend_sidecar();
    spawn_pipe_reader(Arc::clone(&shared));

    let overlay_for_setup = Arc::clone(&overlay);
    let app = tauri::Builder::default()
        .manage(SharedPipeState(shared))
        .manage(SharedOverlayState(overlay))
        .manage(sidecar)
        .setup(move |app| {
            #[cfg(windows)]
            spawn_click_through_hotkey(app.handle().clone(), Arc::clone(&overlay_for_setup));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_live_state,
            set_overlay_mode,
            set_window_opacity
        ])
        .build(tauri::generate_context!())
        .expect("error while building FO4 Keybind Studio");

    app.run(|handle, event| {
        if matches!(event, RunEvent::Exit) {
            if let Some(state) = handle.try_state::<SidecarChild>() {
                if let Ok(mut guard) = state.child.lock() {
                    if let Some(mut child) = guard.take() {
                        #[cfg(windows)]
                        kill_process_tree(child.id());
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                }
                #[cfg(windows)]
                if let Ok(mut job_guard) = state.job.lock() {
                    // Dropping SidecarJob closes the handle and triggers KILL_ON_JOB_CLOSE
                    let _ = job_guard.take();
                }
            }
        }
    });
}
