use super::{set_theme, App, Node, Project, Source};
use eframe::egui;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Simulation,
    New,
    Files,
    Nodes,
    Environment,
    Tools,
    Preferences,
}

impl Page {
    pub const ALL: [Self; 7] = [
        Self::Simulation,
        Self::New,
        Self::Files,
        Self::Nodes,
        Self::Environment,
        Self::Tools,
        Self::Preferences,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Simulation => "Simulation",
            Self::New => "New project",
            Self::Files => "Files",
            Self::Nodes => "Nodes",
            Self::Environment => "Environment",
            Self::Tools => "Tools",
            Self::Preferences => "Preferences",
        }
    }
}

pub struct NodeImport {
    pub node: Node,
    pub count: usize,
    pub project_path: String,
}

impl Default for NodeImport {
    fn default() -> Self {
        Self {
            node: Node::new(String::new(), [0.; 3]),
            count: 1,
            project_path: String::new(),
        }
    }
}

impl App {
    pub(super) fn workspace_page(&mut self, ui: &mut egui::Ui) {
        let pt = self.prefs.portuguese;
        if matches!(self.page, Page::Nodes | Page::Files) {
            self.fill_dropped_paths(ui);
        }
        let t = |s: &'static str| super::tr(pt, s);
        ui.heading(t(self.page.title()));
        ui.separator();
        match self.page {
            Page::Simulation => {}
            Page::New => {
                ui.label(t("Project name"));
                ui.text_edit_singleline(&mut self.new_name);
                ui.label(t("Project template"));
                egui::ComboBox::from_id_salt("new-project-template")
                    .selected_text(t(if self.new_demo {
                        "Live CC2538 mesh"
                    } else {
                        "Empty project"
                    }))
                    .width(250.)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.new_demo, false, t("Empty project"));
                        ui.selectable_value(&mut self.new_demo, true, t("Live CC2538 mesh"));
                    });
                if ui
                    .add_enabled(
                        !self.busy && !self.new_name.trim().is_empty(),
                        egui::Button::new(t("Create project")),
                    )
                    .clicked()
                {
                    let mut project = Project::demo();
                    if self.new_demo {
                        match Project::load("examples/live-mesh.redge") {
                            Ok(demo) => project = demo,
                            Err(error) => {
                                self.fail(error);
                                return;
                            }
                        }
                    } else {
                        project.nodes.clear();
                    }
                    project.name = self.new_name.trim().into();
                    self.replace_project(project);
                    self.path.clear();
                }
            }
            Page::Files => {
                ui.label(t("Project name"));
                ui.add_enabled_ui(self.edit_allowed(), |ui| {
                    ui.text_edit_singleline(&mut self.project.name)
                });
                ui.label(t("Project file (.redge)"));
                ui.weak(t("Drop a .redge file here or browse for one."));
                path_row(ui, &mut self.path, "redge", false, t("Browse…"));
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !self.busy && !self.path.is_empty(),
                            egui::Button::new(t("Open")),
                        )
                        .clicked()
                    {
                        match Project::load(&self.path) {
                            Ok(project) => self.replace_project(project),
                            Err(error) => self.fail(error),
                        }
                    }
                    if ui
                        .add_enabled(!self.path.is_empty(), egui::Button::new(t("Save")))
                        .clicked()
                    {
                        self.save_project();
                    }
                    if ui.button(t("Save as…")).clicked() {
                        if let Some(path) = super::workspace::pick("redge", true) {
                            self.path = path;
                            self.save_project();
                        }
                    }
                });
                ui.separator();
                ui.label(t("Renode script (.resc)"));
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.resc).desired_width(390.));
                    if ui.button(t("Export script")).clicked() {
                        match self
                            .project
                            .script()
                            .and_then(|script| Ok(std::fs::write(&self.resc, script)?))
                        {
                            Ok(()) => self.status = format!("{} {}", t("Exported"), self.resc),
                            Err(error) => self.fail(error),
                        }
                    }
                });
            }
            Page::Nodes => {
                let editable = self.edit_allowed() && !self.busy;
                if !editable {
                    ui.weak(t("Reset the simulation to import nodes."));
                }
                ui.add_enabled_ui(editable, |ui| {
                    super::section_label(ui, t("Add from platform and firmware"));
                    ui.weak(t("Drop .repl, .elf or .redge files here or use Browse."));
                    ui.label(t("Name prefix"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.import.node.name).hint_text("node"),
                    );
                    ui.label(t("Platform (.repl)"));
                    path_row(
                        ui,
                        &mut self.import.node.platform,
                        "repl",
                        false,
                        t("Browse…"),
                    );
                    ui.label(t("Firmware (.elf), optional"));
                    path_row(
                        ui,
                        &mut self.import.node.firmware,
                        "elf",
                        false,
                        t("Browse…"),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.label(t("Quantity"));
                        ui.add(egui::DragValue::new(&mut self.import.count).range(1..=100));
                        ui.checkbox(&mut self.import.node.enabled, t("Connect radio to medium"));
                    });
                    ui.collapsing(t("Peripheral paths"), |ui| {
                        ui.label(t("Radio peripheral"));
                        ui.text_edit_singleline(&mut self.import.node.radio);
                        ui.label(t("UART peripheral"));
                        ui.text_edit_singleline(&mut self.import.node.uart);
                    });
                    if ui.button(t("Add nodes")).clicked() {
                        let mut candidates = Vec::with_capacity(self.import.count);
                        for _ in 0..self.import.count {
                            candidates.push(self.import.node.clone());
                        }
                        self.insert_nodes(candidates, true);
                    }
                    ui.separator();
                    super::section_label(ui, t("Import nodes from another project"));
                    path_row(
                        ui,
                        &mut self.import.project_path,
                        "redge",
                        false,
                        t("Browse…"),
                    );
                    if ui
                        .add_enabled(
                            !self.import.project_path.is_empty(),
                            egui::Button::new(t("Import nodes")),
                        )
                        .clicked()
                    {
                        match Project::load(&self.import.project_path) {
                            Ok(project) => self.insert_nodes(project.nodes, false),
                            Err(error) => self.fail(error),
                        }
                    }
                });
            }
            Page::Environment => {
                self.medium_controls(ui, pt);
                ui.separator();
                self.connection_controls(ui, pt);
            }
            Page::Tools => self.output(ui),
            Page::Preferences => {
                use super::workspace::{Theme, Typeface};
                let previous = self.prefs.clone();
                egui::Grid::new("appearance-options")
                    .spacing([12., 8.])
                    .show(ui, |ui| {
                        ui.label(t("Language"));
                        egui::ComboBox::from_id_salt("language")
                            .selected_text(if self.prefs.portuguese {
                                "Português (Brasil)"
                            } else {
                                "English"
                            })
                            .width(225.)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.prefs.portuguese,
                                    true,
                                    "Português (Brasil)",
                                );
                                ui.selectable_value(&mut self.prefs.portuguese, false, "English");
                            });
                        ui.end_row();
                        ui.label(t("Appearance"));
                        let appearance = match self.prefs.theme {
                            Theme::Dark => "Dark",
                            Theme::Light => "Light",
                            Theme::System => "Follow system",
                        };
                        egui::ComboBox::from_id_salt("appearance")
                            .selected_text(t(appearance))
                            .width(225.)
                            .show_ui(ui, |ui| {
                                for (theme, name) in [
                                    (Theme::Dark, "Dark"),
                                    (Theme::Light, "Light"),
                                    (Theme::System, "Follow system"),
                                ] {
                                    ui.selectable_value(&mut self.prefs.theme, theme, t(name));
                                }
                            });
                        ui.end_row();
                        ui.label(t("Typeface"));
                        let current = match self.prefs.font {
                            Typeface::Interface => "Proportional",
                            Typeface::Monospace => "Monospace",
                            Typeface::Segoe => "Segoe UI",
                            Typeface::Cascadia => "Cascadia Code",
                        };
                        egui::ComboBox::from_id_salt("typeface")
                            .selected_text(t(current))
                            .width(225.)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.prefs.font,
                                    Typeface::Interface,
                                    t("Proportional"),
                                );
                                ui.selectable_value(
                                    &mut self.prefs.font,
                                    Typeface::Monospace,
                                    t("Monospace"),
                                );
                                #[cfg(windows)]
                                {
                                    ui.selectable_value(
                                        &mut self.prefs.font,
                                        Typeface::Segoe,
                                        "Segoe UI",
                                    );
                                    ui.selectable_value(
                                        &mut self.prefs.font,
                                        Typeface::Cascadia,
                                        "Cascadia Code",
                                    );
                                }
                            });
                        ui.end_row();
                    });
                ui.label(t("Text size"));
                ui.add(
                    egui::Slider::new(&mut self.prefs.size, 11. ..=21.)
                        .step_by(1.)
                        .suffix(" px"),
                );
                if self.prefs != previous {
                    self.dark = self.theme_is_dark(ui.ctx());
                    set_theme(ui.ctx(), self.dark, &self.prefs);
                    if let Err(error) = self.prefs.save() {
                        self.fail(error);
                    }
                }
            }
        }
    }

    fn fill_dropped_paths(&mut self, ui: &egui::Ui) {
        let files = ui.input(|input| input.raw.dropped_files.clone());
        for path in files.into_iter().filter_map(|file| file.path) {
            let extension = path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let value = path.to_string_lossy().into_owned();
            match (self.page, extension.as_str()) {
                (Page::Files, "redge") => self.path = value,
                (Page::Nodes, "redge") if self.edit_allowed() => self.import.project_path = value,
                (Page::Nodes, "repl") if self.edit_allowed() => self.import.node.platform = value,
                (Page::Nodes, "elf") if self.edit_allowed() => self.import.node.firmware = value,
                _ => {}
            }
        }
    }

    fn replace_project(&mut self, project: Project) {
        if self.connected {
            self.busy = self.send(super::Request::Disconnect);
            if !self.busy {
                return;
            }
        }
        self.playing = false;
        self.next_step = None;
        self.clear_live();
        self.demo = super::Demo::new(project.seed);
        self.running = false;
        self.project = project;
        self.selected = None;
        self.fit();
        self.page = Page::Simulation;
        self.status = self.text("Project ready to simulate").into();
    }

    fn save_project(&mut self) {
        match self.project.save(&self.path) {
            Ok(()) => self.status = format!("{} {}", self.text("Saved"), self.path),
            Err(error) => self.fail(error),
        }
    }

    fn insert_nodes(&mut self, nodes: Vec<Node>, arrange: bool) {
        if nodes.is_empty() {
            self.fail(self.text("No nodes to import"));
            return;
        }
        let mut project = self.project.clone();
        let first = project.nodes.len();
        for mut node in nodes {
            let prefix = if node.name.trim().is_empty() {
                "node".to_owned()
            } else {
                node.name.trim().to_owned()
            };
            node.name = prefix.clone();
            let mut number = 2;
            while project
                .nodes
                .iter()
                .any(|existing| existing.name == node.name)
            {
                node.name = format!("{prefix}-{number:02}");
                number += 1;
            }
            if arrange {
                let index = project.nodes.len();
                node.position = [
                    15. + (index % 8) as f64 * 14.,
                    15. + (index / 8) as f64 * 14.,
                    0.,
                ];
            }
            project.nodes.push(node);
        }
        match project.validate() {
            Ok(()) => {
                self.status = format!(
                    "{}: {}",
                    self.text("Nodes added"),
                    project.nodes.len() - first
                );
                self.project = project;
                self.selected = Some(first);
                self.source = Source::None;
                self.fit();
                self.page = Page::Simulation;
            }
            Err(error) => self.fail(error),
        }
    }
}

pub fn path_row(ui: &mut egui::Ui, path: &mut String, extension: &str, save: bool, browse: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::TextEdit::singleline(path).desired_width(390.));
        #[cfg(windows)]
        if ui.button(browse).clicked() {
            if let Some(selected) = super::workspace::pick(extension, save) {
                *path = selected;
            }
        }
        #[cfg(not(windows))]
        let _ = (extension, save, browse);
    });
}
