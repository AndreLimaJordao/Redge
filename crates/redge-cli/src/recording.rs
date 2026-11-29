use anyhow::{ensure, Context, Result};
use redge_core::{metrics, radio_pcap_header, radio_pcap_record, read_events, Project};
use redge_renode::telemetry::{live_commands, step_live, Coverage, TelemetryBatch};
use redge_renode::{Message, Session};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    sync::mpsc,
    thread,
};

pub fn record(project: &Project, seconds: f64, output: &Path) -> Result<()> {
    ensure!(
        seconds.is_finite() && seconds >= 0.000_001,
        "duration must be at least one microsecond"
    );
    let commands = live_commands(project)?;
    fs::create_dir(output)
        .with_context(|| format!("create new recording directory {}", output.display()))?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        while let Ok(message) = rx.recv() {
            if let Message::Log(line) = message {
                eprintln!("{line}");
            }
        }
    });

    let mut session = Session::launch("renode", 0, tx)?;
    let event_path = output.join("events.jsonl");
    let pcap_path = output.join("radio.pcap");
    let mut events = BufWriter::new(File::create(&event_path)?);
    let mut pcap = BufWriter::new(File::create(&pcap_path)?);
    pcap.write_all(&radio_pcap_header())?;
    let mut coverage = Coverage::default();
    let mut radio_coverage = Coverage::default();

    let responses = session.batch(&commands)?;
    let mut batch = TelemetryBatch::parse(responses.last().context("missing Renode response")?);
    let start = batch
        .clock
        .context("missing initial Renode telemetry clock")?;
    coverage.started_at = Some(start);
    let end = start + seconds;
    ensure!(end.is_finite(), "duration exceeds the virtual clock range");
    loop {
        let time = batch.clock.context("missing Renode telemetry clock")?;
        coverage.ended_at = Some(time);
        coverage.renode_dropped += batch.dropped;
        coverage.invalid_records += batch.invalid;
        for event in batch.events {
            observe(&mut coverage, event.time);
            serde_json::to_writer(&mut events, &event)?;
            events.write_all(b"\n")?;
        }
        for frame in batch.frames {
            observe(&mut radio_coverage, frame.seconds);
            pcap.write_all(&radio_pcap_record(&frame)?)?;
        }
        events.flush()?;
        pcap.flush()?;
        coverage.write(&event_path)?;
        coverage.write_retained(
            &pcap_path,
            radio_coverage.first_retained_at,
            radio_coverage.last_retained_at,
        )?;
        if end - time <= 0.000_000_001 {
            break;
        }
        batch = step_live(&mut session, (end - time).min(0.1))?;
        ensure!(
            batch.clock.is_some_and(|next| next > time),
            "Renode virtual clock did not advance"
        );
    }
    let summary = metrics(&read_events(&event_path)?);
    fs::write(
        output.join("metrics.json"),
        serde_json::to_vec_pretty(&summary)?,
    )?;
    println!("{}", output.display());
    Ok(())
}

fn observe(coverage: &mut Coverage, time: f64) {
    coverage.first_retained_at = Some(
        coverage
            .first_retained_at
            .map_or(time, |first| first.min(time)),
    );
    coverage.last_retained_at = Some(
        coverage
            .last_retained_at
            .map_or(time, |last| last.max(time)),
    );
}
