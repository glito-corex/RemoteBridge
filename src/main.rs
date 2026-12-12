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
    Graphics::Gdi::COLOR_WINDOW,
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

const ID_START: usize = 1001;
const ID_OUTPUT: usize = 1002;
const TIMER_ID: usize = 1;
const EM_SETSEL_VALUE: u32 = 0x00B1;
const EM_SCROLLCARET_VALUE: u32 = 0x00B7;
const EM_REPLACESEL_VALUE: u32 = 0x00C2;

static OUTPUT_HANDLE: AtomicIsize = AtomicIsize::new(0);
static PROCESS_RUNNING: AtomicBool = AtomicBool::new(false);
static MESSAGE_SENDER: OnceLock<Sender<String>> = OnceLock::new();
static MESSAGE_RECEIVER: OnceLock<Mutex<Receiver<String>>> = OnceLock::new();

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(Some(0)).collect()
}

fn send_output(message: impl Into<String>) {
    if let Some(sender) = MESSAGE_SENDER.get() {
        let _ = sender.send(message.into());
    }
}

fn append_output(message: &str) {
    let handle = OUTPUT_HANDLE.load(Ordering::Relaxed) as HWND;
    if handle.is_null() {
        return;
    }

    let text = wide(&format!("{message}\r\n"));
    unsafe {
        SendMessageW(handle, EM_SETSEL_VALUE, usize::MAX, isize::MAX);
        SendMessageW(handle, EM_REPLACESEL_VALUE, 0, text.as_ptr() as LPARAM);
        SendMessageW(handle, EM_SCROLLCARET_VALUE, 0, 0);
    }
}

fn launch_remote() {
    if PROCESS_RUNNING.swap(true, Ordering::SeqCst) {
        send_output("Un processus est déjà en cours.");
        return;
    }

    send_output("--------------------------------------------------");
    send_output("Lancement de Desktop Commander Remote...");
    send_output("Commande : npx @wonderwhy-er/desktop-commander@latest remote");
    send_output("Cela peut prendre quelques secondes.");

    thread::spawn(|| {
        let result = Command::new("cmd.exe")
            .args([
                "/D",
                "/S",
                "/C",
                "npx @wonderwhy-er/desktop-commander@latest remote 2>&1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::inherit())
            .spawn();

        match result {
            Ok(mut child) => {
                if let Some(stdout) = child.stdout.take() {
                    for line in BufReader::new(stdout).lines() {
                        match line {
                            Ok(line) => send_output(&line),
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
        send_output("Le processus est arrêté.");
    });
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            let button_text = wide("Lancer Desktop Commander Remote");
            let button_class = wide("BUTTON");
            let output_class = wide("EDIT");
            let output_text = wide("");

            CreateWindowExW(
                0,
                button_class.as_ptr(),
                button_text.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_PUSHBUTTON as u32),
                20,
                20,
                300,
                38,
                window,
                ID_START as _,
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );

            let output = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                output_class.as_ptr(),
                output_text.as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_VSCROLL
                    | (ES_LEFT as u32)
                    | (ES_MULTILINE as u32)
                    | (ES_AUTOVSCROLL as u32)
                    | (ES_READONLY as u32),
                20,
                75,
                840,
                455,
                window,
                ID_OUTPUT as _,
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );

            OUTPUT_HANDLE.store(output as isize, Ordering::Relaxed);
            SetTimer(window, TIMER_ID, 100, None);
            append_output("RemoteBridge est prêt.");
            append_output("Node.js et npm doivent être installés et accessibles dans le PATH.");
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
                        append_output(&message);
                    }
                }
            }
            0
        }
        WM_SIZE => {
            let width = (l_param as u32 & 0xffff) as i32;
            let height = ((l_param as u32 >> 16) & 0xffff) as i32;
            let output = OUTPUT_HANDLE.load(Ordering::Relaxed) as HWND;
            if !output.is_null() {
                MoveWindow(
                    output,
                    20,
                    75,
                    (width - 40).max(200),
                    (height - 95).max(120),
                    1,
                );
            }
            0
        }
        WM_DESTROY => {
            KillTimer(window, TIMER_ID);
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

        let window_class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class_name.as_ptr(),
            hCursor: std::ptr::null_mut(),
            hIcon: std::ptr::null_mut(),
            hbrBackground: (COLOR_WINDOW + 1) as _,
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
            900,
            600,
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
