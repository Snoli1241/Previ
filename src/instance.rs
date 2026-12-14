//! One Previ window takes the PDFs you open from Explorer, as new tabs. The running window
//! listens on a local port (127.0.0.1 only) and writes the port and a random key to a small
//! file in Previ's settings folder; a second launch hands its files over and exits.
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

fn instance_file() -> Option<PathBuf> {
    crate::shell::config_dir().map(|d| d.join("instance"))
}

fn random_key() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut h = RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.write_u32(std::process::id());
    let a = h.finish();
    let mut h2 = RandomState::new().build_hasher();
    h2.write_u64(a);
    format!("{:016x}{:016x}", a, h2.finish())
}

/// Sends `files` to a running Previ window. True if one took them.
pub fn forward(files: &[PathBuf]) -> bool {
    let Some(text) = instance_file().and_then(|p| std::fs::read_to_string(p).ok()) else { return false };
    let mut parts = text.split_whitespace();
    let (Some(port), Some(key)) = (parts.next().and_then(|p| p.parse::<u16>().ok()), parts.next()) else { return false };
    let Ok(mut s) = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(400)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let mut msg = format!("{key}\n");
    for f in files {
        let abs = std::fs::canonicalize(f).unwrap_or_else(|_| f.clone());
        msg.push_str(&abs.to_string_lossy());
        msg.push('\n');
    }
    msg.push('\n');
    if s.write_all(msg.as_bytes()).is_err() {
        return false;
    }
    let mut reply = String::new();
    BufReader::new(s).read_line(&mut reply).is_ok() && reply.trim() == "ok"
}

/// Starts listening for files from later launches; they arrive on `tx`.
pub fn listen(tx: Sender<Vec<PathBuf>>, wake: impl Fn() + Send + 'static) {
    // another Previ window already takes files from Explorer: leave that job to it
    if forward(&[]) {
        return;
    }
    let Ok(l) = TcpListener::bind(("127.0.0.1", 0)) else { return };
    let Ok(addr) = l.local_addr() else { return };
    let key = random_key();
    let Some(path) = instance_file() else { return };
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if std::fs::write(&path, format!("{} {}", addr.port(), key)).is_err() {
        return;
    }
    std::thread::spawn(move || {
        for conn in l.incoming().flatten() {
            let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
            let mut r = BufReader::new(&conn);
            let mut first = String::new();
            if r.read_line(&mut first).is_err() || first.trim() != key {
                continue;
            }
            let mut files = vec![];
            loop {
                let mut line = String::new();
                match r.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) if line.trim().is_empty() => break,
                    Ok(_) => files.push(PathBuf::from(line.trim_end_matches(['\r', '\n']))),
                    Err(_) => break,
                }
            }
            let _ = (&conn).write_all(b"ok\n");
            if !files.is_empty() {
                let _ = tx.send(files);
                wake();
            }
        }
    });
}
