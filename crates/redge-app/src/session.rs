use super::{App, Source, Tab};
use eframe::egui;
use redge_core::{Event, Kind};
use redge_renode::telemetry::{live_commands, Coverage, TelemetryBatch};
use redge_renode::{Message, Request};
use std::time::{Duration, Instant};

impl App {
    pub(super) fn send(&mut self, r: Request) -> bool {
        match self.worker.tx.try_send(r) {
            Ok(()) => true,
            Err(e) => {
                self.fail(e);
                false
            }
        }
    }
    pub(super) fn command(&mut self, tag: &str, c: Vec<String>) {
        if self.busy || !self.connected {
            return;
        }
        for command in &c {
            if !command.starts_with("python ") {
                self.log(format!("> {command}"));
            }
        }
        if self.send(Request::Batch {
            tag: tag.into(),
            commands: c,
        }) {
            self.busy = true;
            self.status = format!("Pending: {tag}");
        }
    }
    pub(super) fn start_live(&mut self, step: Option<f64>) {
        if self.live {
            self.playing = step.is_none();
            self.next_step = step;
            self.next_tick = Instant::now();
            return;
        }
        if self.connected {
            if self.loaded {
                let command = match step {
                    Some(seconds) => format!("emulation RunFor \"{seconds:.6}\""),
                    None => "start".into(),
                };
                self.command("run", vec![command]);
            }
            return;
        }
        if let Err(error) = self.project.validate() {
            self.fail(error);
            return;
        }
        if self.send(Request::Launch {
            exe: self.exe.clone(),
            port: 0,
        }) {
            self.clear_live();
            self.auto_load = true;
            self.playing = step.is_none();
            self.next_step = step;
            self.running = false;
            self.busy = true;
            self.status = self.text("Preparing Renode for this project…").into();
        }
    }

    pub(super) fn clear_live(&mut self) {
        self.events.clear();
        self.capture.clear();
        self.capture_is_live = false;
        self.uart.clear();
        self.uart_buffer.clear();
        self.pulses.clear();
        self.virtual_time = 0.;
        self.coverage = Coverage::default();
        self.source = Source::None;
    }

    fn load_live(&mut self) {
        match live_commands(&self.project) {
            Ok(commands) => self.command("live-load", commands),
            Err(error) => self.fail(error),
        }
    }

    fn consume_live(&mut self, response: &str) -> bool {
        let batch = TelemetryBatch::parse(response);
        self.coverage.renode_dropped += batch.dropped;
        self.coverage.invalid_records += batch.invalid;
        if let Some(time) = batch.clock {
            self.virtual_time = time;
            self.coverage.started_at.get_or_insert(time);
            self.coverage.ended_at = Some(time);
        }
        for event in &batch.events {
            if event.kind == Kind::Uart {
                self.uart.push_back(format!(
                    "[{:.3}s] {}  {}",
                    event.time, event.node, event.text
                ));
            }
            if matches!(event.kind, Kind::Tx | Kind::Rx) {
                self.pulses
                    .push_back((Instant::now(), event.node.clone(), event.peer.clone()));
            }
        }
        self.events.extend(batch.events);
        self.capture_is_live |= !batch.frames.is_empty();
        self.capture.extend(batch.frames);
        self.events.sort_by(|a, b| a.time.total_cmp(&b.time));
        let evicted_events = self.events.len().saturating_sub(20_000);
        let evicted_frames = self.capture.len().saturating_sub(5_000);
        self.coverage.evicted_events += evicted_events as u64;
        self.coverage.evicted_frames += evicted_frames as u64;
        self.events.drain(..evicted_events);
        self.capture.drain(..evicted_frames);
        self.uart.drain(..self.uart.len().saturating_sub(4_000));
        self.pulses.drain(..self.pulses.len().saturating_sub(200));
        batch.clock.is_some()
    }

    pub(super) fn show_coverage(
        &self,
        ui: &mut egui::Ui,
        first: Option<f64>,
        last: Option<f64>,
        evicted: u64,
    ) {
        let c = &self.coverage;
        if let (Some(first), Some(last)) = (first, last) {
            ui.weak(format!(
                "{} {first:.3}–{last:.3} s",
                self.text("Retained interval")
            ));
        }
        ui.weak(format!(
            "{} {} · {} {} · {} {}",
            self.text("Renode dropped"),
            c.renode_dropped,
            self.text("Invalid records"),
            c.invalid_records,
            self.text("Removed from history"),
            evicted
        ));
    }

    pub(super) fn poll(&mut self) {
        while let Ok(msg) = self.worker.rx.try_recv() {
            match msg {
                Message::Connected => {
                    self.connected = true;
                    self.loaded = false;
                    self.busy = false;
                    self.running = false;
                    if self.auto_load {
                        self.auto_load = false;
                        self.load_live();
                        continue;
                    }
                    self.tab = Tab::Monitor;
                    self.status = self
                        .text("Renode connected. Load the project into an empty session to begin.")
                        .into();
                }
                Message::Disconnected => {
                    self.connected = false;
                    self.live = false;
                    self.playing = false;
                    self.tick_pending = false;
                    self.next_step = None;
                    self.loaded = false;
                    self.busy = false;
                    if !self.status.contains("session closed") {
                        self.status = self.text("Disconnected; live state unknown").into();
                    }
                }
                Message::Log(s) => self.log(s),
                Message::Done { tag, responses } => {
                    if tag == "live-step" {
                        self.tick_pending = false;
                        if !self.live || self.source != Source::Live {
                            continue;
                        }
                    } else {
                        self.busy = false;
                    }
                    if matches!(tag.as_str(), "live-load" | "live-step") {
                        let dropped_before = self.coverage.renode_dropped;
                        let clock_seen = responses.last().is_some_and(|r| self.consume_live(r));
                        if !clock_seen {
                            self.playing = false;
                            self.next_step = None;
                            self.fail("Renode did not return live telemetry. Reset the simulation and retry.");
                            continue;
                        }
                        if tag == "live-load" {
                            self.live = true;
                            self.loaded = true;
                            self.source = Source::Live;
                            self.pcap_path = "redge-live.pcap".into();
                            self.event_path = "redge-live.jsonl".into();
                            self.tab = Tab::Radio;
                            self.next_tick = Instant::now();
                        }
                        if tag == "live-load" {
                            self.status =
                                if self.project.nodes.iter().all(|n| n.firmware.is_empty()) {
                                    "No firmware configured. Load an ELF or open the live demo."
                                        .into()
                                } else {
                                    "Receiving live telemetry from Renode".into()
                                };
                        }
                        if self.coverage.renode_dropped != dropped_before {
                            self.status = format!(
                                "Renode · {} dropped telemetry records",
                                self.coverage.renode_dropped
                            );
                        }
                        continue;
                    }
                    for response in responses {
                        self.log(response);
                    }
                    if tag == "load" {
                        self.loaded = true;
                    }
                    if tag == "reset" {
                        self.loaded = false;
                    }
                    self.status = format!("Monitor returned: {tag} (inspect output)");
                }
                Message::Error { tag, error } => {
                    if tag != "uart" {
                        self.auto_load = false;
                        self.playing = false;
                        self.next_step = None;
                        self.tick_pending = false;
                        self.busy = false;
                        self.loaded = false;
                    }
                    if matches!(tag.as_str(), "launch" | "attach") {
                        self.tab = Tab::Monitor;
                    }
                    self.fail(format!("{tag}: {error}"));
                }
                Message::Uart(s) => {
                    self.ingest_uart(&s);
                    self.uart.push_back(s);
                    while self.uart.len() > 4000 {
                        self.uart.pop_front();
                    }
                }
            }
        }
        if self.running && !self.connected && self.last_tick.elapsed() >= Duration::from_millis(250)
        {
            self.last_tick = Instant::now();
            self.events.extend(self.demo.step(&self.project));
        }
        self.pulses
            .retain(|(time, _, _)| time.elapsed() < Duration::from_millis(720));
        if self.live && !self.busy && !self.tick_pending {
            let step = self.next_step.take().or_else(|| {
                (self.playing && Instant::now() >= self.next_tick).then_some(0.12 * self.speed)
            });
            if let Some(seconds) = step {
                let slice = seconds.min(0.8);
                if !self.playing && seconds > slice {
                    self.next_step = Some(seconds - slice);
                }
                self.next_tick = Instant::now() + Duration::from_millis(120);
                // The worker serializes the tick and any user commands behind it.
                self.tick_pending = self.send(Request::Batch {
                    tag: "live-step".into(),
                    commands: vec![
                        format!("emulation RunFor \"{slice:.6}\""),
                        "redge_drain".into(),
                    ],
                });
                if !self.tick_pending {
                    self.playing = false;
                    self.next_step = None;
                }
            }
        }
    }
    fn ingest_uart(&mut self, chunk: &str) {
        self.uart_buffer.push_str(chunk);
        if self.uart_buffer.len() > 1_000_000 {
            self.uart_buffer.clear();
            self.fail("UART line buffer limit exceeded");
            return;
        }
        while let Some(i) = self.uart_buffer.find('\n') {
            let line: String = self.uart_buffer.drain(..=i).collect();
            if let Some(json) = line.trim().strip_prefix("REDGE_EVENT ") {
                match serde_json::from_str::<Event>(json) {
                    Ok(event) if event.validate().is_ok() => {
                        if !matches!(self.source, Source::Firmware | Source::Live) {
                            self.events.clear();
                            self.source = Source::Firmware;
                            self.running = false;
                        }
                        self.events.push(event);
                        self.events.sort_by(|a, b| a.time.total_cmp(&b.time));
                    }
                    _ => self.log("Invalid REDGE_EVENT line; ignored".into()),
                }
            }
        }
    }
}
