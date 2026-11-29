use anyhow::{ensure, Context, Result};
use redge_core::{select_command, Event, Frame, Kind, Project};

#[derive(serde::Deserialize)]
struct Sample {
    #[serde(flatten)]
    event: Event,
    hex: Option<String>,
}

#[derive(Default)]
pub struct TelemetryBatch {
    pub events: Vec<Event>,
    pub frames: Vec<Frame>,
    pub clock: Option<f64>,
    pub dropped: u64,
    pub invalid: u64,
}

impl TelemetryBatch {
    pub fn parse(response: &str) -> Self {
        let mut batch = Self::default();
        for line in response.lines().map(str::trim) {
            if let Some(json) = line.strip_prefix("REDGE_LIVE ") {
                let Ok(sample) = serde_json::from_str::<Sample>(json) else {
                    batch.invalid += 1;
                    continue;
                };
                if sample.event.validate().is_err() {
                    batch.invalid += 1;
                    continue;
                }
                if let Some(hex) = sample.hex {
                    let event = &sample.event;
                    if event.kind == Kind::Tx
                        && event.bytes <= 127
                        && hex.len() == event.bytes as usize * 2
                        && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
                    {
                        batch.frames.push(Frame {
                            seconds: event.time,
                            captured: event.bytes as u32,
                            original: event.bytes as u32,
                            link_type: 195,
                            hex,
                        });
                    } else {
                        batch.invalid += 1;
                    }
                }
                if sample.event.kind == Kind::Uart {
                    if let Some(json) = sample.event.text.strip_prefix("REDGE_EVENT ") {
                        match firmware_event(json, sample.event.time) {
                            Ok(event) if event.validate().is_ok() => batch.events.push(event),
                            _ => batch.invalid += 1,
                        }
                    }
                }
                batch.events.push(sample.event);
            } else if let Some(clock) = line.strip_prefix("REDGE_TIME ") {
                let parsed = clock.split_once(' ').and_then(|(time, dropped)| {
                    Some((time.parse::<f64>().ok()?, dropped.parse::<u64>().ok()?))
                });
                match parsed {
                    Some((time, dropped)) if time.is_finite() && time >= 0. => {
                        batch.clock = Some(time);
                        batch.dropped += dropped;
                    }
                    _ => batch.invalid += 1,
                }
            }
        }
        batch
    }
}

fn firmware_event(json: &str, time: f64) -> Result<Event> {
    let mut value: serde_json::Value = serde_json::from_str(json)?;
    value
        .as_object_mut()
        .context("firmware event must be an object")?
        .entry("time")
        .or_insert_with(|| serde_json::Value::from(time));
    Ok(serde_json::from_value(value)?)
}

pub fn live_commands(project: &Project) -> Result<Vec<String>> {
    let mut commands = project.commands()?;
    let script = include_str!("renode_live.py").replace('\r', "");
    let hex: String = script.bytes().map(|byte| format!("{byte:02x}")).collect();
    commands.push(format!(
        "python \"exec(__import__('binascii').unhexlify('{hex}'))\""
    ));
    commands.push("redge_radio wireless".into());
    for node in project
        .nodes
        .iter()
        .filter(|node| !node.firmware.is_empty())
    {
        commands.push(select_command(node));
        commands.push(format!("redge_uart \"{}\" \"{}\"", node.uart, node.name));
    }
    commands.push("redge_drain".into());
    Ok(commands)
}

pub fn step_live(session: &mut crate::Session, seconds: f64) -> Result<TelemetryBatch> {
    let responses = session.batch(&[
        format!("emulation RunFor \"{seconds:.9}\""),
        "redge_drain".into(),
    ])?;
    let batch = TelemetryBatch::parse(&responses[1]);
    ensure!(batch.clock.is_some(), "missing Renode telemetry clock");
    Ok(batch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_firmware_delivery_reports() {
        let report = firmware_event(
            r#"{"kind":"rx","node":"receiver","peer":"sender","packet":"1","bytes":6}"#,
            0.505,
        )
        .unwrap();
        assert_eq!(report.time, 0.505);
        assert_eq!(report.kind, Kind::Rx);
        assert_eq!(report.packet.as_deref(), Some("1"));
    }

    #[test]
    fn parses_valid_records_and_counts_bad_records() {
        let batch = TelemetryBatch::parse(concat!(
            "prompt\nREDGE_LIVE {\"time\":0.2,\"kind\":\"tx\",\"node\":\"a\",\"bytes\":1,\"hex\":\"be\"}\n",
            "REDGE_LIVE invalid\nREDGE_TIME NaN 1\nREDGE_TIME 0.25 3\n"
        ));
        assert_eq!(batch.events.len(), 1);
        assert_eq!(batch.frames[0].hex, "be");
        assert_eq!(batch.clock, Some(0.25));
        assert_eq!(batch.dropped, 3);
        assert_eq!(batch.invalid, 2);
    }
}

#[derive(Clone, Default, serde::Serialize)]
pub struct Coverage {
    pub started_at: Option<f64>,
    pub ended_at: Option<f64>,
    pub first_retained_at: Option<f64>,
    pub last_retained_at: Option<f64>,
    pub renode_dropped: u64,
    pub invalid_records: u64,
    pub evicted_events: u64,
    pub evicted_frames: u64,
}

impl Coverage {
    pub fn write_retained(
        &self,
        path: impl AsRef<std::path::Path>,
        first: Option<f64>,
        last: Option<f64>,
    ) -> Result<()> {
        let mut coverage = self.clone();
        coverage.first_retained_at = first;
        coverage.last_retained_at = last;
        coverage.write(path)
    }

    pub fn write(&self, export_path: impl AsRef<std::path::Path>) -> Result<()> {
        let mut path = export_path.as_ref().as_os_str().to_owned();
        path.push(".coverage.json");
        std::fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}
