//! Local Renode Monitor transport. All blocking IO is isolated from the UI.
use anyhow::{anyhow, bail, ensure, Context, Result};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, Sender, SyncSender},
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Telnet {
    state: u8,
    verb: u8,
}
impl Telnet {
    fn feed(&mut self, bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let (mut out, mut replies) = (vec![], vec![]);
        for &b in bytes {
            match self.state {
                0 => {
                    if b == 255 {
                        self.state = 1
                    } else {
                        out.push(b)
                    }
                }
                1 => match b {
                    255 => {
                        out.push(b);
                        self.state = 0
                    }
                    250 => self.state = 3,
                    251..=254 => {
                        self.verb = b;
                        self.state = 2
                    }
                    _ => self.state = 0,
                },
                2 => {
                    if self.verb == 251 {
                        replies.extend([255, 254, b])
                    } else if self.verb == 253 {
                        replies.extend([255, 252, b])
                    }
                    self.state = 0
                }
                3 => {
                    if b == 255 {
                        self.state = 4
                    }
                }
                4 => self.state = if b == 240 { 0 } else { 3 },
                _ => self.state = 0,
            }
        }
        (out, replies)
    }
}
fn strip_terminal(s: &[u8]) -> String {
    let mut out = vec![];
    let mut i = 0;
    while i < s.len() {
        let b = s[i];
        if b == 27 && s.get(i + 1) == Some(&b'[') {
            i += 2;
            while i < s.len() {
                let x = s[i];
                i += 1;
                if (0x40..=0x7e).contains(&x) {
                    break;
                }
            }
        } else {
            if b == b'\n' || b == b'\r' || b == b'\t' || b >= 32 {
                out.push(b)
            }
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).replace('\r', "")
}
fn prompt(s: &str) -> bool {
    let tail = s.rsplit('\n').next().unwrap_or("").trim();
    tail.starts_with('(')
        && tail.ends_with(')')
        && tail.len() > 2
        && tail[1..tail.len() - 1]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_- .".contains(c))
}
fn reported_error(s: &str) -> bool {
    s.lines().any(|l| {
        let l = l.trim().to_lowercase();
        l.starts_with("error")
            || l.contains("there was an error")
            || l.contains("no such command")
            || l.contains("could not find")
            || l.contains("unknown command")
            || l.contains("exception was thrown")
            || l.contains("bad parameters")
            || l.contains("not a valid")
    })
}
pub struct Monitor {
    stream: TcpStream,
    decoder: Telnet,
}
impl Monitor {
    pub fn connect(port: u16) -> Result<Self> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_millis(250)))?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        let mut m = Self {
            stream,
            decoder: Telnet::default(),
        };
        m.read_prompt(Duration::from_secs(15))?;
        Ok(m)
    }
    fn read_prompt(&mut self, timeout: Duration) -> Result<String> {
        let start = Instant::now();
        let mut raw = vec![];
        let mut buf = [0u8; 8192];
        loop {
            if start.elapsed() > timeout {
                bail!("Monitor prompt timeout; connection state uncertain")
            };
            match self.stream.read(&mut buf) {
                Ok(0) => bail!("Monitor closed connection"),
                Ok(n) => {
                    let (data, reply) = self.decoder.feed(&buf[..n]);
                    if !reply.is_empty() {
                        self.stream.write_all(&reply)?
                    }
                    raw.extend(data);
                    ensure!(raw.len() < 8 * 1024 * 1024, "Monitor response too large");
                    let text = strip_terminal(&raw);
                    if prompt(&text) {
                        return Ok(text);
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    pub fn execute(&mut self, command: &str) -> Result<String> {
        ensure!(
            !command.chars().any(|c| matches!(c, '\r' | '\n' | '\0')),
            "one command per request"
        );
        // Renode's terminal handles CR and LF as separate Enter presses.
        let mut line = command.as_bytes().to_vec();
        line.push(b'\r');
        self.stream.write_all(&line)?;
        self.read_prompt(Duration::from_secs(120))
    }
}
/// Locate the Windows runtime shipped beside the Redge executable.
pub fn bundled_executable() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        let app = std::env::current_exe().ok()?;
        let path = app
            .parent()?
            .join("runtime")
            .join("renode")
            .join("renode.exe");
        path.is_file().then_some(path)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Resolve the default command even when a desktop launch inherited an old PATH.
pub fn default_executable() -> String {
    if let Some(path) = std::env::var_os("REDGE_RENODE").filter(|p| !p.is_empty()) {
        return path.to_string_lossy().into_owned();
    }
    if let Some(path) = bundled_executable() {
        return path.to_string_lossy().into_owned();
    }
    #[cfg(windows)]
    {
        for directory in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(root) = std::env::var_os(directory) {
                let path = std::path::PathBuf::from(root)
                    .join("Renode")
                    .join("renode.exe");
                if path.is_file() {
                    return path.to_string_lossy().into_owned();
                }
            }
        }
    }
    "renode".into()
}

#[cfg(windows)]
struct ChildJob {
    _handle: std::os::windows::io::OwnedHandle,
}

#[cfg(windows)]
impl ChildJob {
    fn attach(child: &Child) -> std::io::Result<Self> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        // The handle belongs to Redge, so Windows closes it even on app termination.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(job);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&limits) as u32,
            ) == 0
                || AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) == 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(Self { _handle: job })
        }
    }
}

pub struct Session {
    pub monitor: Monitor,
    child: Option<Child>,
    #[cfg(windows)]
    _job: Option<ChildJob>,
}
impl Session {
    pub fn attach(port: u16) -> Result<Self> {
        Ok(Self {
            monitor: Monitor::connect(port)?,
            child: None,
            #[cfg(windows)]
            _job: None,
        })
    }
    pub fn launch(executable: &str, port: u16, logs: Sender<Message>) -> Result<Self> {
        let port = if port == 0 {
            std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?
                .local_addr()?
                .port()
        } else {
            port
        };
        ensure!(port > 1024, "use an unprivileged port");
        ensure!(
            TcpStream::connect_timeout(
                &SocketAddr::from(([127, 0, 0, 1], port)),
                Duration::from_millis(150)
            )
            .is_err(),
            "port already in use; attach explicitly instead"
        );
        let detected;
        let executable = match executable.trim() {
            "" | "renode" => {
                detected = default_executable();
                &detected
            }
            path => path.trim_matches('"'),
        };
        let mut command = Command::new(executable);
        command
            .args(["--disable-gui", "--plain", "-P", &port.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().with_context(|| format!(
            "Could not start Renode at {executable:?}. Check the executable path in the Renode field"
        ))?;
        #[cfg(windows)]
        let job = match ChildJob::attach(&child) {
            Ok(job) => Some(job),
            Err(error) => {
                let _ = logs.send(Message::Log(format!(
                    "Could not register Renode for automatic exit cleanup: {error}"
                )));
                None
            }
        };
        let _ = logs.send(Message::Log(format!("Renode executable: {executable}")));
        fn pump<R: Read + Send + 'static>(reader: Option<R>, logs: Sender<Message>) {
            if let Some(r) = reader {
                thread::spawn(move || {
                    for line in BufReader::new(r).lines().map_while(|line| line.ok()) {
                        if logs.send(Message::Log(line)).is_err() {
                            break;
                        }
                    }
                });
            }
        }
        pump(child.stdout.take(), logs.clone());
        pump(child.stderr.take(), logs);
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = child.try_wait()? {
                bail!("Renode exited: {status}")
            }
            match Monitor::connect(port) {
                Ok(m) => {
                    return Ok(Self {
                        monitor: m,
                        child: Some(child),
                        #[cfg(windows)]
                        _job: job,
                    })
                }
                Err(e) => {
                    if Instant::now() > deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(e.context("Renode startup timed out"));
                    }
                    thread::sleep(Duration::from_millis(250));
                }
            }
        }
    }
    pub fn batch(&mut self, commands: &[String]) -> Result<Vec<String>> {
        let mut responses = vec![];
        for command in commands {
            let response = self.monitor.execute(command)?;
            if reported_error(&response) {
                bail!("{command}\n{response}")
            }
            responses.push(response)
        }
        Ok(responses)
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Some(c) = &mut self.child {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
#[derive(Debug)]
pub enum Request {
    Launch { exe: String, port: u16 },
    Attach(u16),
    Disconnect,
    Batch { tag: String, commands: Vec<String> },
    Uart { port: u16, input: Option<String> },
}
#[derive(Debug)]
pub enum Message {
    Connected,
    Disconnected,
    Log(String),
    Done { tag: String, responses: Vec<String> },
    Error { tag: String, error: String },
    Uart(String),
}
pub struct Worker {
    pub tx: SyncSender<Request>,
    pub rx: Receiver<Message>,
}
impl Default for Worker {
    fn default() -> Self {
        Self::new()
    }
}
impl Worker {
    pub fn new() -> Self {
        let (tx, requests) = mpsc::sync_channel(32);
        let (messages, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut session: Option<Session> = None;
            let mut uart: Option<(u16, TcpStream)> = None;
            loop {
                match requests.recv_timeout(Duration::from_millis(50)) {
                    Ok(req) => match req {
                        Request::Disconnect => {
                            session = None;
                            uart = None;
                            let _ = messages.send(Message::Disconnected);
                        }
                        Request::Launch { exe, port } => {
                            session = None;
                            uart = None;
                            match Session::launch(&exe, port, messages.clone()) {
                                Ok(s) => {
                                    session = Some(s);
                                    let _ = messages.send(Message::Connected);
                                }
                                Err(e) => {
                                    let _ = messages.send(Message::Error {
                                        tag: "launch".into(),
                                        error: format!("{e:#}"),
                                    });
                                }
                            }
                        }
                        Request::Attach(port) => {
                            session = None;
                            uart = None;
                            match Session::attach(port) {
                                Ok(s) => {
                                    session = Some(s);
                                    let _ = messages.send(Message::Connected);
                                }
                                Err(e) => {
                                    let _ = messages.send(Message::Error {
                                        tag: "attach".into(),
                                        error: format!("{e:#}"),
                                    });
                                }
                            }
                        }
                        Request::Batch { tag, commands } => {
                            let result = session
                                .as_mut()
                                .ok_or_else(|| anyhow!("not connected"))
                                .and_then(|s| s.batch(&commands));
                            match result {
                                Ok(responses) => {
                                    let _ = messages.send(Message::Done { tag, responses });
                                }
                                Err(e) => {
                                    session = None;
                                    uart = None;
                                    let _ = messages.send(Message::Error {
                                        tag,
                                        error: format!("{e:#}; session closed, check remote state"),
                                    });
                                    let _ = messages.send(Message::Disconnected);
                                }
                            }
                        }
                        Request::Uart { port, input } => {
                            let result = (|| -> Result<()> {
                                if uart.as_ref().map(|x| x.0) != Some(port) {
                                    let s = TcpStream::connect_timeout(
                                        &SocketAddr::from(([127, 0, 0, 1], port)),
                                        Duration::from_secs(2),
                                    )?;
                                    s.set_nonblocking(true)?;
                                    uart = Some((port, s));
                                }
                                if let Some(input) = input {
                                    uart.as_mut().unwrap().1.write_all(input.as_bytes())?;
                                }
                                Ok(())
                            })();
                            if let Err(e) = result {
                                uart = None;
                                let _ = messages.send(Message::Error {
                                    tag: "uart".into(),
                                    error: e.to_string(),
                                });
                            }
                        }
                    },
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if let Some((_, s)) = &mut uart {
                    let mut buf = [0u8; 4096];
                    match s.read(&mut buf) {
                        Ok(0) => uart = None,
                        Ok(n) => {
                            let _ = messages.send(Message::Uart(
                                String::from_utf8_lossy(&buf[..n]).into_owned(),
                            ));
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(_) => uart = None,
                    }
                }
            }
        });
        Self { tx, rx }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prompt_detection() {
        assert!(prompt("hello\n(machine-0) "));
        assert!(!prompt("(monitor) start"));
    }
    #[test]
    fn telnet_split() {
        let mut t = Telnet::default();
        assert!(t.feed(&[255, 251]).0.is_empty());
        assert_eq!(t.feed(&[1, b'x']), (vec![b'x'], vec![255, 254, 1]));
    }
    #[test]
    fn ansi() {
        assert_eq!(strip_terminal(b"\x1b[32m(monitor)\x1b[0m "), "(monitor) ");
    }
}

pub mod telemetry;
