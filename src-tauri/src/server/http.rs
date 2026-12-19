//! The HTTP side of the hooks' server: reading a request within its limits, letting in
//! only the hooks' own (the Host, no Origin, the token), and answering. What a request
//! asks for is server.rs's and permissions.rs's.

use crate::lock::Locked;
use std::collections::{HashMap, VecDeque};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The Host header the hooks and the relay send.
const HOST: &str = "127.0.0.1:23490";

const MAX_BODY: usize = 16 * 1024 * 1024;
/// The request line and headers together; and each line of a chunked body's framing.
const MAX_HEAD: usize = 64 * 1024;
const MAX_CHUNK_LINE: usize = 1024;
/// Requests let in and served at once. A permission request holds one for as long as it
/// is asked, so this is many more than Claude Code ever has open.
const MAX_CONNECTIONS: usize = 32;
/// Connections whose head is still being read; past it, the oldest is shut.
pub(super) const MAX_WAITING: usize = 32;
/// For the request line and headers, all of them: Claude Code sends them at once.
pub(super) const HEAD_WITHIN: Duration = Duration::from_secs(5);
/// For the body, once let in. 16 MiB from the same machine takes well under a second.
const BODY_WITHIN: Duration = Duration::from_secs(30);

pub(super) static WAITING: Waiting = Waiting { next: AtomicU64::new(0), list: Mutex::new(VecDeque::new()) };
static OPEN: AtomicUsize = AtomicUsize::new(0);

/// The connections whose head is still being read, oldest first.
pub(super) struct Waiting {
    next: AtomicU64,
    list: Mutex<VecDeque<(u64, TcpStream)>>,
}

impl Waiting {
    /// A place for `stream` while its head is read. When all `max` are taken, the
    /// oldest is shut and its place goes to this one: its read ends at once, and its
    /// thread gives up.
    pub(super) fn take(&'static self, stream: &TcpStream, max: usize) -> io::Result<Place> {
        let mine = stream.try_clone()?;
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut list = self.list.locked();
        while list.len() >= max {
            let Some((_, oldest)) = list.pop_front() else { break };
            let _ = oldest.shutdown(Shutdown::Both);
        }
        list.push_back((id, mine));
        Ok(Place { waiting: self, id })
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.list.locked().len()
    }
}

/// A connection's place among those waiting, given back when dropped (unless it was
/// shut to make room, which gave it back already).
pub(super) struct Place {
    waiting: &'static Waiting,
    id: u64,
}

impl Drop for Place {
    fn drop(&mut self) {
        self.waiting.list.locked().retain(|(id, _)| *id != self.id);
    }
}

/// One of the connections served at once, given back when dropped.
pub(super) struct Slot(&'static AtomicUsize);

impl Slot {
    fn take(open: &'static AtomicUsize, max: usize) -> Option<Slot> {
        // A plain loop: fetch_update is deprecated in newer Rust, and try_update is newer
        // than the crate's rust-version.
        let mut n = open.load(Ordering::SeqCst);
        loop {
            if n >= max {
                return None;
            }
            match open.compare_exchange_weak(n, n + 1, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => return Some(Slot(open)),
                Err(now) => n = now,
            }
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Reads from the stream until `until`, however the bytes come: a read timeout alone
/// is per read, and one byte every few seconds would never set it off.
struct Timed<'a> {
    stream: &'a TcpStream,
    until: Instant,
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::Error::new(ErrorKind::TimedOut, "request took too long"));
        }
        self.stream.set_read_timeout(Some(left))?;
        let mut s = self.stream;
        s.read(buf)
    }
}

pub(super) struct Request {
    pub(super) method: String,
    pub(super) path: String,
    pub(super) headers: HashMap<String, String>,
    pub(super) body: Vec<u8>,
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, msg.to_string())
}

/// Reads a line of at most `left` bytes, taking what it read off `left`.
fn read_line_within(r: &mut impl BufRead, line: &mut String, left: &mut usize) -> io::Result<usize> {
    line.clear();
    let n = r.by_ref().take(*left as u64 + 1).read_line(line)?;
    if n > *left {
        return Err(bad("line too long"));
    }
    *left -= n;
    Ok(n)
}

/// The request line and headers, header names in lower case.
fn read_head(r: &mut impl BufRead) -> io::Result<(String, String, HashMap<String, String>)> {
    let mut left = MAX_HEAD;
    let mut line = String::new();
    read_line_within(r, &mut line, &mut left)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();

    let mut headers = HashMap::new();
    loop {
        if read_line_within(r, &mut line, &mut left)? == 0 || line.trim_end().is_empty() {
            break;
        }
        if let Some((k, v)) = line.trim_end().split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Ok((method, path, headers))
}

fn read_body(r: &mut impl BufRead, headers: &HashMap<String, String>) -> io::Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut line = String::new();
    if let Some(len) = headers.get("content-length").and_then(|v| v.parse::<usize>().ok()) {
        if len > MAX_BODY {
            return Err(bad("body too large"));
        }
        body.resize(len, 0);
        r.read_exact(&mut body)?;
    } else if headers.get("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        loop {
            let mut left = MAX_CHUNK_LINE;
            read_line_within(r, &mut line, &mut left)?;
            let size_hex = line.trim().split(';').next().unwrap_or("0");
            let size = usize::from_str_radix(size_hex, 16).map_err(|_| bad("bad chunk"))?;
            if size == 0 {
                // Skip optional trailers.
                let mut left = MAX_HEAD;
                while read_line_within(r, &mut line, &mut left)? != 0 && !line.trim_end().is_empty() {}
                break;
            }
            let end = body.len().checked_add(size).filter(|&n| n <= MAX_BODY).ok_or_else(|| bad("body too large"))?;
            let start = body.len();
            body.resize(end, 0);
            r.read_exact(&mut body[start..])?;
            let mut left = MAX_CHUNK_LINE;
            read_line_within(r, &mut line, &mut left)?; // CRLF after chunk
        }
    }
    Ok(body)
}

/// The ping: tells nothing, changes nothing, and so is the one request let in without
/// the token.
fn is_ping(method: &str, path: &str) -> bool {
    method == "GET" && path == "/clawd-pet/ping"
}

/// Whether a request with this head may in, or the status to turn it away with.
fn admit(method: &str, path: &str, headers: &HashMap<String, String>, token_ok: impl Fn(Option<&str>) -> bool) -> Result<(), u16> {
    // A page that got the browser to resolve some name to 127.0.0.1 sends that name.
    if !headers.get("host").is_some_and(|h| h.eq_ignore_ascii_case(HOST)) {
        return Err(403);
    }
    // Claude Code sends none; a browser always does with a POST from a page.
    if headers.contains_key("origin") {
        return Err(403);
    }
    if is_ping(method, path) {
        // It reads no body, so none may come with it.
        let has_body = headers.get("content-length").is_some_and(|v| v.trim() != "0") || headers.contains_key("transfer-encoding");
        return if has_body { Err(400) } else { Ok(()) };
    }
    if !token_ok(headers.get(&crate::token::HEADER.to_ascii_lowercase()).map(String::as_str)) {
        return Err(401);
    }
    Ok(())
}

/// The request and the place it now holds among `MAX_CONNECTIONS` (none for the ping,
/// answered at once), or the status to turn it away with. `waiting` is given back once
/// the head is read.
pub(super) fn read_request(stream: &TcpStream, waiting: Place, head_within: Duration) -> io::Result<Result<(Request, Option<Slot>), u16>> {
    let mut r = BufReader::new(Timed { stream, until: Instant::now() + head_within });
    let head = read_head(&mut r);
    drop(waiting);
    let (method, path, headers) = head?;
    if let Err(code) = admit(&method, &path, &headers, crate::token::admits) {
        return Ok(Err(code));
    }
    if is_ping(&method, &path) {
        return Ok(Ok((Request { method, path, headers, body: Vec::new() }, None)));
    }
    let Some(open) = Slot::take(&OPEN, MAX_CONNECTIONS) else { return Ok(Err(503)) };
    r.get_mut().until = Instant::now() + BODY_WITHIN;
    let body = read_body(&mut r, &headers)?;
    Ok(Ok((Request { method, path, headers, body }, Some(open))))
}

pub(super) fn respond(stream: &TcpStream, code: u16, body: &str) -> io::Result<()> {
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let mut w = stream;
    write!(
        w,
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    w.flush()
}

/// Claude Code closes the connection once the user answers natively.
pub(super) fn client_alive(stream: &TcpStream) -> bool {
    let mut b = [0u8; 1];
    match stream.peek(&mut b) {
        Ok(0) => false,
        Ok(_) => true,
        Err(e) => e.kind() == ErrorKind::WouldBlock,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::net::TcpListener;

    fn head(text: &str) -> HashMap<String, String> {
        read_head(&mut Cursor::new(text.as_bytes())).unwrap().2
    }

    #[test]
    fn host_header_matches_the_port() {
        assert_eq!(HOST, format!("127.0.0.1:{}", crate::server::PORT));
        assert_eq!(crate::token::HEADER.to_ascii_lowercase(), "x-clawd-token");
    }

    #[test]
    fn lets_in_only_the_hooks_requests() {
        let yes = |t: Option<&str>| t == Some("good");
        let ok = head("POST /clawd-pet/event HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nX-Clawd-Token: good\r\n\r\n");
        assert_eq!(admit("POST", "/clawd-pet/event", &ok, yes), Ok(()));
        let no_token = head("POST /clawd-pet/event HTTP/1.1\r\nHost: 127.0.0.1:23490\r\n\r\n");
        assert_eq!(admit("POST", "/clawd-pet/event", &no_token, yes), Err(401));
        let wrong = head("POST /clawd-pet/event HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nX-Clawd-Token: bad\r\n\r\n");
        assert_eq!(admit("POST", "/clawd-pet/event", &wrong, yes), Err(401));
        let page =
            head("POST /clawd-pet/event HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nOrigin: https://example.com\r\nX-Clawd-Token: good\r\n\r\n");
        assert_eq!(admit("POST", "/clawd-pet/event", &page, yes), Err(403));
        let rebound = head("POST /clawd-pet/event HTTP/1.1\r\nHost: evil.example:23490\r\nX-Clawd-Token: good\r\n\r\n");
        assert_eq!(admit("POST", "/clawd-pet/event", &rebound, yes), Err(403));
        let no_host = head("POST /clawd-pet/event HTTP/1.1\r\nX-Clawd-Token: good\r\n\r\n");
        assert_eq!(admit("POST", "/clawd-pet/event", &no_host, yes), Err(403));
        // The ping needs no token, but the same Host and no Origin.
        let ping = head("GET /clawd-pet/ping HTTP/1.1\r\nHost: 127.0.0.1:23490\r\n\r\n");
        assert_eq!(admit("GET", "/clawd-pet/ping", &ping, yes), Ok(()));
        let page_ping = head("GET /clawd-pet/ping HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nOrigin: null\r\n\r\n");
        assert_eq!(admit("GET", "/clawd-pet/ping", &page_ping, yes), Err(403));
        // Any other GET needs the token like the rest.
        assert_eq!(admit("GET", "/clawd-pet/event", &ping, yes), Err(401));
        assert_eq!(admit("GET", "/", &ping, yes), Err(401));
        // The ping reads no body, so one that says it has a body is turned away.
        let sized = head("GET /clawd-pet/ping HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nContent-Length: 16777216\r\n\r\n");
        assert_eq!(admit("GET", "/clawd-pet/ping", &sized, yes), Err(400));
        let chunked = head("GET /clawd-pet/ping HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nTransfer-Encoding: chunked\r\n\r\n");
        assert_eq!(admit("GET", "/clawd-pet/ping", &chunked, yes), Err(400));
        let empty = head("GET /clawd-pet/ping HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(admit("GET", "/clawd-pet/ping", &empty, yes), Ok(()));
    }

    #[test]
    fn reads_chunked_and_sized_bodies() {
        let h = head("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n");
        let body = read_body(&mut Cursor::new(&b"3\r\nabc\r\n2;x=1\r\nde\r\n0\r\nTrailer: 1\r\n\r\n"[..]), &h).unwrap();
        assert_eq!(body, b"abcde");
        let h = head("POST / HTTP/1.1\r\nContent-Length: 4\r\n\r\n");
        assert_eq!(read_body(&mut Cursor::new(&b"wxyz"[..]), &h).unwrap(), b"wxyz");
    }

    #[test]
    fn a_huge_chunk_size_is_turned_down_not_overflowed() {
        let h = head("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n");
        let err = read_body(&mut Cursor::new(&b"1\r\nA\r\nffffffffffffffff\r\nB\r\n0\r\n\r\n"[..]), &h).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        let too_big = format!("{:x}\r\n", MAX_BODY + 1);
        assert!(read_body(&mut Cursor::new(too_big.as_bytes()), &h).is_err());
        let h = head(&format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1));
        assert!(read_body(&mut Cursor::new(&b""[..]), &h).is_err());
    }

    #[test]
    fn endless_lines_are_cut_off() {
        let long = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(MAX_HEAD));
        assert!(read_head(&mut Cursor::new(long.as_bytes())).is_err());
        let h = head("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n");
        let framing = format!("1;{}\r\nA\r\n0\r\n\r\n", "x".repeat(MAX_CHUNK_LINE));
        assert!(read_body(&mut Cursor::new(framing.as_bytes()), &h).is_err());
    }

    #[test]
    fn connections_beyond_the_limit_are_turned_away() {
        static OPEN: AtomicUsize = AtomicUsize::new(0);
        let a = Slot::take(&OPEN, 2).unwrap();
        let _b = Slot::take(&OPEN, 2).unwrap();
        assert!(Slot::take(&OPEN, 2).is_none());
        drop(a);
        assert!(Slot::take(&OPEN, 2).is_some());
        assert_eq!(OPEN.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn when_all_waiting_places_are_taken_the_oldest_is_shut() {
        static PLACES: Waiting = Waiting { next: AtomicU64::new(0), list: Mutex::new(VecDeque::new()) };
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let clients: Vec<TcpStream> = (0..3).map(|_| TcpStream::connect(addr).unwrap()).collect();
        let mut served: Vec<TcpStream> = (0..3).map(|_| listener.accept().unwrap().0).collect();
        let first = PLACES.take(&served[0], 2).unwrap();
        let second = PLACES.take(&served[1], 2).unwrap();
        let third = PLACES.take(&served[2], 2).unwrap();
        assert_eq!(PLACES.len(), 2);
        // The oldest one's read ends at once instead of waiting for bytes that never come.
        served[0].set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let started = Instant::now();
        let mut buf = [0u8; 8];
        assert!(matches!(served[0].read(&mut buf), Ok(0) | Err(_)));
        assert!(started.elapsed() < Duration::from_secs(2));
        // The other two are still open.
        served[1].set_read_timeout(Some(Duration::from_millis(100))).unwrap();
        assert!(served[1].read(&mut buf).is_err());
        drop(first);
        assert_eq!(PLACES.len(), 2);
        drop((second, third));
        assert_eq!(PLACES.len(), 0);
        drop(clients);
    }

    #[test]
    fn a_head_that_trickles_in_is_cut_off_and_gives_its_place_back() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let client = std::thread::spawn(move || {
            let mut c = TcpStream::connect(addr).unwrap();
            // A byte every 100 ms: each read is quick, the head never ends.
            for b in b"GET /clawd-pet/ping HTTP/1.1\r\nX: aaaaaaaaaaaaaaaaaaaaaaaa".iter() {
                if c.write_all(&[*b]).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let (stream, _) = listener.accept().unwrap();
        let before = WAITING.len();
        let waiting = WAITING.take(&stream, usize::MAX).unwrap();
        let started = Instant::now();
        let err = read_request(&stream, waiting, Duration::from_millis(500)).err().expect("should time out");
        assert!(matches!(err.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock), "{err:?}");
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(WAITING.len(), before);
        drop(stream);
        client.join().unwrap();
    }
}
