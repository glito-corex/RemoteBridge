#![windows_subsystem = "windows"]

use std::{
    ffi::OsStr,
    io::{BufRead, BufReader},
    os::windows::ffi::OsStrExt,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc::{self, Receiver, Sender},
        Mutex, OnceLock,
    },
    thread,
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::{CreateSolidBrush, DeleteObject, SetBkColor, SetTextColor, HBRUSH},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

const ID_START: usize = 1001;
const ID_OUTPUT: usize = 1002;
const ID_STATUS: usize = 1003;
const TIMER_ID: usize = 1;

const EM_SETSEL: u32 = 0x00B1;
const EM_SCROLLCARET: u32 = 0x00B7;
const EM_REPLACESEL: u32 = 0x00C2;

const BG: u32 = 0x001B1714;
const PANEL: u32 = 0x00251F1B;
const TEXT: u32 = 0x00F2F0ED;
const MUTED: u32 = 0x00918A82;
const ACCENT: u32 = 0x00E8A45A;

static OUTPUT_HANDLE: AtomicIsize = AtomicIsize::new(0);
static STATUS_HANDLE: AtomicIsize = AtomicIsize::new(0);
static PROCESS_RUNNING: AtomicBool = AtomicBool::new(false);
static MESSAGE_SENDER: OnceLock<Sender<String>> = OnceLock::new();
static MESSAGE_RECEIVER: OnceLock<Mutex<Receiver<String>>> = OnceLock::new();
static BACKGROUND_BRUSH: AtomicIsize = AtomicIsize::new(0);
static PANEL_BRUSH: AtomicIsize = AtomicIsize::new(0);

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(Some(0)).collect()
}

fn send_output(message: impl Into<String>) {
    if let Some(sender) = MESSAGE_SENDER.get() {
        let _ = sender.send(message.into());
    }
}

unsafe fn set_control_text(handle: HWND, value: &str) {
    let value = wide(value);
    SetWindowTextW(handle, value.as_ptr());
}

fn append_output(message: &str) {
    let handle = OUTPUT_HANDLE.load(Ordering::Relaxed) as HWND;
    if handle.is_null() {
        return;
    }

    let clean = message.trim_end_matches(['\r', '\n']);
    let line = wide(&format!("{clean}\r\n"));

    unsafe {
        SendMessageW(handle, EM_SETSEL, usize::MAX, isize::MAX);
        SendMessageW(handle, EM_REPLACESEL, 0, line.as_ptr() as LPARAM);
        SendMessageW(handle, EM_SCROLLCARET, 0, 0);
    }
}

fn launch_remote() {
    if PROCESS_RUNNING.swap(true, Ordering::SeqCst) {
        send_output("Un processus est déjà en cours.");
        return;
    }

    let status = STATUS_HANDLE.load(Ordering::Relaxed) as HWND;
    if !status.is_null() {
        unsafe {
            set_control_text(status, "●  DÉMARRAGE EN COURS");
        }
    }

    send_output("");
    send_output("==================================================");
    send_output("  Démarrage de Desktop Commander Remote");
    send_output("==================================================");
    send_output("Commande : npx @wonderwhy-er/desktop-commander@latest remote");
    send_output("");

    thread::spawn(|| {
        // Force UTF-8 in the command environment before starting npm.
        let result = Command::new("cmd.exe")
            .args([
                "/D",
                "/S",
                "/C",
                "chcp 65001>nul & npx @wonderwhy-er/desktop-commander@latest remote 2>&1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::inherit())
            .spawn();

        match result {
            Ok(mut child) => {
                if let Some(stdout) = child.stdout.take() {
                    let mut reader = BufReader::new(stdout);
                    let mut bytes = Vec::new();

                    loop {
                        bytes.clear();
                        match reader.read_until(b'\n', &mut bytes) {
                            Ok(0) => break,
                            Ok(_) => {
                                // Node/npm output is UTF-8. Lossy decoding prevents
                                // invalid bytes from crashing or corrupting the UI.
                                let line = String::from_utf8_lossy(&bytes);
                                send_output(line.trim_end_matches(['\r', '\n']).to_owned());
                            }
                            Err(error) => {
                                send_output(&format!("Erreur de lecture : {error}"));
                                break;
                            }
                        }
                    }
                }

                match child.wait() {
                    Ok(status) => send_output(&format!("Processus terminé : {status}")),
                    Err(error) => send_output(&format!("Erreur d'attente : {error}")),
                }
            }
            Err(error) => send_output(&format!("Impossible de lancer npx : {error}")),
        }

        PROCESS_RUNNING.store(false, Ordering::SeqCst);
        send_output("");
        send_output("Le processus est arrêté.");
    });
}

unsafe fn create_label(
    parent: HWND,
    instance: windows_sys::Win32::Foundation::HINSTANCE,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    identifier: usize,
) -> HWND {
    let class_name = wide("STATIC");
    let label_text = wide(text);

    CreateWindowExW(
        0,
        class_name.as_ptr(),
        label_text.as_ptr(),
        WS_CHILD | WS_VISIBLE,
        x,
        y,
        width,
        height,
        parent,
        identifier as _,
        instance,
        std::ptr::null(),
    )
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            let instance = GetModuleHandleW(std::ptr::null());
            let button_class = wide("BUTTON");
            let edit_class = wide("EDIT");
            let empty = wide("");

            let title = create_label(window, instance, "REMOTE BRIDGE", 28, 22, 400, 38, 2001);
            let subtitle = create_label(
                window,
                instance,
                "Lanceur natif Windows pour Desktop Commander",
                30,
                60,
                600,
                25,
                2002,
            );
            let section = create_label(
                window,
                instance,
                "CONSOLE DE SORTIE",
                30,
                145,
                300,
                22,
                2003,
            );

            let start_text = wide("LANCER LE SERVICE");
            let start = CreateWindowExW(
                0,
                button_class.as_ptr(),
                start_text.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_PUSHBUTTON as u32),
                30,
                98,
                205,
                38,
                window,
                ID_START as _,
                instance,
                std::ptr::null(),
            );

            let status = create_label(
                window,
                instance,
                "●  EN ATTENTE",
                255,
                106,
                250,
                24,
                ID_STATUS,
            );
            STATUS_HANDLE.store(status as isize, Ordering::Relaxed);

            let output = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                edit_class.as_ptr(),
                empty.as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_VSCROLL
                    | (ES_LEFT as u32)
                    | (ES_MULTILINE as u32)
                    | (ES_AUTOVSCROLL as u32)
                    | (ES_READONLY as u32),
                30,
                172,
                820,
                365,
                window,
                ID_OUTPUT as _,
                instance,
                std::ptr::null(),
            );
            OUTPUT_HANDLE.store(output as isize, Ordering::Relaxed);

            // Use a consistent Windows system font for every native control.
            let font_name = wide("Segoe UI");
            let font = windows_sys::Win32::Graphics::Gdi::CreateFontW(
                18,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                font_name.as_ptr(),
            );
            for control in [title, subtitle, section, start, status, output] {
                SendMessageW(control, WM_SETFONT, font as usize, 1);
            }

            SetTimer(window, TIMER_ID, 80, None);
            append_output("RemoteBridge est prêt.");
            append_output("Node.js et npm doivent être accessibles depuis le PATH.");
            0
        }
        WM_COMMAND => {
            if (w_param & 0xffff) == ID_START {
                launch_remote();
            }
            0
        }
        WM_TIMER if w_param == TIMER_ID => {
            if let Some(receiver) = MESSAGE_RECEIVER.get() {
                if let Ok(receiver) = receiver.lock() {
                    for message in receiver.try_iter() {
                        if message == "Le processus est arrêté." {
                            let status = STATUS_HANDLE.load(Ordering::Relaxed) as HWND;
                            if !status.is_null() {
                                set_control_text(status, "●  ARRÊTÉ");
                            }
                        }
                        append_output(&message);
                    }
                }
            }
            0
        }
        WM_CTLCOLORSTATIC => {
            let dc = w_param as windows_sys::Win32::Graphics::Gdi::HDC;
            let brush = if (l_param as HWND) == OUTPUT_HANDLE.load(Ordering::Relaxed) as HWND {
                PANEL_BRUSH.load(Ordering::Relaxed) as HBRUSH
            } else {
                BACKGROUND_BRUSH.load(Ordering::Relaxed) as HBRUSH
            };
            SetBkColor(
                dc,
                if brush == PANEL_BRUSH.load(Ordering::Relaxed) as HBRUSH {
                    PANEL
                } else {
                    BG
                },
            );
            let control_id = GetDlgCtrlID(l_param as HWND) as usize;
            let color = if control_id == ID_STATUS || control_id == 2001 {
                ACCENT
            } else if control_id == 2002 || control_id == 2003 {
                MUTED
            } else {
                TEXT
            };
            SetTextColor(dc, color);
            brush as LRESULT
        }
        WM_CTLCOLOREDIT => {
            let dc = w_param as windows_sys::Win32::Graphics::Gdi::HDC;
            SetBkColor(dc, PANEL);
            SetTextColor(dc, TEXT);
            PANEL_BRUSH.load(Ordering::Relaxed) as LRESULT
        }
        WM_ERASEBKGND => {
            let dc = w_param as windows_sys::Win32::Graphics::Gdi::HDC;
            let mut rect = std::mem::zeroed();
            GetClientRect(window, &mut rect);
            windows_sys::Win32::Graphics::Gdi::FillRect(
                dc,
                &rect,
                BACKGROUND_BRUSH.load(Ordering::Relaxed) as HBRUSH,
            );
            1
        }
        WM_SIZE => {
            let width = (l_param as u32 & 0xffff) as i32;
            let height = ((l_param as u32 >> 16) & 0xffff) as i32;
            let output = OUTPUT_HANDLE.load(Ordering::Relaxed) as HWND;
            if !output.is_null() {
                MoveWindow(
                    output,
                    30,
                    172,
                    (width - 60).max(250),
                    (height - 205).max(150),
                    1,
                );
            }
            0
        }
        WM_DESTROY => {
            KillTimer(window, TIMER_ID);
            let background = BACKGROUND_BRUSH.swap(0, Ordering::Relaxed) as HBRUSH;
            let panel = PANEL_BRUSH.swap(0, Ordering::Relaxed) as HBRUSH;
            if !background.is_null() {
                DeleteObject(background);
            }
            if !panel.is_null() {
                DeleteObject(panel);
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(window, message, w_param, l_param),
    }
}

fn main() {
    let (sender, receiver) = mpsc::channel::<String>();
    let _ = MESSAGE_SENDER.set(sender);
    let _ = MESSAGE_RECEIVER.set(Mutex::new(receiver));

    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let class_name = wide("RemoteBridgeWindow");
        let window_title = wide("RemoteBridge");

        BACKGROUND_BRUSH.store(CreateSolidBrush(BG) as isize, Ordering::Relaxed);
        PANEL_BRUSH.store(CreateSolidBrush(PANEL) as isize, Ordering::Relaxed);

        let window_class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class_name.as_ptr(),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hIcon: std::ptr::null_mut(),
            hbrBackground: BACKGROUND_BRUSH.load(Ordering::Relaxed) as HBRUSH,
            lpszMenuName: std::ptr::null(),
            cbClsExtra: 0,
            cbWndExtra: 0,
        };

        if RegisterClassW(&window_class) == 0 {
            return;
        }

        let window = CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            920,
            650,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );

        if window.is_null() {
            return;
        }

        ShowWindow(window, SW_SHOW);

        let mut message = std::mem::zeroed::<MSG>();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
