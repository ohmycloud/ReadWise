//! User-scoped LAN book transfer HTTP receiver.
//! Streams EPUB / PDF uploads to private temporary files and imports them off the UI thread.

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub const MAX_UPLOAD_BYTES: u64 = 200 * 1024 * 1024;
const SESSION_LIFETIME: Duration = Duration::from_secs(30 * 60);
const IO_IDLE_TIMEOUT: Duration = Duration::from_secs(20);
const HEADER_LIMIT: usize = 16 * 1024;

#[derive(Debug, Clone)]
pub enum TransferNotice {
    Receiving(String),
    Imported(String),
    Failed(String),
    Stopped,
}

pub struct LanTransfer {
    pub id: String,
    pub urls: Vec<String>,
    stop: Arc<AtomicBool>,
}

impl Drop for LanTransfer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl LanTransfer {
    pub fn start(
        data_dir: &Path,
        english: bool,
        import: impl Fn(&Path) -> Result<String, String> + Send + 'static,
        notice: impl Fn(&str, TransferNotice) + Send + 'static,
    ) -> Result<Self, String> {
        Self::start_on(data_dir, english, local_addresses(), import, notice)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    fn start_on(
        data_dir: &Path,
        english: bool,
        addresses: Vec<Ipv4Addr>,
        import: impl Fn(&Path) -> Result<String, String> + Send + 'static,
        notice: impl Fn(&str, TransferNotice) + Send + 'static,
    ) -> Result<Self, String> {
        if addresses.is_empty() {
            return Err(if english {
                "Connect to Wi-Fi, then try again."
            } else {
                "请先连接 Wi-Fi，再开启局域网传书。"
            }
            .into());
        }
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let id = uuid::Uuid::new_v4().simple().to_string();
        let urls = addresses
            .iter()
            .map(|ip| format!("http://{ip}:{port}/{id}"))
            .collect();
        let root = data_dir.join("transfer-cache").join(&id);
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let worker_id = id.clone();
        let worker_root = root.clone();
        std::thread::Builder::new()
            .name("readwise-lan-transfer".into())
            .spawn(move || {
                let _cleanup = TemporaryDirectory(worker_root.clone());
                let deadline = Instant::now() + SESSION_LIFETIME;
                let page = upload_page(english);
                while !worker_stop.load(Ordering::Acquire) && Instant::now() < deadline {
                    match listener.accept() {
                        Ok((mut stream, peer)) => {
                            if !matches!(
                                peer.ip(),
                                std::net::IpAddr::V4(ip)
                                    if ip.is_private() || ip.is_link_local() || ip.is_loopback()
                            ) {
                                continue;
                            }
                            let result = serve_connection(
                                &mut stream,
                                &worker_id,
                                &worker_root,
                                &page,
                                english,
                                &worker_stop,
                                deadline,
                                &import,
                                &|event| notice(&worker_id, event),
                            );
                            if let Err(error) = result
                                && !worker_stop.load(Ordering::Acquire)
                            {
                                notice(&worker_id, TransferNotice::Failed(error.message.clone()));
                                let _ = respond(
                                    &mut stream,
                                    error.status,
                                    "application/json",
                                    &json_message(false, &error.message),
                                );
                            }
                        }
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(50))
                        }
                        Err(error) => {
                            notice(&worker_id, TransferNotice::Failed(error.to_string()));
                            break;
                        }
                    }
                }
                drop(listener);
                notice(&worker_id, TransferNotice::Stopped);
            })
            .map_err(|e| {
                let _ = fs::remove_dir_all(root);
                e.to_string()
            })?;
        Ok(Self { id, urls, stop })
    }
}

struct TemporaryDirectory(PathBuf);
impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug)]
struct TransferError {
    status: u16,
    message: String,
}

impl TransferError {
    fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
}

impl From<io::Error> for TransferError {
    fn from(e: io::Error) -> Self {
        Self::new(400, e.to_string())
    }
}

struct Request {
    method: String,
    target: String,
    headers: BTreeMap<String, String>,
}

fn read_request(reader: &mut impl BufRead) -> Result<Request, TransferError> {
    let mut headers = Vec::new();
    while headers.len() < HEADER_LIMIT {
        let mut byte = [0];
        reader.read_exact(&mut byte)?;
        headers.push(byte[0]);
        if headers.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    if !headers.ends_with(b"\r\n\r\n") {
        return Err(TransferError::new(431, "Request headers are too large"));
    }
    let raw = std::str::from_utf8(&headers)
        .map_err(|_| TransferError::new(400, "Invalid request headers"))?;
    let mut lines = raw.split("\r\n");
    let parts: Vec<_> = lines
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    if parts.len() != 3 || !matches!(parts[2], "HTTP/1.0" | "HTTP/1.1") {
        return Err(TransferError::new(400, "Invalid HTTP request"));
    }
    let mut parsed = BTreeMap::new();
    for line in lines.take_while(|line| !line.is_empty()) {
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| TransferError::new(400, "Invalid header"))?;
        if parsed
            .insert(name.to_ascii_lowercase(), value.trim().to_string())
            .is_some()
        {
            return Err(TransferError::new(400, "Duplicate header"));
        }
    }
    Ok(Request {
        method: parts[0].into(),
        target: parts[1].into(),
        headers: parsed,
    })
}

fn decoded_filename(value: &str) -> Result<String, TransferError> {
    let mut out = Vec::new();
    let mut bytes = value.as_bytes().iter().copied();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hi = bytes.next().and_then(|b| (b as char).to_digit(16));
            let lo = bytes.next().and_then(|b| (b as char).to_digit(16));
            match (hi, lo) {
                (Some(hi), Some(lo)) => out.push((hi * 16 + lo) as u8),
                _ => return Err(TransferError::new(400, "Invalid filename encoding")),
            }
        } else {
            out.push(b);
        }
    }
    let name = String::from_utf8(out).map_err(|_| TransferError::new(400, "Invalid filename"))?;
    if name.len() > 240
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
        || readwise_core::books::supported_format(Path::new(&name)).is_none()
        || name.eq_ignore_ascii_case(".epub")
        || name.eq_ignore_ascii_case(".pdf")
    {
        return Err(TransferError::new(
            400,
            "Please choose an EPUB or PDF file / 请选择 EPUB 或 PDF 文件",
        ));
    }
    Ok(name)
}

struct InterruptibleStream<'a> {
    stream: &'a mut TcpStream,
    stop: &'a AtomicBool,
    deadline: Instant,
    last_read: Instant,
}

impl Read for InterruptibleStream<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.stop.load(Ordering::Acquire) || Instant::now() >= self.deadline {
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionAborted,
                    "Transfer stopped",
                ));
            }
            match self.stream.read(buf) {
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) && self.last_read.elapsed() < IO_IDLE_TIMEOUT =>
                {
                    continue;
                }
                Ok(n) => {
                    self.last_read = Instant::now();
                    return Ok(n);
                }
                result => return result,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn serve_connection(
    stream: &mut TcpStream,
    token: &str,
    root: &Path,
    page: &str,
    english: bool,
    stop: &AtomicBool,
    deadline: Instant,
    import: &impl Fn(&Path) -> Result<String, String>,
    notice: &impl Fn(TransferNotice),
) -> Result<(), TransferError> {
    stream.set_read_timeout(Some(Duration::from_millis(250)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    match stream.peek(&mut [0u8; 1]) {
        Ok(0) => return Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            return Ok(());
        }
        Err(error) => return Err(error.into()),
        Ok(_) => {}
    }
    let mut reader = BufReader::new(InterruptibleStream {
        stream,
        stop,
        deadline: deadline.min(Instant::now() + Duration::from_secs(3)),
        last_read: Instant::now(),
    });
    let request = read_request(&mut reader)?;
    reader.get_mut().deadline = deadline;
    let base = format!("/{token}");
    if request.method == "GET" && (request.target == base || request.target == format!("{base}/")) {
        drop(reader);
        respond(stream, 200, "text/html; charset=utf-8", page.as_bytes())?;
        return Ok(());
    }
    let prefix = format!("{base}/upload?name=");
    let Some(name) = request.target.strip_prefix(&prefix) else {
        drop(reader);
        respond(
            stream,
            404,
            "application/json",
            &json_message(false, "This transfer link is unavailable"),
        )?;
        return Ok(());
    };
    if request.method != "POST" {
        return Err(TransferError::new(405, "Use POST to upload"));
    }
    if let Some(origin) = request.headers.get("origin") {
        let expected = request.headers.get("host").map(|h| format!("http://{h}"));
        if expected.as_ref() != Some(origin) {
            return Err(TransferError::new(403, "Invalid upload origin"));
        }
    }
    if request.headers.contains_key("transfer-encoding") {
        return Err(TransferError::new(400, "Use a fixed upload length"));
    }
    let size = request
        .headers
        .get("content-length")
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(|| TransferError::new(411, "Missing upload length"))?;
    if size == 0 || size > MAX_UPLOAD_BYTES {
        return Err(TransferError::new(
            413,
            "Books must be between 1 byte and 200 MB / 书籍最大 200 MB",
        ));
    }
    let filename = decoded_filename(name)?;
    let upload_dir = root.join(uuid::Uuid::new_v4().simple().to_string());
    fs::create_dir(&upload_dir)?;
    let _cleanup = TemporaryDirectory(upload_dir.clone());
    let path = upload_dir.join(&filename);
    let mut file = File::create(&path)?;
    notice(TransferNotice::Receiving(filename.clone()));
    let mut remaining = size;
    let mut buffer = [0u8; 64 * 1024];
    while remaining > 0 {
        if stop.load(Ordering::Acquire) || Instant::now() >= deadline {
            return Err(TransferError::new(410, "Transfer stopped"));
        }
        let chunk = remaining.min(buffer.len() as u64) as usize;
        let n = reader.read(&mut buffer[..chunk])?;
        if n == 0 {
            return Err(TransferError::new(400, "Upload interrupted / 文件传输中断"));
        }
        file.write_all(&buffer[..n])?;
        remaining -= n as u64;
    }
    drop(file);
    drop(reader);
    if stop.load(Ordering::Acquire) {
        return Err(TransferError::new(410, "Transfer stopped"));
    }
    match import(&path) {
        Ok(title) => {
            notice(TransferNotice::Imported(title.clone()));
            respond(stream, 201, "application/json", &json_message(true, &title))?;
        }
        Err(error) => {
            let message = if english {
                format!("Could not import {filename}: {error}")
            } else {
                format!("{filename} 导入失败：{error}")
            };
            return Err(TransferError::new(422, message));
        }
    }
    Ok(())
}

fn json_message(ok: bool, message: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"ok": ok, "message": message})).unwrap()
}

fn respond(stream: &mut TcpStream, status: u16, content_type: &str, body: &[u8]) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        201 => "Created",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        410 => "Gone",
        411 => "Length Required",
        413 => "Content Too Large",
        422 => "Unprocessable Content",
        431 => "Request Header Fields Too Large",
        _ => "Bad Request",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn local_addresses() -> Vec<Ipv4Addr> {
    #[cfg(unix)]
    {
        let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
        let mut addresses = Vec::new();
        unsafe {
            if libc::getifaddrs(&mut head) != 0 {
                return addresses;
            }
            let mut entry = head;
            while !entry.is_null() {
                let item = &*entry;
                if !item.ifa_addr.is_null()
                    && (*item.ifa_addr).sa_family as i32 == libc::AF_INET
                    && item.ifa_flags & libc::IFF_UP as u32 != 0
                {
                    let addr = &*(item.ifa_addr as *const libc::sockaddr_in);
                    let ip = Ipv4Addr::from(addr.sin_addr.s_addr.to_ne_bytes());
                    let name = std::ffi::CStr::from_ptr(item.ifa_name).to_string_lossy();
                    let lan = name.starts_with("wlan")
                        || name.starts_with("en")
                        || name.starts_with("eth")
                        || name.starts_with("ap")
                        || name.starts_with("bridge");
                    if lan && (ip.is_private() || ip.is_link_local()) && !addresses.contains(&ip) {
                        addresses.push(ip);
                    }
                }
                entry = item.ifa_next;
            }
            libc::freeifaddrs(head);
        }
        addresses
    }
    #[cfg(not(unix))]
    {
        let ip = std::net::UdpSocket::bind("0.0.0.0:0").ok().and_then(|s| {
            s.connect("192.0.2.1:9").ok()?;
            match s.local_addr().ok()?.ip() {
                std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip),
                _ => None,
            }
        });
        ip.into_iter().collect()
    }
}

fn upload_page(english: bool) -> String {
    include_str!("../../resources/lan_transfer.html")
        .replace("__LANG__", if english { "en" } else { "zh" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_decoding_rejects_traversal_and_preserves_unicode() {
        assert_eq!(
            decoded_filename("%E4%B8%AD%E6%96%87%20book.EPUB").unwrap(),
            "中文 book.EPUB"
        );
        assert_eq!(
            decoded_filename("%E4%B8%AD%E6%96%87.PDF").unwrap(),
            "中文.PDF"
        );
        for name in [
            "../a.pdf",
            "..%2Fa.epub",
            "book.txt",
            ".epub",
            "%00a.epub",
        ] {
            assert!(decoded_filename(name).is_err(), "{name}");
        }
    }
}
