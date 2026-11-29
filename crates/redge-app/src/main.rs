#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use eframe::egui::{
    self, Align2, Color32 as C, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2,
};
use redge_core::{
    metrics, parents, position_command, read_events, read_pcap, select_command, write_events, Demo,
    Event, Frame, Kind, Medium, Node, Project,
};
use redge_renode::telemetry::Coverage;
use redge_renode::{Request, Worker};
mod locale;
mod pages;
mod session;
mod workspace;
use locale::tr;
use pages::{NodeImport, Page};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use workspace::{Preferences, Theme};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Devices,
    Inspector,
    Output,
}
impl Panel {
    fn title(self) -> &'static str {
        match self {
            Self::Devices => "Devices",
            Self::Inspector => "Inspector",
            Self::Output => "Output",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Monitor,
    Radio,
    Timeline,
    Uart,
    Metrics,
    Capture,
}
impl Tab {
    fn title(self) -> &'static str {
        match self {
            Self::Monitor => "Monitor",
            Self::Radio => "Radio messages",
            Self::Timeline => "Timeline",
            Self::Uart => "UART",
            Self::Metrics => "Metrics",
            Self::Capture => "PCAP",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    None,
    Synthetic,
    Imported,
    Firmware,
    Live,
}
impl Source {
    fn title(self) -> &'static str {
        match self {
            Self::None => "No event data",
            Self::Synthetic => "SYNTHETIC PREVIEW",
            Self::Imported => "IMPORTED EVENTS (user supplied)",
            Self::Firmware => "FIRMWARE-REPORTED EVENTS",
            Self::Live => "Renode live",
        }
    }
}
struct App {
    project: Project,
    selected: Option<usize>,
    worker: Worker,
    connected: bool,
    loaded: bool,
    busy: bool,
    status: String,
    prefs: Preferences,
    page: Page,
    new_name: String,
    new_demo: bool,
    import: NodeImport,
    dark: bool,
    detached: [bool; 3],
    tab: Tab,
    zoom: f32,
    pan: Vec2,
    fit_requested: bool,
    dragged: Option<usize>,
    show_links: bool,
    show_range: bool,
    show_rpl: bool,
    exe: String,
    port: u16,
    path: String,
    resc: String,
    event_path: String,
    pcap_path: String,
    uart_port: u16,
    logs: VecDeque<String>,
    uart: VecDeque<String>,
    monitor_input: String,
    uart_input: String,
    uart_buffer: String,
    filter: String,
    auto_load: bool,
    live: bool,
    playing: bool,
    tick_pending: bool,
    next_step: Option<f64>,
    speed: f64,
    virtual_time: f64,
    next_tick: Instant,
    coverage: Coverage,
    pulses: VecDeque<(Instant, String, Option<String>)>,
    events: Vec<Event>,
    capture: Vec<Frame>,
    capture_is_live: bool,
    source: Source,
    demo: Demo,
    running: bool,
    last_tick: Instant,
    step_seconds: f64,
}
fn rgb(r: u8, g: u8, b: u8) -> C {
    C::from_rgb(r, g, b)
}
const PANEL_MARGIN: egui::Margin = egui::Margin::same(12);
const FIELD_MARGIN: egui::Margin = egui::Margin::symmetric(8, 4);

fn set_theme(ctx: &egui::Context, dark: bool, prefs: &Preferences) {
    let mut s = (*ctx.style()).clone();
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let (bg, panel, hover, border, fg, accent) = if dark {
        (
            rgb(31, 31, 31),
            rgb(37, 37, 38),
            rgb(48, 48, 50),
            rgb(62, 62, 66),
            rgb(212, 212, 212),
            rgb(0, 120, 212),
        )
    } else {
        (
            rgb(255, 255, 255),
            rgb(248, 248, 248),
            rgb(233, 238, 243),
            rgb(206, 206, 206),
            rgb(36, 36, 36),
            rgb(0, 95, 184),
        )
    };
    v.panel_fill = panel;
    v.window_fill = panel;
    v.extreme_bg_color = bg;
    v.faint_bg_color = hover;
    v.override_text_color = None;
    v.window_stroke = Stroke::new(1_f32, border);
    v.window_corner_radius = CornerRadius::same(6);
    v.menu_corner_radius = CornerRadius::same(6);
    v.selection.bg_fill = accent;
    v.selection.stroke = Stroke::new(1_f32, C::WHITE);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(6);
        w.bg_stroke = Stroke::new(1_f32, border);
        w.fg_stroke = Stroke::new(1_f32, fg);
    }
    v.widgets.inactive.bg_fill = border;
    v.widgets.inactive.weak_bg_fill = bg;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1_f32, fg);
    v.widgets.hovered.bg_fill = hover;
    v.widgets.hovered.weak_bg_fill = hover;
    v.widgets.active.bg_fill = accent;
    v.widgets.active.weak_bg_fill = accent;
    v.widgets.active.fg_stroke = Stroke::new(1_f32, C::WHITE);
    s.visuals = v;
    s.spacing.item_spacing = Vec2::new(8., 6.);
    s.spacing.button_padding = Vec2::new(10., 4.);
    s.spacing.interact_size.y = (prefs.size + 12.).max(28.);
    s.spacing.window_margin = PANEL_MARGIN;
    s.spacing.menu_margin = egui::Margin::same(8);
    s.spacing.slider_width = 110.;
    let family = prefs.font.family();
    for (style, size) in [
        (egui::TextStyle::Heading, prefs.size + 5.),
        (egui::TextStyle::Body, prefs.size),
        (egui::TextStyle::Button, prefs.size),
        (egui::TextStyle::Small, prefs.size - 2.),
    ] {
        s.text_styles
            .insert(style, FontId::new(size, family.clone()));
    }
    s.text_styles
        .insert(egui::TextStyle::Monospace, FontId::monospace(prefs.size));
    ctx.set_theme(if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    ctx.set_style(s);
    let chrome = match prefs.theme {
        Theme::Dark => egui::SystemTheme::Dark,
        Theme::Light => egui::SystemTheme::Light,
        Theme::System => egui::SystemTheme::SystemDefault,
    };
    ctx.send_viewport_cmd_to(
        egui::ViewportId::ROOT,
        egui::ViewportCommand::SetTheme(chrome),
    );
    ctx.send_viewport_cmd_to(
        egui::ViewportId::ROOT,
        egui::ViewportCommand::Icon(Some(native_icon(dark))),
    );
}
fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .strong()
            .color(ui.visuals().text_color()),
    );
}

fn native_icon(dark: bool) -> std::sync::Arc<egui::IconData> {
    const DARK: &[u8] = include_bytes!("../../../assets/redge-icon-dark.png");
    const LIGHT: &[u8] = include_bytes!("../../../assets/redge-icon-light.png");
    std::sync::Arc::new(
        eframe::icon_data::from_png_bytes(if dark { DARK } else { LIGHT })
            .expect("checked-in Redge icon is a valid PNG"),
    )
}

fn theme_is_dark(ctx: &egui::Context, theme: Theme) -> bool {
    match theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => ctx.system_theme() != Some(egui::Theme::Light),
    }
}
impl App {
    fn new(ctx: &egui::Context) -> Self {
        let prefs = Preferences::load();
        let dark = theme_is_dark(ctx, prefs.theme);
        workspace::install_fonts(ctx);
        set_theme(ctx, dark, &prefs);
        let project = if std::path::Path::new("examples/live-mesh.redge").is_file() {
            Project::load("examples/live-mesh.redge").unwrap_or_else(|_| Project::demo())
        } else {
            Project::demo()
        };
        let path = if project.nodes.iter().any(|node| !node.firmware.is_empty()) {
            "examples/live-mesh.redge"
        } else {
            "examples/mesh.redge"
        };
        let seed = project.seed;
        let status = tr(
            prefs.portuguese,
            "Start simulation to load this project into Renode",
        )
        .into();
        Self {
            prefs,
            page: Page::Simulation,
            new_name: String::new(),
            new_demo: false,
            import: NodeImport::default(),
            auto_load: false,
            live: false,
            playing: false,
            tick_pending: false,
            next_step: None,
            speed: 1.,
            virtual_time: 0.,
            next_tick: Instant::now(),
            coverage: Coverage::default(),
            pulses: VecDeque::new(),
            project,
            selected: Some(0),
            worker: Worker::new(),
            connected: false,
            loaded: false,
            busy: false,
            status,
            dark,
            detached: [false; 3],
            tab: Tab::Monitor,
            zoom: 1.,
            pan: Vec2::ZERO,
            fit_requested: true,
            dragged: None,
            show_links: true,
            show_range: false,
            show_rpl: true,
            exe: redge_renode::default_executable(),
            port: 1234,
            path: path.into(),
            resc: "mesh.resc".into(),
            event_path: "examples/events.jsonl".into(),
            pcap_path: "examples/sample.pcap".into(),
            uart_port: 12345,
            logs: VecDeque::new(),
            uart: VecDeque::new(),
            monitor_input: String::new(),
            uart_input: String::new(),
            uart_buffer: String::new(),
            filter: String::new(),
            events: vec![],
            capture: vec![],
            capture_is_live: false,
            source: Source::None,
            demo: Demo::new(seed),
            running: false,
            last_tick: Instant::now(),
            step_seconds: 0.1,
        }
    }
    fn text(&self, message: &'static str) -> &'static str {
        tr(self.prefs.portuguese, message)
    }

    fn theme_is_dark(&self, ctx: &egui::Context) -> bool {
        theme_is_dark(ctx, self.prefs.theme)
    }

    fn log(&mut self, s: String) {
        self.logs.push_back(s);
        while self.logs.len() > 4000 {
            self.logs.pop_front();
        }
    }
    fn fail(&mut self, s: impl ToString) {
        self.status = s.to_string();
        self.log(self.status.clone());
    }
    fn reset_demo(&mut self) {
        self.events.clear();
        self.demo = Demo::new(self.project.seed);
        self.source = Source::Synthetic;
        self.running = false;
    }
    fn fit(&mut self) {
        self.fit_requested = true;
    }
    fn edit_allowed(&self) -> bool {
        !self.connected && !self.running && !self.busy
    }
    fn move_allowed(&self) -> bool {
        !self.busy && (!self.connected || self.loaded)
    }
    fn commit_move(&mut self, index: usize) {
        if self.connected && self.loaded && self.project.nodes[index].enabled {
            let n = &self.project.nodes[index];
            let cmds = vec![select_command(n), position_command(n)];
            self.command("position", cmds);
        }
    }
    fn add_node(&mut self, clone: bool) {
        let name = self.project.unique_name();
        let n = if clone {
            if let Some(i) = self.selected {
                let mut n = self.project.nodes[i].clone();
                n.name = name;
                n.position[0] += 8.;
                n.position[1] += 8.;
                n
            } else {
                Node::new(name, [50., 50., 0.])
            }
        } else {
            Node::new(name, [50., 50., 0.])
        };
        self.project.nodes.push(n);
        self.selected = Some(self.project.nodes.len() - 1);
    }
    fn header(&mut self, ctx: &egui::Context) {
        let pt = self.prefs.portuguese;
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::side_top_panel(&ctx.style())
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for page in Page::ALL {
                        ui.selectable_value(&mut self.page, page, tr(pt, page.title()));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let state = if self.live {
                            if self.playing {
                                "Running"
                            } else {
                                "Paused"
                            }
                        } else if self.busy {
                            "Working…"
                        } else if self.connected {
                            "Connected"
                        } else {
                            "Offline"
                        };
                        let color = if self.connected {
                            if self.dark {
                                rgb(115, 223, 184)
                            } else {
                                rgb(23, 104, 80)
                            }
                        } else {
                            ui.visuals().weak_text_color()
                        };
                        ui.colored_label(color, egui::RichText::new(tr(pt, state)).strong());
                    });
                });
                if self.page != Page::Simulation {
                    return;
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    let ready = !self.busy && (!self.connected || self.loaded);
                    if ui
                        .add_enabled(
                            ready && !self.playing,
                            egui::Button::new(
                                egui::RichText::new(tr(pt, "Start simulation")).color(C::WHITE),
                            )
                            .fill(ui.visuals().selection.bg_fill),
                        )
                        .clicked()
                    {
                        self.start_live(None);
                    }
                    if ui
                        .add_enabled(
                            self.playing
                                || self.next_step.is_some()
                                || (self.connected && !self.live && !self.busy),
                            egui::Button::new(tr(pt, "Pause")),
                        )
                        .clicked()
                    {
                        self.playing = false;
                        self.next_step = None;
                        if !self.live {
                            self.command("pause", vec!["pause".into()]);
                        }
                    }
                    if ui
                        .add_enabled(
                            !self.busy && self.connected,
                            egui::Button::new(tr(pt, "Reset simulation")),
                        )
                        .on_hover_text(tr(pt, "End this session and make the project editable"))
                        .clicked()
                    {
                        self.playing = false;
                        self.next_step = None;
                        self.clear_live();
                        self.busy = self.send(Request::Disconnect);
                    }
                    egui::ComboBox::from_id_salt("simulation-speed")
                        .selected_text(format!("{}×", self.speed))
                        .show_ui(ui, |ui| {
                            for speed in [0.25, 0.5, 1., 2., 4.] {
                                ui.selectable_value(&mut self.speed, speed, format!("{speed}×"));
                            }
                        })
                        .response
                        .on_hover_text(tr(
                            pt,
                            "Target virtual speed. Actual speed depends on host capacity.",
                        ));
                    ui.add(
                        egui::DragValue::new(&mut self.step_seconds)
                            .range(0.001..=10.)
                            .speed(0.01)
                            .suffix(" s"),
                    );
                    if ui
                        .add_enabled(ready && !self.playing, egui::Button::new(tr(pt, "Step")))
                        .clicked()
                    {
                        self.start_live(Some(self.step_seconds));
                    }
                    if self.source == Source::Live {
                        ui.add_sized(
                            [118., ui.spacing().interact_size.y],
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "{:.3} {} ",
                                    self.virtual_time,
                                    tr(pt, "virtual s")
                                ))
                                .monospace(),
                            )
                            .truncate(),
                        );
                    }
                    ui.separator();
                    if ui
                        .add_enabled(
                            !self.connected && !self.busy,
                            egui::Button::new(tr(
                                pt,
                                if self.running {
                                    "Pause preview"
                                } else {
                                    "▶ Preview"
                                },
                            )),
                        )
                        .clicked()
                    {
                        if self.source != Source::Synthetic {
                            self.reset_demo();
                        }
                        self.running = !self.running;
                        self.last_tick = Instant::now();
                    }
                    if ui
                        .add_enabled(
                            !self.connected && !self.busy,
                            egui::Button::new(tr(pt, "Step preview")),
                        )
                        .clicked()
                    {
                        if self.source != Source::Synthetic {
                            self.reset_demo();
                        }
                        self.events.extend(self.demo.step(&self.project));
                    }
                    if ui
                        .add_enabled(!self.connected, egui::Button::new(tr(pt, "Reset preview")))
                        .clicked()
                    {
                        self.reset_demo();
                    }
                    ui.separator();
                    ui.label(tr(pt, self.source.title()));
                    if self.source == Source::Synthetic {
                        ui.label(format!("t ≈ {:.2} s", self.demo.time));
                    }
                    ui.separator();
                    ui.menu_button(tr(pt, "Panels"), |ui| {
                        for (index, panel) in [Panel::Devices, Panel::Inspector, Panel::Output]
                            .into_iter()
                            .enumerate()
                        {
                            ui.checkbox(&mut self.detached[index], tr(pt, panel.title()))
                                .on_hover_text(tr(pt, "Detach this panel into its own window"));
                        }
                    });
                });
            });
    }
    fn connection_controls(&mut self, ui: &mut egui::Ui, pt: bool) {
        section_label(ui, tr(pt, "Renode connection"));
        ui.horizontal_wrapped(|ui| {
                let bundled = redge_renode::bundled_executable()
                    .is_some_and(|path| path.as_os_str() == std::ffi::OsStr::new(&self.exe));
                ui.label(tr(pt, if bundled { "Included Renode" } else { "Renode" }));
                ui.add(egui::TextEdit::singleline(&mut self.exe).desired_width(290.)
                    .hint_text(tr(pt, "Path to renode.exe")))
                    .on_hover_text(tr(pt, "Enter the Renode executable path, or leave blank for automatic detection."));
                ui.label(tr(pt, "Port"));
                ui.add(egui::DragValue::new(&mut self.port).range(1025..=65535));
                let ready=!self.connected&&!self.busy;
                if ui.add_enabled(ready,egui::Button::new(egui::RichText::new(tr(pt, if bundled { "Launch included Renode" } else { "Launch Renode" })).color(C::WHITE)).fill(ui.visuals().selection.bg_fill).stroke(Stroke::NONE)).clicked(){
                    self.running=false;
                    if self.send(Request::Launch{
                        exe:self.exe.clone(),port:self.port
                    }
                    ){
                        self.busy=true;
                        self.status=self.text("Launching Renode…").into();
                    }
                }
                if ui.add_enabled(ready,egui::Button::new(tr(pt, "Connect to running Renode"))).clicked(){
                    self.running=false;
                    if self.send(Request::Attach(self.port)){
                        self.busy=true;
                        self.status=self.text("Attaching…").into();
                    }
                }
                if ui.add_enabled(self.connected&&!self.busy,egui::Button::new(tr(pt, "Disconnect"))).clicked(){
                    if self.send(Request::Disconnect){
                        self.busy=true;
                    }
                }
                ui.separator();
                if ui.add_enabled(self.connected&&!self.loaded&&!self.busy,egui::Button::new(tr(pt, "Load project"))).on_hover_text(tr(pt, "Only use on an empty instance. Never clears automatically.")).clicked(){
                    match self.project.commands(){
                        Ok(c)=>{
                            self.running=false;
                            if self.source==Source::Synthetic{
                                self.events.clear();
                                self.source=Source::None;
                            }
                            self.command("load",c)
                        }
                        ,Err(e)=>self.fail(e)
                    }
                }
                if ui.add_enabled(self.connected&&!self.busy,egui::Button::new(tr(pt, "List machines"))).clicked(){
                    self.command("list",vec!["mach".into()]);
                }
                if ui.add_enabled(self.connected&&!self.busy,egui::Button::new(tr(pt, "Use existing layout"))).on_hover_text(tr(pt, "Trust manually verified names/radios/positions in attached session; no automatic discovery")).clicked(){
                    self.loaded=true;
                    self.status=self.text("Layout manually adopted; not verified by backend").into();
                }
            }
        );
    }

    fn medium_controls(&mut self, ui: &mut egui::Ui, pt: bool) {
        ui.weak(tr(pt, "Radio medium · IEEE 802.15.4"));
        ui.add_enabled_ui(self.edit_allowed() && !self.busy, |ui| {
            egui::ComboBox::from_id_salt("medium")
                .selected_text(tr(
                    pt,
                    match self.project.medium {
                        Medium::All => "All",
                        Medium::Range => "Range",
                        Medium::RangeLoss => "Range + loss",
                    },
                ))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.project.medium, Medium::All, tr(pt, "All"));
                    ui.selectable_value(&mut self.project.medium, Medium::Range, tr(pt, "Range"));
                    ui.selectable_value(
                        &mut self.project.medium,
                        Medium::RangeLoss,
                        tr(pt, "Range + loss"),
                    );
                });
            ui.add(
                egui::DragValue::new(&mut self.project.range)
                    .range(0.1..=100000.)
                    .prefix(tr(pt, "Range ")),
            );
            ui.add(egui::DragValue::new(&mut self.project.seed).prefix(tr(pt, "Seed ")));
            if self.project.medium == Medium::RangeLoss {
                ui.weak(tr(pt, "Transmission probability"));
                ui.add(egui::Slider::new(&mut self.project.tx_ratio, 0.0..=1.));
                ui.weak(tr(pt, "Reception probability"));
                ui.add(egui::Slider::new(&mut self.project.rx_ratio, 0.0..=1.));
            }
        });
        ui.separator();
    }

    fn devices(&mut self, ui: &mut egui::Ui) {
        let pt = self.prefs.portuguese;
        ui.heading(&self.project.name);
        ui.add_space(4.);
        ui.weak(format!(
            "{} ({})",
            tr(pt, "Devices"),
            self.project.nodes.len()
        ));
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.edit_allowed(), egui::Button::new(tr(pt, "Add nodes")))
                .clicked()
            {
                self.page = Page::Nodes;
            }
            if ui
                .add_enabled(
                    self.edit_allowed() && self.selected.is_some(),
                    egui::Button::new(tr(pt, "Clone")),
                )
                .clicked()
            {
                self.add_node(true);
            }
            if ui
                .add_enabled(
                    self.edit_allowed() && self.selected.is_some(),
                    egui::Button::new(tr(pt, "Delete")),
                )
                .clicked()
            {
                if let Some(i) = self.selected.take() {
                    self.project.nodes.remove(i);
                }
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("devices")
            .show(ui, |ui| {
                for (i, n) in self.project.nodes.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(9.), Sense::hover());
                        let color = if n.enabled {
                            rgb(83, 185, 130)
                        } else {
                            C::GRAY
                        };
                        ui.painter().circle_filled(dot.center(), 3.5, color);
                        if ui
                            .selectable_label(self.selected == Some(i), &n.name)
                            .clicked()
                        {
                            self.selected = Some(i);
                        }
                    });
                }
            });
    }
    fn inspector(&mut self, ui: &mut egui::Ui) {
        let pt = self.prefs.portuguese;
        ui.heading(tr(pt, "Inspector"));
        egui::ScrollArea::vertical()
            .id_salt("inspector")
            .show(ui, |ui| {
                let edit = self.edit_allowed();
                let Some(i) = self.selected.filter(|i| *i < self.project.nodes.len()) else {
                    ui.weak(tr(pt, "Select a device on the map or in the device list."));
                    return;
                };
                let movable = self.move_allowed();
                let mut move_now = false;
                let mut toggle = false;
                let mut attach_uart = false;
                {
                    let n = &mut self.project.nodes[i];
                    ui.heading(&n.name);
                    ui.add_enabled_ui(edit, |ui| {
                        for (label, value) in [
                            ("Machine name", &mut n.name),
                            ("Platform (.repl)", &mut n.platform),
                            ("Firmware (.elf)", &mut n.firmware),
                            ("Radio peripheral", &mut n.radio),
                            ("UART peripheral", &mut n.uart),
                        ] {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.;
                                ui.label(tr(pt, label));
                                ui.add(egui::TextEdit::singleline(value).margin(FIELD_MARGIN));
                            });
                        }
                    });
                    ui.label(tr(pt, "Position (coordinate units)"));
                    ui.add_enabled_ui(movable, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (label, x) in
                                ["X ", "Y ", "Z "].into_iter().zip(n.position.iter_mut())
                            {
                                let r = ui.add(
                                    egui::DragValue::new(x)
                                        .range(-1e6..=1e6)
                                        .speed(0.5)
                                        .prefix(label),
                                );
                                if r.drag_stopped() || r.lost_focus() {
                                    move_now = true;
                                }
                            }
                        });
                    });
                    ui.label(tr(
                        pt,
                        if n.enabled {
                            "Radio attached (desired)"
                        } else {
                            "Radio detached (desired)"
                        },
                    ));
                    if ui
                        .add_enabled(
                            !self.busy && (!self.connected || self.loaded),
                            egui::Button::new(tr(
                                pt,
                                if n.enabled {
                                    "Disconnect radio / inject fault"
                                } else {
                                    "Reconnect radio"
                                },
                            )),
                        )
                        .clicked()
                    {
                        toggle = true;
                    }
                    ui.separator();
                    ui.label(tr(pt, "UART socket port (local)"));
                    ui.add(egui::DragValue::new(&mut self.uart_port).range(1025..=65535));
                    if ui
                        .add_enabled(
                            self.loaded && !self.busy,
                            egui::Button::new(tr(pt, "Create UART socket")),
                        )
                        .clicked()
                    {
                        attach_uart = true;
                    }
                }
                if move_now {
                    self.commit_move(i);
                }
                if toggle {
                    let n = &mut self.project.nodes[i];
                    n.enabled = !n.enabled;
                    if self.connected {
                        let mut c = vec![
                            select_command(n),
                            format!(
                                "connector {} {} wireless",
                                if n.enabled { "Connect" } else { "Disconnect" },
                                n.radio
                            ),
                        ];
                        if n.enabled {
                            c.push(position_command(n));
                        }
                        self.command("radio fault", c);
                    }
                }
                if attach_uart {
                    let n = &self.project.nodes[i];
                    let name = format!("redge_uart_{}", self.uart_port);
                    self.command(
                        "uart socket",
                        vec![
                            select_command(n),
                            format!(
                                "emulation CreateServerSocketTerminal {} \"{}\" false",
                                self.uart_port, name
                            ),
                            format!("connector Connect {} {}", n.uart, name),
                        ],
                    );
                    self.tab = Tab::Uart;
                }
                let n = &self.project.nodes[i];
                ui.separator();
                ui.label(format!(
                    "{}: {}",
                    tr(pt, "TX events"),
                    self.events
                        .iter()
                        .filter(|e| e.node == n.name && e.kind == Kind::Tx)
                        .count()
                ));
                ui.label(format!(
                    "{}: {}",
                    tr(pt, "RX events"),
                    self.events
                        .iter()
                        .filter(|e| e.node == n.name && e.kind == Kind::Rx)
                        .count()
                ));
                if let Some(p) = parents(&self.events).get(&n.name) {
                    ui.label(format!("{}: {p}", tr(pt, "Reported parent")));
                }
            });
    }
    fn topology(&mut self, ui: &mut egui::Ui) {
        let pt = self.prefs.portuguese;
        ui.horizontal_wrapped(|ui| {
            ui.heading(tr(pt, "Network topology"));
            ui.separator();
            ui.checkbox(&mut self.show_links, tr(pt, "Links"));
            ui.checkbox(&mut self.show_range, tr(pt, "Range"));
            ui.checkbox(&mut self.show_rpl, tr(pt, "Reported RPL"));
            if ui.button(tr(pt, "Fit")).clicked() {
                self.fit();
            }
            ui.label(format!("{:.0}%", self.zoom * 100.));
        });
        ui.weak(tr(pt, if self.loaded{
            "Dragging a device updates its position in Renode when released."
        }
        else{
            "Dashed lines show possible links. Drag devices to position them or drag the background to pan."
        })
        );
        let available = ui.available_size();
        let size = Vec2::new(available.x.max(50.), available.y.max(50.));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let paint = ui.painter_at(rect);
        let bg = if self.dark {
            rgb(31, 31, 31)
        } else {
            rgb(255, 255, 255)
        };
        let grid = if self.dark {
            rgb(52, 52, 54)
        } else {
            rgb(223, 223, 225)
        };
        let label = if self.dark {
            rgb(220, 220, 220)
        } else {
            rgb(40, 40, 40)
        };
        paint.rect_filled(rect, CornerRadius::same(6), bg);
        let base = (rect.width().min(rect.height()) / 135.).max(0.1);
        if self.fit_requested {
            self.fit_requested = false;
            self.zoom = 1.;
            self.pan = Vec2::ZERO;
            if !self.project.nodes.is_empty() {
                let mut min = Vec2::splat(f32::INFINITY);
                let mut max = Vec2::splat(f32::NEG_INFINITY);
                for n in &self.project.nodes {
                    let v = Vec2::new(n.position[0] as f32, n.position[1] as f32);
                    min = Vec2::new(min.x.min(v.x), min.y.min(v.y));
                    max = Vec2::new(max.x.max(v.x), max.y.max(v.y));
                }
                let span = max - min;
                let center = (min + max) * 0.5;
                self.zoom = ((rect.width() - 80.).max(10.) / (span.x + 20.) / base)
                    .min((rect.height() - 80.).max(10.) / (span.y + 20.) / base)
                    .clamp(0.15, 12.);
                self.pan = (Vec2::splat(50.) - center) * (base * self.zoom);
            }
        }
        let scale = base * self.zoom;
        let origin = rect.center() - Vec2::splat(50. * scale) + self.pan;
        let to_screen = |p: [f64; 3]| origin + Vec2::new(p[0] as f32, p[1] as f32) * scale;
        let spacing = (10. * scale).max(12.);
        let mut x = rect.left() + (origin.x - rect.left()).rem_euclid(spacing);
        while x < rect.right() {
            let mut y = rect.top() + (origin.y - rect.top()).rem_euclid(spacing);
            while y < rect.bottom() {
                paint.circle_filled(Pos2::new(x, y), 0.8, grid);
                y += spacing;
            }
            x += spacing;
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                let old = self.zoom;
                self.zoom = (self.zoom * (scroll * 0.002).exp()).clamp(0.15, 12.);
                if let Some(pointer) = response.hover_pos() {
                    let ratio = self.zoom / old;
                    self.pan =
                        (self.pan + (rect.center() - pointer)) * ratio + (pointer - rect.center());
                }
            }
        }
        if response.drag_started() || response.clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                let p = if response.drag_started() {
                    p - response.drag_delta()
                } else {
                    p
                };
                let hit = self
                    .project
                    .nodes
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, n)| to_screen(n.position).distance(p) < 17.)
                    .map(|(i, _)| i);
                self.selected = hit;
                if response.drag_started() {
                    self.dragged = hit.filter(|_| self.move_allowed());
                }
            }
        }
        if response.dragged() {
            let delta = ui.input(|i| i.pointer.delta());
            if let Some(i) = self.dragged {
                let n = &mut self.project.nodes[i];
                n.position[0] = (n.position[0] + (delta.x / scale) as f64).clamp(-1e6, 1e6);
                n.position[1] = (n.position[1] + (delta.y / scale) as f64).clamp(-1e6, 1e6);
            } else {
                self.pan += delta;
            }
        }
        if response.drag_stopped() {
            if let Some(i) = self.dragged.take() {
                self.commit_move(i);
            }
        }
        if self.show_range && self.project.medium != Medium::All {
            if let Some(n) = self
                .selected
                .and_then(|i| self.project.nodes.get(i))
                .filter(|n| n.enabled)
            {
                let radius = (self.project.range as f32 * scale).min(50000.);
                let p = to_screen(n.position);
                paint.circle_filled(p, radius, C::from_rgba_unmultiplied(0, 120, 212, 18));
                paint.circle_stroke(p, radius, Stroke::new(1_f32, rgb(49, 113, 168)));
            }
        }
        if self.show_links {
            for (i, a) in self.project.nodes.iter().enumerate() {
                for b in self.project.nodes.iter().skip(i + 1) {
                    if self.project.in_range(a, b) {
                        dashed(
                            &paint,
                            to_screen(a.position),
                            to_screen(b.position),
                            Stroke::new(
                                1_f32,
                                if self.dark {
                                    rgb(58, 93, 123)
                                } else {
                                    rgb(120, 151, 181)
                                },
                            ),
                        );
                    }
                }
            }
        }
        if self.show_rpl {
            for (child, parent) in parents(&self.events) {
                if let (Some(a), Some(b)) = (
                    self.project.nodes.iter().find(|n| n.name == child),
                    self.project.nodes.iter().find(|n| n.name == parent),
                ) {
                    paint.arrow(
                        to_screen(a.position),
                        to_screen(b.position) - to_screen(a.position),
                        Stroke::new(2_f32, rgb(179, 132, 222)),
                    );
                }
            }
        }
        let current = if self.source == Source::Synthetic {
            self.demo.time + 0.004
        } else {
            self.events.last().map(|e| e.time).unwrap_or(0.)
        };
        for e in self
            .events
            .iter()
            .rev()
            .take(100)
            .filter(|e| e.kind == Kind::Tx && current - e.time <= 0.75)
        {
            if let (Some(a), Some(b)) = (
                self.project.nodes.iter().find(|n| n.name == e.node),
                e.peer
                    .as_ref()
                    .and_then(|p| self.project.nodes.iter().find(|n| &n.name == p)),
            ) {
                paint.arrow(
                    to_screen(a.position),
                    to_screen(b.position) - to_screen(a.position),
                    Stroke::new(2.5_f32, rgb(233, 152, 70)),
                );
            }
        }
        for (i, n) in self.project.nodes.iter().enumerate() {
            let p = to_screen(n.position);
            if !rect.expand(100.).contains(p) {
                continue;
            }
            let selected = self.selected == Some(i);
            let color = if !n.enabled {
                C::GRAY
            } else if i == 0 {
                rgb(233, 152, 70)
            } else {
                rgb(65, 187, 156)
            };
            let r = Rect::from_center_size(p, Vec2::splat(24.));
            paint.rect_filled(
                r,
                CornerRadius::same(6),
                if self.dark { rgb(37, 37, 38) } else { C::WHITE },
            );
            paint.rect_stroke(
                r,
                CornerRadius::same(6),
                Stroke::new(
                    if selected { 2_f32 } else { 1. },
                    if selected { rgb(0, 153, 245) } else { color },
                ),
                egui::StrokeKind::Inside,
            );
            paint.circle_filled(p, 4., color);
            paint.text(
                p + Vec2::new(0., 19.),
                Align2::CENTER_TOP,
                &n.name,
                FontId::new(self.prefs.size - 1., self.prefs.font.family()),
                label,
            );
        }
        for (seen, node, sender) in &self.pulses {
            let age = (seen.elapsed().as_secs_f32() / 0.72).clamp(0., 1.);
            let Some(receiver) = self.project.nodes.iter().find(|n| &n.name == node) else {
                continue;
            };
            let at = to_screen(receiver.position);
            if let Some(origin) = sender
                .as_ref()
                .and_then(|name| self.project.nodes.iter().find(|n| &n.name == name))
            {
                let from = to_screen(origin.position);
                let color = rgb(65, 187, 156).gamma_multiply(1. - age);
                paint.line_segment([from, at], Stroke::new(1.5_f32, color));
                paint.circle_filled(from.lerp(at, age), 4.0, color);
            } else {
                let color = rgb(233, 152, 70).gamma_multiply(1. - age);
                paint.circle_stroke(at, 14. + 23. * age, Stroke::new(2_f32, color));
            }
        }
        paint.text(
            rect.left_bottom() + Vec2::new(10., -10.),
            Align2::LEFT_BOTTOM,
            tr(
                pt,
                "-- possible link   • TX pulse   • radio delivery   → reported parent",
            ),
            FontId::monospace(10.),
            label,
        );
    }
    fn output(&mut self, ui: &mut egui::Ui) {
        let pt = self.prefs.portuguese;
        ui.horizontal_wrapped(|ui| {
            for tab in [
                Tab::Monitor,
                Tab::Radio,
                Tab::Timeline,
                Tab::Uart,
                Tab::Metrics,
                Tab::Capture,
            ] {
                let label = egui::RichText::new(tr(pt, tab.title())).strong();
                if ui
                    .add(egui::Button::new(label).selected(self.tab == tab))
                    .clicked()
                {
                    self.tab = tab;
                }
            }
        });
        ui.separator();
        match self.tab {
            Tab::Monitor => {
                ui.horizontal_wrapped(|ui| {
                    let command_width = (ui.available_width() * 0.55).clamp(140., 380.);
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.monitor_input)
                            .margin(FIELD_MARGIN)
                            .hint_text(tr(pt, "Renode Monitor command"))
                            .desired_width(command_width),
                    );
                    if ui
                        .add_enabled(
                            self.connected && !self.busy && !self.live,
                            egui::Button::new(tr(pt, "Send")),
                        )
                        .clicked()
                        || (r.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            && self.connected
                            && !self.busy
                            && !self.live)
                    {
                        let cmd = std::mem::take(&mut self.monitor_input);
                        if !cmd.trim().is_empty() {
                            self.loaded = false;
                            self.command("manual command (layout now unverified)", vec![cmd]);
                        }
                    }
                    if ui.button(tr(pt, "Clear view")).clicked() {
                        self.logs.clear();
                    }
                });
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for s in &self.logs {
                            ui.monospace(s);
                        }
                    });
            }
            Tab::Radio => {
                self.event_tools(ui);
                if self.events.is_empty() {
                    ui.weak(tr(pt, "Waiting for traffic. Start the live demo or configure firmware that transmits."));
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr(pt, "Filter node / peer / packet"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .margin(FIELD_MARGIN)
                            .desired_width(200.),
                    );
                });
                egui::ScrollArea::both()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        egui::Grid::new("radio-grid").striped(true).show(ui, |ui| {
                            for h in [
                                "Virtual s",
                                "Event",
                                "Node",
                                "Peer",
                                "Packet",
                                "Bytes",
                                "Note",
                            ] {
                                section_label(ui, tr(pt, h));
                            }
                            ui.end_row();
                            let filter = self.filter.to_lowercase();
                            for e in self.events.iter().rev().take(3000).rev().filter(|e| {
                                format!("{} {:?} {:?} {}", e.node, e.peer, e.packet, e.text)
                                    .to_lowercase()
                                    .contains(&filter)
                            }) {
                                ui.monospace(format!("{:.6}", e.time));
                                ui.label(format!("{:?}", e.kind));
                                ui.label(&e.node);
                                ui.label(e.peer.as_deref().unwrap_or("—"));
                                ui.label(e.packet.as_deref().unwrap_or("—"));
                                ui.label(e.bytes.to_string());
                                ui.label(&e.text);
                                ui.end_row();
                            }
                        });
                    });
            }
            Tab::Timeline => {
                self.event_tools(ui);
                let max_t = self
                    .events
                    .last()
                    .map(|e| e.time)
                    .unwrap_or(1.)
                    .max(self.virtual_time)
                    .max(1.);
                let min_t = (max_t - 20.).max(0.);
                let height = (self.project.nodes.len() as f32 * 23. + 30.).max(90.);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let (r, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width().max(250.), height),
                        Sense::hover(),
                    );
                    let p = ui.painter_at(r);
                    let left = r.left() + 125.;
                    let width = (r.right() - left - 10.).max(10.);
                    let text = ui.visuals().text_color();
                    for i in 0..=5 {
                        let x = left + width * i as f32 / 5.;
                        p.line_segment(
                            [Pos2::new(x, r.top() + 18.), Pos2::new(x, r.bottom())],
                            Stroke::new(0.5_f32, C::GRAY),
                        );
                        p.text(
                            Pos2::new(x, r.top()),
                            Align2::CENTER_TOP,
                            format!("{:.1}s", min_t + (max_t - min_t) * i as f64 / 5.),
                            FontId::monospace(10.),
                            text,
                        );
                    }
                    for (i, n) in self.project.nodes.iter().enumerate() {
                        let y = r.top() + 30. + i as f32 * 23.;
                        p.text(
                            Pos2::new(r.left() + 3., y),
                            Align2::LEFT_CENTER,
                            &n.name,
                            FontId::monospace(10.),
                            text,
                        );
                        p.line_segment(
                            [Pos2::new(left, y), Pos2::new(r.right() - 10., y)],
                            Stroke::new(0.5_f32, C::GRAY),
                        );
                        for e in self
                            .events
                            .iter()
                            .rev()
                            .take(20000)
                            .filter(|e| e.node == n.name && e.time >= min_t)
                        {
                            let x = left + ((e.time - min_t) / (max_t - min_t)) as f32 * width;
                            let c = match e.kind {
                                Kind::Tx => rgb(233, 152, 70),
                                Kind::Rx => rgb(65, 187, 156),
                                Kind::Parent => rgb(179, 132, 222),
                                _ => C::GRAY,
                            };
                            p.rect_filled(
                                Rect::from_center_size(Pos2::new(x, y), Vec2::new(4., 12.)),
                                CornerRadius::same(6),
                                c,
                            );
                        }
                    }
                });
            }
            Tab::Uart => {
                ui.weak(tr(pt, "Live UART output is grouped by device. Firmware can also emit REDGE_EVENT JSON lines."));
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr(pt, "Local port"));
                    ui.add(egui::DragValue::new(&mut self.uart_port).range(1025..=65535));
                    if ui.button(tr(pt, "Connect UART")).clicked() {
                        self.uart_buffer.clear();
                        self.send(Request::Uart {
                            port: self.uart_port,
                            input: None,
                        });
                    }
                    ui.text_edit_singleline(&mut self.uart_input);
                    if ui.button(tr(pt, "Send line")).clicked() {
                        let input = format!("{}\n", self.uart_input);
                        self.send(Request::Uart {
                            port: self.uart_port,
                            input: Some(input),
                        });
                        self.uart_input.clear();
                    }
                    if ui.button(tr(pt, "Clear view")).clicked() {
                        self.uart.clear();
                        self.uart_buffer.clear();
                    }
                });
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for s in &self.uart {
                            ui.monospace(s);
                        }
                    });
            }
            Tab::Metrics => {
                self.event_tools(ui);
                let m = metrics(&self.events);
                if self.source == Source::Live {
                    self.show_coverage(
                        ui,
                        self.events.first().map(|e| e.time),
                        self.events.last().map(|e| e.time),
                        self.coverage.evicted_events,
                    );
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                ui.label(tr(pt, "Metrics from correlated, uniquely identified unicast events only. Not inferred from links or raw PCAP."));
                egui::Grid::new("metrics").striped(true).show(ui, |ui| {
                    for (key, val) in [
                        ("TX / RX records", format!("{} / {}", m.tx, m.rx)),
                        ("Matched deliveries", m.matched.to_string()),
                        (
                            "Packet delivery ratio",
                            m.pdr
                                .map(|v| format!("{:.2}%", v * 100.))
                                .unwrap_or("N/A".into()),
                        ),
                        (
                            "Mean latency",
                            m.latency_ms
                                .map(|v| format!("{v:.3} ms"))
                                .unwrap_or("N/A".into()),
                        ),
                        (
                            "Observed-window goodput",
                            m.goodput_bps
                                .map(|v| format!("{v:.1} bit/s"))
                                .unwrap_or("N/A".into()),
                        ),
                        ("Observed window", format!("{:.3} s", m.window_seconds)),
                    ] {
                        ui.label(tr(pt, key));
                        ui.monospace(val);
                        ui.end_row();
                    }
                });
                });
            }
            Tab::Capture => {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.pcap_path)
                            .margin(FIELD_MARGIN)
                            .desired_width(175.),
                    );
                    if ui
                        .add_enabled(!self.live, egui::Button::new(tr(pt, "Import PCAP")))
                        .clicked()
                    {
                        match read_pcap(&self.pcap_path) {
                            Ok(frames) => {
                                self.capture = frames;
                                self.capture_is_live = false;
                                self.status = format!("Imported {} frames", self.capture.len());
                            }
                            Err(e) => self.fail(e),
                        }
                    }
                    if ui
                        .add_enabled(
                            self.capture_is_live && !self.capture.is_empty(),
                            egui::Button::new(tr(pt, "Export live PCAP")),
                        )
                        .clicked()
                    {
                        match redge_core::write_radio_pcap(&self.pcap_path, &self.capture).and_then(
                            |()| {
                                self.coverage.write_retained(
                                    &self.pcap_path,
                                    self.capture.first().map(|f| f.seconds),
                                    self.capture.last().map(|f| f.seconds),
                                )
                            },
                        ) {
                            Ok(()) => {
                                self.status = format!("Exported {} frames", self.capture.len())
                            }
                            Err(error) => self.fail(error),
                        }
                    }
                    if ui.button(tr(pt, "Open in Wireshark")).clicked() {
                        if let Err(e) = std::process::Command::new("wireshark")
                            .arg(&self.pcap_path)
                            .spawn()
                        {
                            self.fail(e);
                        }
                    }
                    if ui
                        .add_enabled(
                            self.connected && !self.busy,
                            egui::Button::new(tr(pt, "Renode / Wireshark")),
                        )
                        .clicked()
                    {
                        self.command(
                            "wireshark",
                            vec!["emulation LogToWireshark wireless".into()],
                        );
                    }
                });
                if self.capture_is_live {
                    self.show_coverage(
                        ui,
                        self.capture.first().map(|f| f.seconds),
                        self.capture.last().map(|f| f.seconds),
                        self.coverage.evicted_frames,
                    );
                }
                ui.weak(tr(
                    pt,
                    if self.capture_is_live {
                        "Live IEEE 802.15.4 frames · virtual timestamps"
                    } else {
                        "Imported PCAP · recorded timestamps"
                    },
                ));
                egui::ScrollArea::both().show(ui, |ui| {
                    egui::Grid::new("pcap-grid").striped(true).show(ui, |ui| {
                        for h in ["Time", "Captured / original", "Link type", "Hex"] {
                            section_label(ui, tr(pt, h));
                        }
                        ui.end_row();
                        for f in self.capture.iter().rev().take(500).rev() {
                            ui.monospace(format!("{:.6}", f.seconds));
                            ui.label(format!("{} / {}", f.captured, f.original));
                            ui.label(f.link_type.to_string());
                            ui.monospace(&f.hex);
                            ui.end_row();
                        }
                    });
                });
            }
        }
    }
    fn event_tools(&mut self, ui: &mut egui::Ui) {
        let pt = self.prefs.portuguese;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr(pt, self.source.title()));
            ui.add(
                egui::TextEdit::singleline(&mut self.event_path)
                    .margin(FIELD_MARGIN)
                    .desired_width(170.),
            );
            if ui
                .add_enabled(!self.live, egui::Button::new(tr(pt, "Import JSONL")))
                .clicked()
            {
                match read_events(&self.event_path) {
                    Ok(e) => {
                        self.running = false;
                        self.events = e;
                        self.source = Source::Imported;
                        self.status = self.text("Imported event trace").into();
                    }
                    Err(e) => self.fail(e),
                }
            }
            if ui.button(tr(pt, "Export JSONL")).clicked() {
                match write_events(&self.event_path, &self.events).and_then(|()| {
                    if self.source == Source::Live {
                        self.coverage.write_retained(
                            &self.event_path,
                            self.events.first().map(|e| e.time),
                            self.events.last().map(|e| e.time),
                        )
                    } else {
                        Ok(())
                    }
                }) {
                    Ok(()) => self.status = self.text("Exported event trace").into(),
                    Err(e) => self.fail(e),
                }
            }
            if ui.button(tr(pt, "Clear events")).clicked() {
                if self.source == Source::Live {
                    self.coverage.evicted_events += self.events.len() as u64;
                }
                self.events.clear();
                self.running = false;
                if !self.live {
                    self.source = Source::None;
                }
            }
        });
    }
    fn panel(&mut self, ui: &mut egui::Ui, p: Panel) {
        match p {
            Panel::Devices => self.devices(ui),
            Panel::Inspector => self.inspector(ui),
            Panel::Output => self.output(ui),
        }
    }
    fn detached_panel(&mut self, ctx: &egui::Context, index: usize, panel: Panel) {
        let pt = self.prefs.portuguese;
        if !self.detached[index] {
            return;
        }
        let mut close = false;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of(panel.title()),
            egui::ViewportBuilder::default()
                .with_icon(native_icon(self.dark))
                .with_title(format!("Redge — {}", tr(pt, panel.title())))
                .with_inner_size(if panel == Panel::Output {
                    [850., 420.]
                } else {
                    [400., 650.]
                })
                .with_resizable(true),
            |ctx, class| {
                if class == egui::ViewportClass::Embedded {
                    let mut open = true;
                    egui::Window::new(tr(pt, panel.title()))
                        .open(&mut open)
                        .resizable(true)
                        .show(ctx, |ui| {
                            if ui.button(tr(pt, "Dock back")).clicked() {
                                close = true;
                            }
                            ui.separator();
                            self.panel(ui, panel);
                        });
                    if !open {
                        close = true;
                    }
                } else {
                    close = ctx.input(|i| i.viewport().close_requested());
                    egui::CentralPanel::default()
                        .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(PANEL_MARGIN))
                        .show(ctx, |ui| {
                            if ui.button(tr(pt, "Dock back")).clicked() {
                                close = true;
                            }
                            ui.separator();
                            self.panel(ui, panel);
                        });
                }
            },
        );
        if close {
            self.detached[index] = false;
        }
    }
}
fn dashed(p: &egui::Painter, a: Pos2, b: Pos2, s: Stroke) {
    let d = b - a;
    let len = d.length();
    if len < 1. || !len.is_finite() {
        return;
    }
    let dir = d / len;
    let mut x = 0.;
    while x < len && x < 100000. {
        p.line_segment([a + dir * x, a + dir * (x + 5.).min(len)], s);
        x += 10.;
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dark = self.theme_is_dark(ctx);
        if dark != self.dark {
            self.dark = dark;
            set_theme(ctx, dark, &self.prefs);
        }
        self.poll();
        ctx.request_repaint_after(Duration::from_millis(
            if self.running || self.connected || self.busy || !self.pulses.is_empty() {
                25
            } else {
                250
            },
        ));
        self.header(ctx);
        let style = ctx.style();
        let panel_frame = egui::Frame::side_top_panel(&style).inner_margin(PANEL_MARGIN);
        let central_frame = egui::Frame::central_panel(&style).inner_margin(PANEL_MARGIN);
        egui::TopBottomPanel::bottom("status")
            .frame(panel_frame.inner_margin(egui::Margin::symmetric(12, 6)))
            .show(ctx, |ui| {
                ui.add(egui::Label::new(&self.status).truncate())
                    .on_hover_text(&self.status);
            });
        if self.page != Page::Simulation {
            egui::CentralPanel::default()
                .frame(central_frame)
                .show(ctx, |ui| {
                    if self.page == Page::Tools {
                        self.workspace_page(ui);
                    } else {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.set_max_width(820.);
                            self.workspace_page(ui);
                        });
                    }
                });
            return;
        }
        if !self.detached[0] {
            egui::SidePanel::left("explorer")
                .frame(panel_frame)
                .resizable(true)
                .default_width(245.)
                .width_range(180.0..=480.0)
                .show(ctx, |ui| self.devices(ui));
        }
        if !self.detached[1] {
            egui::SidePanel::right("inspector")
                .frame(panel_frame)
                .resizable(true)
                .default_width(265.)
                .width_range(200.0..=520.0)
                .show(ctx, |ui| self.inspector(ui));
        }
        if !self.detached[2] {
            egui::TopBottomPanel::bottom("output")
                .frame(panel_frame)
                .resizable(true)
                .default_height((ctx.screen_rect().height() * 0.27).clamp(170., 260.))
                .height_range(150.0..=360.0)
                .show(ctx, |ui| {
                    ui.set_min_height(ui.available_height());
                    self.output(ui);
                });
        }
        egui::CentralPanel::default()
            .frame(central_frame)
            .show(ctx, |ui| self.topology(ui));
        for (i, p) in [Panel::Devices, Panel::Inspector, Panel::Output]
            .into_iter()
            .enumerate()
        {
            self.detached_panel(ctx, i, p);
        }
    }
}
fn main() -> eframe::Result<()> {
    if let Some(folder) = redge_renode::bundled_executable()
        .and_then(|_| std::env::current_exe().ok())
        .and_then(|app| app.parent().map(std::path::Path::to_path_buf))
    {
        let _ = std::env::set_current_dir(folder);
    }
    eframe::run_native(
        "Redge Studio — Visual Embedded Network Simulation",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("")
                .with_icon(native_icon(Preferences::load().theme != Theme::Light))
                .with_inner_size([1440., 900.])
                .with_min_inner_size([900., 620.])
                .with_resizable(true),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}
