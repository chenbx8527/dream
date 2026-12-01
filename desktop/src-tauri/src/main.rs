#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Dream 桌面端外壳。
//!
//! 启动流程：挑一个空闲端口 -> 拉起内置的 `dream-server`（PyInstaller 打包的
//! FastAPI 服务）-> 轮询 `/api/healthz` 等到服务真的能响应 -> 把窗口导航过去。
//! 配置目录固定在 `%APPDATA%\Dream\config`，避免写进 Program Files 被拦。

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{Manager, RunEvent};
use tauri_plugin_shell::process::{CommandChild, CommandEvent};
use tauri_plugin_shell::ShellExt;

const HOST: &str = "127.0.0.1";
const STARTUP_TIMEOUT: Duration = Duration::from_secs(120);

struct BackendState {
    child: Mutex<Option<CommandChild>>,
}

/// 申请一个当前空闲的本地端口，避免和已经用 8000 自己跑的那份冲突。
fn free_port() -> Result<u16, String> {
    let listener = TcpListener::bind((HOST, 0)).map_err(|e| format!("无法申请本地端口：{e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("读取端口失败：{e}"))?
        .port();
    drop(listener);
    Ok(port)
}

/// 探测服务是否真的能响应（不是只看端口通不通）。
fn probe(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(500)) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(2000)));
    let request = format!("GET /api/healthz HTTP/1.1\r\nHost: {HOST}\r\nConnection: close\r\n\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut buf = [0u8; 32];
    match stream.read(&mut buf) {
        Ok(n) if n > 0 => String::from_utf8_lossy(&buf[..n]).starts_with("HTTP/1.1 200"),
        _ => false,
    }
}

/// 用户级数据目录：%APPDATA%\Dream
fn roaming_dir() -> PathBuf {
    match std::env::var("APPDATA") {
        Ok(value) if !value.trim().is_empty() => PathBuf::from(value).join("Dream"),
        _ => std::env::temp_dir().join("Dream"),
    }
}

/// 找前端静态文件目录：安装后 / 开发时 / 绿色版解压后都能命中。
fn find_web_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(dir) = app.path().resource_dir() {
        candidates.push(dir.join("resources").join("web"));
        candidates.push(dir.join("web"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("resources").join("web"));
            candidates.push(dir.join("web"));
        }
    }
    #[cfg(debug_assertions)]
    {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        candidates.push(manifest.join("resources").join("web"));
        candidates.push(manifest.join("..").join("..").join("web"));
    }

    candidates.into_iter().find(|dir| dir.join("index.html").is_file())
}

fn start_backend(app: &tauri::AppHandle) -> Result<String, String> {
    let web_dir = find_web_dir(app)
        .ok_or_else(|| "安装包里缺少前端界面文件（web/index.html），安装可能不完整。".to_string())?;

    let data_dir = roaming_dir();
    let config_dir = data_dir.join("config");
    let log_dir = data_dir.join("logs");
    std::fs::create_dir_all(&config_dir)
        .map_err(|e| format!("无法创建配置目录 {}：{e}", config_dir.display()))?;
    std::fs::create_dir_all(&log_dir).ok();

    let port = free_port()?;
    let (mut rx, child) = app
        .shell()
        .sidecar("dream-server")
        .map_err(|e| format!("找不到内置的本地服务程序：{e}"))?
        .env("DREAM_HOST", HOST)
        .env("DREAM_PORT", port.to_string())
        .env("DREAM_WEB_DIR", web_dir.display().to_string())
        .env("DREAM_CONFIG_DIR", config_dir.display().to_string())
        .env("DREAM_LOG_DIR", log_dir.display().to_string())
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .spawn()
        .map_err(|e| format!("本地服务启动失败：{e}"))?;

    *app.state::<BackendState>().child.lock().unwrap() = Some(child);

    let sidecar_log = log_dir.join("sidecar.log");
    tauri::async_runtime::spawn(async move {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&sidecar_log)
            .ok();
        while let Some(event) = rx.recv().await {
            let line = match event {
                CommandEvent::Stdout(bytes) => String::from_utf8_lossy(&bytes).to_string(),
                CommandEvent::Stderr(bytes) => String::from_utf8_lossy(&bytes).to_string(),
                CommandEvent::Terminated(payload) => {
                    format!("[sidecar 退出] code={:?}", payload.code)
                }
                _ => continue,
            };
            if let Some(handle) = file.as_mut() {
                let _ = writeln!(handle, "{line}");
            }
        }
    });

    let deadline = Instant::now() + STARTUP_TIMEOUT;
    while Instant::now() < deadline {
        if probe(port) {
            return Ok(format!("http://{HOST}:{port}/"));
        }
        std::thread::sleep(Duration::from_millis(400));
    }

    Err(format!(
        "本地服务启动超时（{} 秒）。日志：{}",
        STARTUP_TIMEOUT.as_secs(),
        log_dir.join("server.log").display()
    ))
}

/// 启动失败时，把原因写到启动页上，而不是留一个白屏。
fn report_failure(window: &tauri::WebviewWindow, message: &str) {
    let payload = serde_json::Value::String(message.to_string());
    let js = format!("window.dreamFail && window.dreamFail({payload});");
    let _ = window.eval(&js);
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(BackendState {
            child: Mutex::new(None),
        })
        .setup(|app| {
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let result = start_backend(&handle);
                let Some(window) = handle.get_webview_window("main") else {
                    return;
                };
                let _ = window.show();
                match result {
                    Ok(url) => match tauri::Url::parse(&url) {
                        Ok(parsed) => {
                            if let Err(err) = window.navigate(parsed) {
                                report_failure(&window, &format!("打开界面失败：{err}"));
                            }
                        }
                        Err(err) => report_failure(&window, &format!("地址解析失败：{err}")),
                    },
                    Err(message) => report_failure(&window, &message),
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("构建 Tauri 应用失败");

    app.run(|handle, event| {
        if matches!(event, RunEvent::Exit) {
            if let Some(state) = handle.try_state::<BackendState>() {
                if let Some(child) = state.child.lock().unwrap().take() {
                    let pid = child.pid();
                    // 先按树杀，再补一刀父进程。顺序反过来会让 PyInstaller 单文件模式
                    // 派生的真实服务进程变成孤儿：父进程一死，taskkill /T 就找不到它了。
                    kill_tree(pid);
                    let _ = child.kill();
                }
            }
        }
    });
}

/// PyInstaller 单文件模式会派生子进程，所以按进程树杀，别留残余服务。
#[cfg(windows)]
fn kill_tree(pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

#[cfg(not(windows))]
fn kill_tree(_pid: u32) {}
