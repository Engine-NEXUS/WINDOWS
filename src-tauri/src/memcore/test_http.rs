//! Shared HTTP mock server for memcore network tests.

#[cfg(test)]
use std::io::{Read, Write};
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(test)]
use std::sync::{Arc, Mutex};
#[cfg(test)]
use std::time::Duration;

/// Read one HTTP request: up to the end of the headers, then as many body bytes as `Content-Length` says.
#[cfg(test)]
fn read_request(sock: &mut impl Read) -> Vec<u8> {
    let mut all = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        if let Some(head) = all.windows(4).position(|w| w == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&all[..head]).to_ascii_lowercase();
            let length: usize = headers
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(0);
            if all.len() >= head + 4 + length {
                return all;
            }
        }
        match sock.read(&mut buf) {
            Ok(0) | Err(_) => return all,
            Ok(n) => all.extend_from_slice(&buf[..n]),
        }
    }
}

#[cfg(test)]
pub(crate) fn start_mock_server<F>(handler: F) -> (String, Arc<Mutex<Vec<String>>>, Arc<AtomicBool>)
where
    F: Fn(&str) -> (u16, Vec<(&'static str, String)>, String) + Send + Sync + 'static,
{
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let handler = Arc::new(handler);

    let stop_clone = stop.clone();
    let requests_clone = requests.clone();
    std::thread::spawn(move || {
        while !stop_clone.load(Ordering::Relaxed) {
            let Ok((mut sock, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            let _ = sock.set_nonblocking(false);
            let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
            // The whole request, headers and body: answering and closing with part of an upload unread resets the
            // connection, and the client then reports a send failure instead of the status.
            let req = String::from_utf8_lossy(&read_request(&mut sock)).to_string();
            requests_clone.lock().unwrap().push(req.clone());

            let (status, headers, body) = handler(&req);
            let mut header_lines = String::new();
            for (k, v) in headers {
                header_lines.push_str(&format!("{k}: {v}\r\n"));
            }
            let resp = format!(
                "HTTP/1.1 {status} OK\r\n{header_lines}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes());
        }
    });

    (format!("http://{addr}"), requests, stop)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    #[test]
    fn a_request_arriving_in_pieces_is_read_whole_before_the_answer() {
        let (base, requests, stop) = super::start_mock_server(|_| (429, vec![], "{}".to_string()));
        let mut sock = std::net::TcpStream::connect(base.trim_start_matches("http://")).unwrap();
        let body = "x".repeat(20_000);
        let head = format!("POST /u HTTP/1.1\r\nHost: t\r\nContent-Length: {}\r\n\r\n", body.len() + 3);
        sock.write_all(head.as_bytes()).unwrap();
        sock.write_all(body.as_bytes()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(60));
        sock.write_all(b"END").unwrap();
        let mut answer = String::new();
        sock.read_to_string(&mut answer).expect("the connection is closed cleanly, not reset");
        assert!(answer.starts_with("HTTP/1.1 429"), "{answer}");
        assert!(requests.lock().unwrap()[0].ends_with("END"), "the last bytes were read");
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}
