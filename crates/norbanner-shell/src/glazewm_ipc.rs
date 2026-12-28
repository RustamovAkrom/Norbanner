//! GlazeWM's workspaces, asked over its own local WebSocket (port 6123, as
//! its bars do; MotionWM answers there too). Only what that needs of
//! WebSocket: text messages to and from this computer.

use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    thread,
    time::Duration,
};

const PORT: u16 = 6123;
/// How often it is looked for while it does not run.
const RETRY: Duration = Duration::from_secs(10);
/// The largest message read: a full list of windows is far smaller.
const MAX_MESSAGE: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    /// What the commands call it.
    pub name: String,
    /// What it shows as.
    pub label: String,
    pub focused: bool,
    /// Up on one of the screens.
    pub shown: bool,
}

/// The workspaces in an answer to `query workspaces`; `None` for any other
/// message.
fn workspaces(message: &str) -> Option<Vec<Workspace>> {
    let value: serde_json::Value = serde_json::from_str(message).ok()?;
    let list = value.get("data")?.get("workspaces")?.as_array()?;
    Some(
        list.iter()
            .filter_map(|w| {
                let name = w.get("name")?.as_str()?.to_string();
                let label = w
                    .get("displayName")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(&name)
                    .to_string();
                let flag = |key| w.get(key).and_then(serde_json::Value::as_bool) == Some(true);
                Some(Workspace {
                    label,
                    focused: flag("hasFocus"),
                    shown: flag("isDisplayed"),
                    name,
                })
            })
            .collect(),
    )
}

fn connect() -> io::Result<TcpStream> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, PORT));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(500))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(
        b"GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\n\
          Connection: Upgrade\r\nSec-WebSocket-Key: bm9yYmFubmVyLWdsYXplIQ==\r\n\
          Sec-WebSocket-Version: 13\r\n\r\n",
    )?;
    // The answer's head, byte by byte so no message after it is lost.
    let mut head = Vec::new();
    let mut byte = [0u8];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte)?;
        head.push(byte[0]);
        if head.len() > 4096 {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    if !head.starts_with(b"HTTP/1.1 101") {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(stream)
}

/// One final frame from a client. Clients must mask; a zero mask leaves the
/// text as it is.
fn frame(opcode: u8, text: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x80 | opcode];
    // Only short commands are ever sent.
    let length = text.len().min(125);
    frame.push(0x80 | length as u8);
    frame.extend_from_slice(&[0; 4]);
    frame.extend_from_slice(&text[..length]);
    frame
}

/// The next text message, answering pings on the way.
fn receive(stream: &mut (impl Read + Write)) -> io::Result<String> {
    let mut message = Vec::new();
    loop {
        let mut head = [0u8; 2];
        stream.read_exact(&mut head)?;
        let (last, opcode) = (head[0] & 0x80 != 0, head[0] & 0x0F);
        let length = match head[1] & 0x7F {
            126 => {
                let mut long = [0u8; 2];
                stream.read_exact(&mut long)?;
                u64::from(u16::from_be_bytes(long))
            }
            127 => {
                let mut long = [0u8; 8];
                stream.read_exact(&mut long)?;
                u64::from_be_bytes(long)
            }
            short => u64::from(short),
        };
        if length.saturating_add(message.len() as u64) > MAX_MESSAGE {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut body = vec![0; length as usize];
        stream.read_exact(&mut body)?;
        match opcode {
            0 | 1 => {
                message.append(&mut body);
                if last {
                    return Ok(String::from_utf8_lossy(&message).into_owned());
                }
            }
            8 => return Err(io::ErrorKind::ConnectionAborted.into()),
            9 => stream.write_all(&frame(10, &body))?,
            _ => {}
        }
    }
}

fn follow(changed: &impl Fn(Vec<Workspace>)) -> io::Result<()> {
    let mut stream = connect()?;
    // Silence is normal from here on.
    stream.set_read_timeout(None)?;
    stream.write_all(&frame(1, b"sub --events all"))?;
    stream.write_all(&frame(1, b"query workspaces"))?;
    let mut last = None;
    loop {
        let message = receive(&mut stream)?;
        if let Some(now) = workspaces(&message) {
            if last.as_ref() != Some(&now) {
                changed(now.clone());
                last = Some(now);
            }
        } else if message.contains("\"event_subscription\"") {
            stream.write_all(&frame(1, b"query workspaces"))?;
        }
    }
}

/// Calls `changed` with the workspaces as they change, and with none when
/// GlazeWM goes. Waits for it while it does not run.
pub fn watch(changed: impl Fn(Vec<Workspace>) + Send + 'static) {
    let _ = thread::Builder::new()
        .name("norbanner-glaze-ipc".into())
        .spawn(move || {
            let shown = std::cell::Cell::new(false);
            loop {
                let _ = follow(&|list: Vec<Workspace>| {
                    shown.set(!list.is_empty());
                    changed(list);
                });
                if shown.replace(false) {
                    changed(Vec::new());
                }
                thread::sleep(RETRY);
            }
        });
}

/// Brings a workspace to the front.
pub fn focus(name: &str) {
    let command = format!("command focus --workspace {name}");
    let _ = thread::Builder::new()
        .name("norbanner-glaze-focus".into())
        .spawn(move || {
            if let Ok(mut stream) = connect()
                && stream.write_all(&frame(1, command.as_bytes())).is_ok()
            {
                let _ = receive(&mut stream);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspaces_are_read_from_the_answer() {
        let answer = r#"{"messageType":"client_response","clientMessage":"query workspaces",
            "data":{"workspaces":[{"type":"workspace","name":"1","displayName":null,
            "hasFocus":true,"isDisplayed":true},{"type":"workspace","name":"2",
            "displayName":"web","hasFocus":false,"isDisplayed":false}]},"success":true}"#;
        let list = workspaces(answer).unwrap_or_default();
        assert_eq!(list.len(), 2);
        assert!(list[0].focused && list[0].label == "1");
        assert_eq!(list[1].label, "web");
        assert_eq!(workspaces(r#"{"messageType":"event_subscription"}"#), None);
    }

    /// What comes in and what goes out, apart, as on a socket.
    struct Pipe(io::Cursor<Vec<u8>>, Vec<u8>);

    impl Read for Pipe {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
    }

    impl Write for Pipe {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.1.write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn frames_are_read_back() {
        // A server's frames are not masked: "he" then "llo", a ping between.
        let bytes = [0x01, 2, b'h', b'e', 0x89, 0, 0x80, 3, b'l', b'l', b'o'];
        let mut stream = Pipe(io::Cursor::new(bytes.to_vec()), Vec::new());
        assert_eq!(receive(&mut stream).ok().as_deref(), Some("hello"));
        // The ping was answered.
        assert_eq!(stream.1, frame(10, b""));
        assert_eq!(frame(1, b"ab"), [0x81, 0x82, 0, 0, 0, 0, b'a', b'b']);
    }
}
