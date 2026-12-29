use crate::state::SharedApp;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use voice_os_diagram::render_editorial_html;

static ACTIVE_SSE_CLIENTS: AtomicUsize = AtomicUsize::new(0);

struct SseClientGuard;

impl SseClientGuard {
    fn acquire() -> Self {
        ACTIVE_SSE_CLIENTS.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for SseClientGuard {
    fn drop(&mut self) {
        ACTIVE_SSE_CLIENTS.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Number of currently open Live SVG Canvas windows connected via Server-Sent Events (`/events`).
pub fn active_sse_clients() -> usize {
    ACTIVE_SSE_CLIENTS.load(Ordering::Acquire)
}

/// Starts a lightweight localhost HTTP + Server-Sent Events (`/events`) live diagram canvas server
/// rendering `cathrynlavery/diagram-design` editorial HTML + orthogonal SVG in real time!
pub fn start_live_diagram_server(shared: Arc<Mutex<SharedApp>>) -> Option<String> {
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    let base_url = format!("http://127.0.0.1:{port}");

    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let shared_conn = shared.clone();
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut buf = [0_u8; 2048];
                let n = match stream.read(&mut buf) {
                    Ok(n) if n > 0 => n,
                    _ => return,
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");

                if first_line.starts_with("GET /events") {
                    let headers = concat!(
                        "HTTP/1.1 200 OK\r\n",
                        "Content-Type: text/event-stream\r\n",
                        "Cache-Control: no-cache\r\n",
                        "Connection: keep-alive\r\n",
                        "Access-Control-Allow-Origin: *\r\n\r\n"
                    );
                    if stream.write_all(headers.as_bytes()).is_err() {
                        return;
                    }
                    let _client_guard = SseClientGuard::acquire();
                    let mut last_sent = u64::MAX;
                    loop {
                        let cur_rev = {
                            let a = shared_conn.lock().unwrap();
                            a.diagram_rev.load(Ordering::Acquire)
                        };
                        if cur_rev != last_sent {
                            last_sent = cur_rev;
                            let msg = format!("data: {cur_rev}\n\n");
                            if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err()
                            {
                                break;
                            }
                        } else {
                            // Keepalive comment every tick check
                            if stream.write_all(b": keepalive\n\n").is_err() {
                                break;
                            }
                        }
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                } else {
                    let html = {
                        let a = shared_conn.lock().unwrap();
                        render_editorial_html(&a.scene, Some("/events"))
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        html.len(),
                        html
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                }
            });
        }
    });

    Some(base_url)
}

/// Persists the current scene as a self-contained `cathrynlavery/diagram-design` HTML+SVG file.
pub fn write_standalone_diagram_file(app: &SharedApp) {
    let out_path = app.config.data_dir.join("live_diagram.html");
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let html = render_editorial_html(&app.scene, None);
    let _ = std::fs::write(&out_path, html);
}

/// Opens the live `diagram-design` SVG canvas in a sleek chrome-less native Edge/Chrome `--app=`
/// window (zero browser address bar clutter), falling back to the system default browser.
pub fn open_live_canvas_window(url: &str) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let edge_candidates = [
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        ];
        for edge in edge_candidates {
            if std::path::Path::new(edge).is_file() {
                let app_arg = format!("--app={url}");
                if std::process::Command::new(edge)
                    .args([&app_arg, "--window-size=1040,660"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .is_ok()
                {
                    return;
                }
            }
        }
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = url;
    }
}
