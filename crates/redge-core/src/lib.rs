//! Project model, script export, event analysis and deterministic demonstration.
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Medium {
    All,
    Range,
    RangeLoss,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    pub platform: String,
    pub firmware: String,
    pub radio: String,
    pub uart: String,
    pub position: [f64; 3],
    pub enabled: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub schema: u32,
    pub name: String,
    pub seed: u32,
    pub medium: Medium,
    pub range: f64,
    pub tx_ratio: f64,
    pub rx_ratio: f64,
    pub nodes: Vec<Node>,
}
impl Node {
    pub fn new(name: String, position: [f64; 3]) -> Self {
        Self {
            name,
            platform: "platforms/cpus/cc2538.repl".into(),
            firmware: String::new(),
            radio: "sysbus.radio".into(),
            uart: "sysbus.uart0".into(),
            position,
            enabled: true,
        }
    }
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
}
// Restrict generated paths to a single safe Monitor token. No shell expansion.
fn path_token(s: &str) -> bool {
    !s.trim().is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || "_-. /:\\()[]".contains(c))
}
fn monitor_path(path: &str) -> String {
    path.replace('\\', "/").replace(' ', "\\ ")
}
fn resolve_asset(asset: &mut String, folder: &Path, renode_resource: bool) {
    if asset.is_empty() || Path::new(asset.as_str()).is_absolute() {
        return;
    }
    let local = folder.join(asset.as_str());
    if local.is_file() {
        *asset = local.to_string_lossy().into_owned();
    } else if let Some(legacy) = asset.strip_prefix("examples/") {
        // Older bundled examples stored paths relative to the repository root.
        let beside_project = folder.join(legacy);
        if beside_project.is_file() {
            *asset = beside_project.to_string_lossy().into_owned();
        } else if !renode_resource {
            *asset = local.to_string_lossy().into_owned();
        }
    } else if !renode_resource {
        *asset = local.to_string_lossy().into_owned();
    }
}
impl Project {
    pub fn demo() -> Self {
        let mut p = Self {
            schema: 1,
            name: "Mesh laboratory".into(),
            seed: 42,
            medium: Medium::Range,
            range: 46.,
            tx_ratio: 1.,
            rx_ratio: 0.5,
            nodes: vec![],
        };
        for (name, x, y) in [
            ("border-router", 50., 20.),
            ("sensor-01", 18., 44.),
            ("sensor-02", 83., 42.),
            ("sensor-03", 12., 83.),
            ("sensor-04", 51., 78.),
            ("sensor-05", 91., 88.),
        ] {
            p.nodes.push(Node::new(name.into(), [x, y, 0.]));
        }
        p
    }
    pub fn unique_name(&self) -> String {
        (1..)
            .map(|i| format!("node-{i:02}"))
            .find(|n| self.nodes.iter().all(|x| &x.name != n))
            .unwrap()
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(self.schema == 1, "unsupported project schema");
        ensure!(
            self.range.is_finite() && self.range > 0.,
            "range must be positive and finite"
        );
        ensure!(
            (0.0..=1.0).contains(&self.tx_ratio) && (0.0..=1.0).contains(&self.rx_ratio),
            "ratios must be in [0,1]"
        );
        let mut names = HashSet::new();
        for n in &self.nodes {
            ensure!(
                identifier(&n.name) && names.insert(&n.name),
                "invalid/duplicate node name: {}",
                n.name
            );
            ensure!(
                identifier(&n.radio) && identifier(&n.uart),
                "invalid peripheral path: {}",
                n.name
            );
            ensure!(
                n.position.iter().all(|v| v.is_finite() && v.abs() <= 1e6),
                "invalid position: {}",
                n.name
            );
            ensure!(
                path_token(&n.platform),
                "platform path contains unsupported characters"
            );
            ensure!(
                n.firmware.is_empty() || path_token(&n.firmware),
                "firmware path contains unsupported characters"
            );
        }
        Ok(())
    }
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = std::path::absolute(path.as_ref())?;
        let mut project: Self = serde_json::from_slice(&fs::read(&path)?)?;
        let folder = path
            .parent()
            .context("project must be inside a directory")?;
        for node in &mut project.nodes {
            resolve_asset(&mut node.platform, folder, true);
            resolve_asset(&mut node.firmware, folder, false);
        }
        project.validate()?;
        Ok(project)
    }
    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = std::path::absolute(path.as_ref())?;
        let folder = path
            .parent()
            .context("project must be inside a directory")?;
        let mut saved = self.clone();
        for node in &mut saved.nodes {
            for asset in [&mut node.platform, &mut node.firmware] {
                if let Ok(relative) = Path::new(asset).strip_prefix(folder) {
                    if !relative.as_os_str().is_empty() {
                        *asset = relative.to_string_lossy().replace('\\', "/");
                    }
                }
            }
        }
        saved.validate()?;
        fs::write(path, serde_json::to_vec_pretty(&saved)?)?;
        Ok(())
    }
    pub fn in_range(&self, a: &Node, b: &Node) -> bool {
        a.enabled
            && b.enabled
            && (self.medium == Medium::All
                || a.position
                    .iter()
                    .zip(b.position)
                    .map(|(x, y)| (x - y).powi(2))
                    .sum::<f64>()
                    .sqrt()
                    <= self.range)
    }
    pub fn commands(&self) -> Result<Vec<String>> {
        self.validate()?;
        let mut c = vec![
            format!("emulation SetSeed {}", self.seed),
            "emulation CreateIEEE802_15_4Medium \"wireless\"".into(),
        ];
        match self.medium {
            Medium::All => {}
            Medium::Range => c.push(format!("wireless SetRangeWirelessFunction {}", self.range)),
            Medium::RangeLoss => c.push(format!(
                "wireless SetRangeLossWirelessFunction {} {} {}",
                self.range, self.tx_ratio, self.rx_ratio
            )),
        }
        for n in &self.nodes {
            c.push(format!("mach create \"{}\"", n.name));
            c.push(format!(
                "machine LoadPlatformDescription @{}",
                monitor_path(&n.platform)
            ));
            if !n.firmware.is_empty() {
                c.push(format!("sysbus LoadELF @{}", monitor_path(&n.firmware)));
            }
            if n.enabled {
                c.push(format!("connector Connect {} wireless", n.radio));
                c.push(position_command(n));
            }
        }
        Ok(c)
    }
    pub fn script(&self) -> Result<String> {
        Ok(format!(
            "# Generated by Redge. Load into an empty Renode instance.\n{}\n",
            self.commands()?.join("\n")
        ))
    }
}
pub fn position_command(n: &Node) -> String {
    format!(
        "wireless SetPosition {} {} {} {}",
        n.radio, n.position[0], n.position[1], n.position[2]
    )
}
pub fn select_command(n: &Node) -> String {
    format!("mach set \"{}\"", n.name)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Tx,
    Rx,
    Parent,
    Uart,
    Note,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub time: f64,
    pub kind: Kind,
    pub node: String,
    #[serde(default)]
    pub peer: Option<String>,
    #[serde(default)]
    pub packet: Option<String>,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub text: String,
}
impl Event {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.time.is_finite() && self.time >= 0.,
            "invalid event timestamp"
        );
        ensure!(!self.node.is_empty(), "missing event node");
        Ok(())
    }
}
pub fn read_events(path: impl AsRef<Path>) -> Result<Vec<Event>> {
    let mut events = vec![];
    for (i, line) in fs::read_to_string(path)?.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let e: Event = serde_json::from_str(line).with_context(|| format!("line {}", i + 1))?;
        e.validate()?;
        events.push(e);
    }
    events.sort_by(|a, b| a.time.total_cmp(&b.time));
    Ok(events)
}
pub fn write_events(path: impl AsRef<Path>, events: &[Event]) -> Result<()> {
    let mut out = String::new();
    for e in events {
        e.validate()?;
        out.push_str(&serde_json::to_string(e)?);
        out.push('\n');
    }
    fs::write(path, out)?;
    Ok(())
}
#[derive(Debug, Default, Serialize)]
pub struct Metrics {
    pub tx: usize,
    pub rx: usize,
    pub matched: usize,
    pub pdr: Option<f64>,
    pub latency_ms: Option<f64>,
    pub goodput_bps: Option<f64>,
    pub window_seconds: f64,
}
/// PDR only over uniquely identified unicast transmissions, duplicate RXs ignored.
/// Packet ID must identify one attempt globally, and RX.node must equal TX.peer.
pub fn metrics(events: &[Event]) -> Metrics {
    let mut m = Metrics::default();
    let mut tx = HashMap::new();
    let mut duplicate = HashSet::new();
    let mut ordered: Vec<_> = events.iter().collect();
    ordered.sort_by(|a, b| a.time.total_cmp(&b.time));
    for &e in &ordered {
        match e.kind {
            Kind::Tx => {
                m.tx += 1;
                if let (Some(id), Some(_)) = (&e.packet, &e.peer) {
                    if tx.insert(id.as_str(), e).is_some() {
                        duplicate.insert(id.as_str());
                    }
                }
            }
            Kind::Rx => m.rx += 1,
            _ => {}
        }
    }
    let eligible = tx.len().saturating_sub(duplicate.len());
    let mut seen = HashSet::new();
    let mut delay = 0.;
    let mut bytes = 0u64;
    for &e in &ordered {
        if e.kind != Kind::Rx {
            continue;
        }
        if let Some(id) = &e.packet {
            if let Some(t) = tx.get(id.as_str()) {
                if !duplicate.contains(id.as_str())
                    && t.peer.as_ref() == Some(&e.node)
                    && e.peer.as_ref() == Some(&t.node)
                    && e.time >= t.time
                    && seen.insert(id.as_str())
                {
                    delay += e.time - t.time;
                    bytes = bytes.saturating_add(e.bytes);
                }
            }
        }
    }
    m.matched = seen.len();
    m.pdr = (eligible > 0).then(|| m.matched as f64 / eligible as f64);
    m.latency_ms = (m.matched > 0).then(|| delay * 1000. / m.matched as f64);
    let first = ordered
        .iter()
        .find(|e| matches!(e.kind, Kind::Tx | Kind::Rx));
    let last = ordered
        .iter()
        .rev()
        .find(|e| matches!(e.kind, Kind::Tx | Kind::Rx));
    if let (Some(a), Some(b)) = (first, last) {
        m.window_seconds = b.time - a.time;
    }
    m.goodput_bps =
        (m.window_seconds > 0. && eligible > 0).then(|| bytes as f64 * 8. / m.window_seconds);
    m
}
pub fn parents(events: &[Event]) -> HashMap<String, String> {
    let mut sorted: Vec<_> = events.iter().filter(|e| e.kind == Kind::Parent).collect();
    sorted.sort_by(|a, b| a.time.total_cmp(&b.time));
    let mut map = HashMap::new();
    for e in sorted {
        if let Some(p) = &e.peer {
            map.insert(e.node.clone(), p.clone());
        } else {
            map.remove(&e.node);
        }
    }
    map
}
/// Synthetic preview, not a hardware or RF simulation.
pub struct Demo {
    pub time: f64,
    seq: u64,
    rng: u64,
}
impl Demo {
    pub fn new(seed: u32) -> Self {
        Self {
            time: 0.,
            seq: 0,
            rng: u64::from(seed).wrapping_add(1),
        }
    }
    pub fn step(&mut self, p: &Project) -> Vec<Event> {
        self.time += 0.25;
        self.seq += 1;
        let nodes: Vec<_> = p.nodes.iter().filter(|n| n.enabled).collect();
        if nodes.len() < 2 {
            return vec![];
        }
        self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        let i = (self.seq as usize) % nodes.len();
        let a = nodes[i];
        let b = nodes[(i + 1) % nodes.len()];
        let id = format!("demo-{}", self.seq);
        let make = |kind, node: &Node, peer: &Node, time| Event {
            time,
            kind,
            node: node.name.clone(),
            peer: Some(peer.name.clone()),
            packet: Some(id.clone()),
            bytes: 32,
            text: "synthetic preview".into(),
        };
        let mut out = vec![make(Kind::Tx, a, b, self.time)];
        if p.in_range(a, b) && (self.rng >> 32) % 10 != 0 {
            out.push(make(Kind::Rx, b, a, self.time + 0.004));
        }
        out
    }
}

#[derive(Debug, Serialize)]
pub struct Frame {
    pub seconds: f64,
    pub captured: u32,
    pub original: u32,
    pub link_type: u32,
    pub hex: String,
}
/// Export complete IEEE 802.15.4 frames with FCS and virtual timestamps.
pub fn write_radio_pcap(path: impl AsRef<Path>, frames: &[Frame]) -> Result<()> {
    let mut output = radio_pcap_header();
    for frame in frames {
        output.extend(radio_pcap_record(frame)?);
    }
    fs::write(path, output)?;
    Ok(())
}

pub fn radio_pcap_header() -> Vec<u8> {
    let mut output = Vec::with_capacity(24);
    output.extend(0xa1b2c3d4u32.to_le_bytes());
    output.extend(2u16.to_le_bytes());
    output.extend(4u16.to_le_bytes());
    output.extend([0; 8]);
    output.extend(127u32.to_le_bytes());
    output.extend(195u32.to_le_bytes());
    output
}

pub fn radio_pcap_record(frame: &Frame) -> Result<Vec<u8>> {
    ensure!(
        frame.link_type == 195
            && frame.captured <= 127
            && frame.captured == frame.original
            && frame.hex.len() == frame.captured as usize * 2,
        "frame is not a complete IEEE 802.15.4 frame"
    );
    ensure!(
        frame.seconds.is_finite() && (0. ..u32::MAX as f64).contains(&frame.seconds),
        "timestamp is outside the PCAP range"
    );
    let mut output = Vec::with_capacity(16 + frame.captured as usize);
    let micros = (frame.seconds * 1e6).round() as u64;
    output.extend(((micros / 1_000_000) as u32).to_le_bytes());
    output.extend(((micros % 1_000_000) as u32).to_le_bytes());
    output.extend(frame.captured.to_le_bytes());
    output.extend(frame.original.to_le_bytes());
    for pair in frame.hex.as_bytes().chunks_exact(2) {
        output.push(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?);
    }
    Ok(output)
}

/// Classic pcap only; does not infer node identity, reception or delivery from a capture.
pub fn read_pcap(path: impl AsRef<Path>) -> Result<Vec<Frame>> {
    let data = fs::read(path)?;
    ensure!(data.len() >= 24, "truncated pcap header");
    let (le, div) = match &data[..4] {
        [0xd4, 0xc3, 0xb2, 0xa1] => (true, 1e6),
        [0xa1, 0xb2, 0xc3, 0xd4] => (false, 1e6),
        [0x4d, 0x3c, 0xb2, 0xa1] => (true, 1e9),
        [0xa1, 0xb2, 0x3c, 0x4d] => (false, 1e9),
        _ => bail!("classic pcap required (export pcapng as pcap in Wireshark)"),
    };
    let word = |s: &[u8]| {
        let a: [u8; 4] = s.try_into().unwrap();
        if le {
            u32::from_le_bytes(a)
        } else {
            u32::from_be_bytes(a)
        }
    };
    let link = word(&data[20..24]) & 0xffff;
    let mut pos = 24;
    let mut frames = vec![];
    while pos < data.len() {
        ensure!(data.len() - pos >= 16, "truncated record");
        let h = &data[pos..pos + 16];
        let captured = word(&h[8..12]);
        let original = word(&h[12..16]);
        let seconds = word(&h[..4]) as f64 + word(&h[4..8]) as f64 / div;
        pos += 16;
        ensure!(
            captured as usize <= data.len() - pos && captured <= original,
            "invalid packet length"
        );
        let bytes = &data[pos..pos + captured as usize];
        let hex = bytes
            .iter()
            .take(128)
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(" ");
        frames.push(Frame {
            seconds,
            captured,
            original,
            link_type: link,
            hex,
        });
        pos += captured as usize;
    }
    Ok(frames)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_firmware_resolves_beside_the_project() {
        let project_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/unicast.redge");
        let project = Project::load(&project_path).unwrap();
        for node in project.nodes {
            assert!(Path::new(&node.firmware).is_absolute());
            assert!(Path::new(&node.firmware).is_file());
            assert_eq!(node.platform, "platforms/cpus/cc2538.repl");
        }
    }

    #[test]
    fn project_round_trip() {
        let p = Project::demo();
        p.validate().unwrap();
        let q: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(p.script().unwrap(), q.script().unwrap());
    }
    #[test]
    fn reject_injection() {
        let mut p = Project::demo();
        p.nodes[0].name = "x\nquit".into();
        assert!(p.commands().is_err());
    }
    #[test]
    fn disabled_not_connected() {
        let mut p = Project::demo();
        p.nodes[0].enabled = false;
        assert!(!p.in_range(&p.nodes[0], &p.nodes[1]));
    }
    #[test]
    fn no_fabricated_pdr() {
        assert!(metrics(&[]).pdr.is_none());
    }
    #[test]
    fn demo_repeatable() {
        let p = Project::demo();
        let mut a = Demo::new(42);
        let mut b = Demo::new(42);
        for _ in 0..40 {
            assert_eq!(
                serde_json::to_string(&a.step(&p)).unwrap(),
                serde_json::to_string(&b.step(&p)).unwrap()
            );
        }
    }
    #[test]
    fn count_unique_rx() {
        let p = Project::demo();
        let mut d = Demo::new(1);
        let mut e = vec![];
        for _ in 0..60 {
            e.extend(d.step(&p));
        }
        let m = metrics(&e);
        let rx = e.iter().find(|e| e.kind == Kind::Rx).unwrap().clone();
        e.push(rx);
        assert_eq!(m.matched, metrics(&e).matched);
        assert_eq!(m.pdr, metrics(&e).pdr);
    }
}
