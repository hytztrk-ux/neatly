//! `neatly-gui`: a small desktop front end for neatly. All logic lives in `neatly-core`;
//! this crate only edits the config and shows plans and results.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod form;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{self, Color32, RichText};
use neatly_core::paths::display_path;
use neatly_core::{
    ActionKind, Config, ConflictPolicy, DateField, EXAMPLE_CONFIG, Engine, EngineOptions, FileKind,
    Outcome, Plan, PlanNote, RuleConfig, RunReport, UndoReport, default_config_path,
};

use form::RuleForm;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lang {
    En,
    Tr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Info,
    Ok,
    Error,
}

enum TaskResult {
    Plan(Result<Plan, String>),
    Run(Result<RunReport, String>),
    Undo(Result<Option<UndoReport>, String>),
}

/// What the central area currently shows.
enum View {
    Empty,
    Plan(Plan),
    Report(RunReport),
    Undo(UndoReport),
}

struct App {
    lang: Lang,
    config_path: Option<PathBuf>,
    config: Config,
    dirty: bool,
    selected: Option<usize>,
    form: RuleForm,
    form_error: Option<String>,
    view: View,
    status: (Level, String),
    busy: bool,
    rx: Option<Receiver<TaskResult>>,
    confirm_run: bool,
    home: Option<PathBuf>,
}

impl App {
    fn new() -> App {
        let mut app = App {
            lang: if std::env::var("LANG").unwrap_or_default().starts_with("tr") {
                Lang::Tr
            } else {
                Lang::En
            },
            config_path: None,
            config: Config::default(),
            dirty: false,
            selected: None,
            form: RuleForm::default(),
            form_error: None,
            view: View::Empty,
            status: (Level::Info, String::new()),
            busy: false,
            rx: None,
            confirm_run: false,
            home: dirs_home(),
        };
        let path = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("NEATLY_CONFIG").map(PathBuf::from))
            .or_else(default_config_path);
        match path {
            Some(p) if p.exists() => app.load(&p),
            Some(p) => {
                app.config =
                    Config::from_toml(EXAMPLE_CONFIG, Path::new("example")).unwrap_or_default();
                app.config_path = Some(p.clone());
                app.dirty = true;
                let msg = app.t(
                    "No config found; an example was loaded. Press Save to create",
                    "Ayar dosyası bulunamadı; örnek yüklendi. Oluşturmak için Kaydet'e basın:",
                );
                app.status = (Level::Info, format!("{msg} {}", p.display()));
            }
            None => {}
        }
        if !app.config.rules.is_empty() {
            app.select(Some(0));
        }
        app
    }

    /// Picks the English or Turkish text.
    fn t(&self, en: &'static str, tr: &'static str) -> &'static str {
        match self.lang {
            Lang::En => en,
            Lang::Tr => tr,
        }
    }

    fn short(&self, p: &Path) -> String {
        display_path(p, self.home.as_deref())
    }

    fn load(&mut self, path: &Path) {
        match Config::load(path) {
            Ok(cfg) => {
                self.config = cfg;
                self.config_path = Some(path.to_path_buf());
                self.dirty = false;
                self.view = View::Empty;
                self.select(if self.config.rules.is_empty() {
                    None
                } else {
                    Some(0)
                });
                let msg = self.t("Loaded", "Yüklendi:");
                self.status = (Level::Ok, format!("{msg} {}", path.display()));
            }
            Err(e) => self.status = (Level::Error, e.to_string()),
        }
    }

    fn save(&mut self, path: PathBuf) {
        match self.config.save(&path) {
            Ok(()) => {
                self.config_path = Some(path.clone());
                self.dirty = false;
                let msg = self.t("Saved", "Kaydedildi:");
                self.status = (Level::Ok, format!("{msg} {}", path.display()));
            }
            Err(e) => self.status = (Level::Error, e.to_string()),
        }
    }

    fn select(&mut self, idx: Option<usize>) {
        self.selected = idx.filter(|&i| i < self.config.rules.len());
        if let Some(i) = self.selected {
            self.form = RuleForm::from_rule(&self.config.rules[i]);
        }
        self.form_error = None;
    }

    fn engine(&self) -> Result<Engine, String> {
        let opts = EngineOptions {
            config_path: self.config_path.clone(),
            ..EngineOptions::default()
        };
        Engine::new(&self.config, opts).map_err(|e| e.to_string())
    }

    /// Runs `job` on a worker thread; the result arrives through `self.rx`.
    fn spawn(&mut self, ctx: &egui::Context, job: impl FnOnce() -> TaskResult + Send + 'static) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
        self.rx = Some(rx);
        self.busy = true;
        self.status = (Level::Info, self.t("Working…", "Çalışıyor…").to_owned());
    }

    fn start_preview(&mut self, ctx: &egui::Context) {
        match self.engine() {
            Ok(engine) => self.spawn(ctx, move || TaskResult::Plan(Ok(engine.plan()))),
            Err(e) => self.status = (Level::Error, e),
        }
    }

    fn start_run(&mut self, ctx: &egui::Context) {
        match self.engine() {
            Ok(engine) => self.spawn(ctx, move || {
                let plan = engine.plan();
                TaskResult::Run(Ok(engine.run(&plan)))
            }),
            Err(e) => self.status = (Level::Error, e),
        }
    }

    fn start_undo(&mut self, ctx: &egui::Context) {
        match self.engine() {
            Ok(engine) => self.spawn(ctx, move || {
                TaskResult::Undo(match engine.undo() {
                    Ok(r) => Ok(Some(r)),
                    Err(neatly_core::Error::NothingToUndo(_)) => Ok(None),
                    Err(e) => Err(e.to_string()),
                })
            }),
            Err(e) => self.status = (Level::Error, e),
        }
    }

    fn poll_task(&mut self) {
        let Some(rx) = &self.rx else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.rx = None;
        self.busy = false;
        match result {
            TaskResult::Plan(Ok(plan)) => {
                let n = plan.change_count();
                self.status = if n == 0 {
                    (
                        Level::Ok,
                        self.t(
                            "Nothing to do: no file matches any rule.",
                            "Yapılacak bir şey yok: hiçbir dosya kurallara uymuyor.",
                        )
                        .to_owned(),
                    )
                } else {
                    let msg = self.t(
                        "change(s) would be made. Nothing has been changed yet.",
                        "değişiklik yapılacak. Henüz hiçbir şey değişmedi.",
                    );
                    (Level::Info, format!("{n} {msg}"))
                };
                self.view = View::Plan(plan);
            }
            TaskResult::Run(Ok(report)) => {
                let (done, failed) = (report.done(), report.failed());
                let msg = match self.lang {
                    Lang::En => {
                        format!("{done} done, {failed} failed. Use \"Undo last run\" to reverse.")
                    }
                    Lang::Tr => format!(
                        "{done} işlem yapıldı, {failed} başarısız. Geri almak için \"Son çalıştırmayı geri al\"."
                    ),
                };
                self.status = (if failed > 0 { Level::Error } else { Level::Ok }, msg);
                self.view = View::Report(report);
            }
            TaskResult::Undo(Ok(Some(report))) => {
                let msg = match self.lang {
                    Lang::En => format!(
                        "Undo finished: {} restored, {} not restorable, {} failed.",
                        report.restored.len(),
                        report.not_restorable.len(),
                        report.failed.len()
                    ),
                    Lang::Tr => format!(
                        "Geri alındı: {} dosya geri taşındı, {} geri getirilemez, {} başarısız.",
                        report.restored.len(),
                        report.not_restorable.len(),
                        report.failed.len()
                    ),
                };
                self.status = (
                    if report.failed.is_empty() {
                        Level::Ok
                    } else {
                        Level::Error
                    },
                    msg,
                );
                self.view = View::Undo(report);
            }
            TaskResult::Undo(Ok(None)) => {
                self.status = (
                    Level::Info,
                    self.t("Nothing to undo.", "Geri alınacak bir şey yok.")
                        .to_owned(),
                );
            }
            TaskResult::Plan(Err(e)) | TaskResult::Run(Err(e)) | TaskResult::Undo(Err(e)) => {
                self.status = (Level::Error, e);
            }
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(self.t("Open…", "Aç…")).clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("TOML", &["toml"])
                    .pick_file()
            {
                self.load(&p);
            }
            let save_label = if self.dirty {
                self.t("Save*", "Kaydet*")
            } else {
                self.t("Save", "Kaydet")
            };
            if ui.button(save_label).clicked() {
                match self.config_path.clone() {
                    Some(p) => self.save(p),
                    None => {
                        if let Some(p) = rfd::FileDialog::new()
                            .set_file_name("neatly.toml")
                            .save_file()
                        {
                            self.save(p);
                        }
                    }
                }
            }
            if ui.button(self.t("Save as…", "Farklı kaydet…")).clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .set_file_name("neatly.toml")
                    .save_file()
            {
                self.save(p);
            }
            ui.separator();
            let enabled = !self.busy;
            if ui
                .add_enabled(
                    enabled,
                    egui::Button::new(RichText::new(self.t("Preview", "Önizle")).strong()),
                )
                .on_hover_text(self.t(
                    "Show what would happen. Changes nothing.",
                    "Ne olacağını gösterir. Hiçbir şeyi değiştirmez.",
                ))
                .clicked()
            {
                self.start_preview(ui.ctx());
            }
            if ui
                .add_enabled(enabled, egui::Button::new(self.t("Run", "Çalıştır")))
                .on_hover_text(self.t(
                    "Apply the rules now. Every change can be undone.",
                    "Kuralları şimdi uygular. Her değişiklik geri alınabilir.",
                ))
                .clicked()
            {
                self.confirm_run = true;
            }
            if ui
                .add_enabled(
                    enabled,
                    egui::Button::new(self.t("Undo last run", "Son çalıştırmayı geri al")),
                )
                .clicked()
            {
                self.start_undo(ui.ctx());
            }
            ui.separator();
            ui.selectable_value(&mut self.lang, Lang::En, "English");
            ui.selectable_value(&mut self.lang, Lang::Tr, "Türkçe");
        });
        if let Some(p) = &self.config_path {
            ui.label(
                RichText::new(format!(
                    "{} {}",
                    self.t("Config:", "Ayar dosyası:"),
                    p.display()
                ))
                .weak(),
            );
        }
    }

    fn rule_list(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.t("Rules", "Kurallar"));
        ui.label(
            RichText::new(self.t("First matching rule wins.", "Uyan ilk kural uygulanır.")).weak(),
        );
        ui.add_space(4.0);
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .id_salt("rules")
            .show(ui, |ui| {
                for (i, r) in self.config.rules.iter().enumerate() {
                    let mut text = RichText::new(format!(
                        "{}. {}",
                        i + 1,
                        if r.name.is_empty() { "?" } else { &r.name }
                    ));
                    if !r.enabled {
                        text = text.weak().strikethrough();
                    }
                    if ui
                        .selectable_label(self.selected == Some(i), text)
                        .clicked()
                    {
                        clicked = Some(i);
                    }
                }
            });
        if let Some(i) = clicked {
            self.select(Some(i));
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(self.t("+ New", "+ Yeni")).clicked() {
                let n = self.config.rules.len() + 1;
                self.config.rules.push(RuleConfig {
                    name: format!("{} {n}", self.t("Rule", "Kural")),
                    enabled: true,
                    sources: vec!["~/Downloads".into()],
                    action: ActionKind::Move,
                    destination: Some("~/Documents/{kind}".into()),
                    ..RuleConfig::default()
                });
                self.dirty = true;
                self.select(Some(self.config.rules.len() - 1));
            }
            if let Some(i) = self.selected {
                if ui.button(self.t("Delete", "Sil")).clicked() {
                    self.config.rules.remove(i);
                    self.dirty = true;
                    let next = if self.config.rules.is_empty() {
                        None
                    } else {
                        Some(i.min(self.config.rules.len() - 1))
                    };
                    self.select(next);
                } else if ui.add_enabled(i > 0, egui::Button::new("▲")).clicked() {
                    self.config.rules.swap(i, i - 1);
                    self.dirty = true;
                    self.select(Some(i - 1));
                } else if ui
                    .add_enabled(i + 1 < self.config.rules.len(), egui::Button::new("▼"))
                    .clicked()
                {
                    self.config.rules.swap(i, i + 1);
                    self.dirty = true;
                    self.select(Some(i + 1));
                }
            }
        });
    }

    fn rule_form(&mut self, ui: &mut egui::Ui) {
        let Some(idx) = self.selected else {
            ui.label(self.t(
                "Select or add a rule on the left.",
                "Soldan bir kural seçin veya ekleyin.",
            ));
            return;
        };
        let lang = self.lang;
        let t = |en: &'static str, tr: &'static str| if lang == Lang::En { en } else { tr };
        let mut changed = false;
        let f = &mut self.form;
        egui::Grid::new("rule_form")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label(t("Name", "Ad"));
                changed |= ui.text_edit_singleline(&mut f.name).changed();
                ui.end_row();

                ui.label(t("Enabled", "Etkin"));
                changed |= ui.checkbox(&mut f.enabled, "").changed();
                ui.end_row();

                ui.label(t(
                    "Source folders\n(one per line)",
                    "Kaynak klasörler\n(her satıra bir tane)",
                ));
                ui.vertical(|ui| {
                    changed |= ui
                        .add(egui::TextEdit::multiline(&mut f.sources).desired_rows(2))
                        .changed();
                    if ui.small_button(t("Add folder…", "Klasör ekle…")).clicked()
                        && let Some(dir) = rfd::FileDialog::new().pick_folder()
                    {
                        if !f.sources.trim().is_empty() {
                            f.sources.push('\n');
                        }
                        f.sources.push_str(&dir.to_string_lossy());
                        changed = true;
                    }
                });
                ui.end_row();

                ui.label(t("Sub-folders", "Alt klasörler"));
                ui.horizontal(|ui| {
                    changed |= ui
                        .checkbox(&mut f.recursive, t("include", "dahil et"))
                        .changed();
                    if f.recursive {
                        ui.label(t("max depth", "en fazla derinlik"));
                        changed |= ui
                            .add(egui::TextEdit::singleline(&mut f.max_depth).desired_width(40.0))
                            .changed();
                    }
                });
                ui.end_row();

                ui.separator();
                ui.label(
                    RichText::new(t("Filters (all must match)", "Filtreler (hepsi uymalı)"))
                        .strong(),
                );
                ui.end_row();

                ui.label(t("Kinds", "Türler"));
                // Fixed rows: a wrapping layout inside a Grid cell overlaps the next row.
                ui.vertical(|ui| {
                    for chunk in FileKind::ALL.chunks(3) {
                        ui.horizontal(|ui| {
                            for &k in chunk {
                                let mut on = f.kinds.contains(&k);
                                if ui.checkbox(&mut on, kind_label(k, lang)).changed() {
                                    if on {
                                        f.kinds.push(k);
                                    } else {
                                        f.kinds.retain(|x| *x != k);
                                    }
                                    changed = true;
                                }
                            }
                        });
                    }
                });
                ui.end_row();

                for (label, hint, buf) in [
                    (t("Extensions", "Uzantılar"), "pdf, docx", &mut f.extensions),
                    (
                        t("Name glob", "Ad deseni (glob)"),
                        "*invoice*",
                        &mut f.name_glob,
                    ),
                    (
                        t("Name regex", "Ad düzenli ifadesi"),
                        "(?i)fatura",
                        &mut f.name_regex,
                    ),
                    (t("Min size", "En küçük boyut"), "10MB", &mut f.size_min),
                    (t("Max size", "En büyük boyut"), "1GB", &mut f.size_max),
                    (t("Older than", "Şundan eski"), "30d", &mut f.older_than),
                    (t("Newer than", "Şundan yeni"), "2h", &mut f.newer_than),
                ] {
                    ui.label(label);
                    changed |= ui
                        .add(egui::TextEdit::singleline(buf).hint_text(hint))
                        .changed();
                    ui.end_row();
                }

                ui.label(t("Date used", "Kullanılan tarih"));
                egui::ComboBox::from_id_salt("date_field")
                    .selected_text(match f.date_field {
                        DateField::Modified => t("modified", "değiştirilme"),
                        DateField::Created => t("created", "oluşturulma"),
                    })
                    .show_ui(ui, |ui| {
                        changed |= ui
                            .selectable_value(
                                &mut f.date_field,
                                DateField::Modified,
                                t("modified", "değiştirilme"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut f.date_field,
                                DateField::Created,
                                t("created", "oluşturulma"),
                            )
                            .changed();
                    });
                ui.end_row();

                ui.separator();
                ui.label(RichText::new(t("Action", "Eylem")).strong());
                ui.end_row();

                ui.label(t("Action", "Eylem"));
                egui::ComboBox::from_id_salt("action")
                    .selected_text(action_label(f.action, lang))
                    .show_ui(ui, |ui| {
                        for a in ActionKind::ALL {
                            changed |= ui
                                .selectable_value(&mut f.action, a, action_label(a, lang))
                                .changed();
                        }
                    });
                ui.end_row();

                if matches!(f.action, ActionKind::Move | ActionKind::Copy) {
                    ui.label(t("Destination", "Hedef klasör"));
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut f.destination)
                                .hint_text("~/Documents/{year}/{month}"),
                        )
                        .changed();
                    ui.end_row();
                }
                if matches!(
                    f.action,
                    ActionKind::Move | ActionKind::Copy | ActionKind::Rename
                ) {
                    ui.label(t("Rename to", "Yeni ad"));
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut f.rename_to)
                                .hint_text("{date}_{name}.{ext}"),
                        )
                        .changed();
                    ui.end_row();
                    ui.label(t("If it exists", "Hedef varsa"));
                    egui::ComboBox::from_id_salt("conflict")
                        .selected_text(conflict_label(f.on_conflict, lang))
                        .show_ui(ui, |ui| {
                            for c in ConflictPolicy::ALL {
                                changed |= ui
                                    .selectable_value(
                                        &mut f.on_conflict,
                                        c,
                                        conflict_label(c, lang),
                                    )
                                    .changed();
                            }
                        });
                    ui.end_row();
                }
                if f.action == ActionKind::Delete {
                    ui.label(t("Permanent delete", "Kalıcı silme"));
                    changed |= ui
                        .checkbox(
                            &mut f.allow_delete,
                            t(
                                "I understand files cannot be restored",
                                "Dosyaların geri getirilemeyeceğini anlıyorum",
                            ),
                        )
                        .changed();
                    ui.end_row();
                }
            });
        ui.label(
            RichText::new(t(
                "Placeholders: {year} {month} {day} {date} {name} {ext} {filename} {kind} {rule}",
                "Yer tutucular: {year} {month} {day} {date} {name} {ext} {filename} {kind} {rule}",
            ))
            .weak(),
        );
        if changed && let Some(rule) = self.config.rules.get_mut(idx) {
            self.form_error = self.form.apply(rule).err();
            self.dirty = true;
        }
        if let Some(e) = &self.form_error {
            ui.colored_label(Color32::from_rgb(200, 60, 60), e);
        }
    }

    fn results(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let t = |en: &'static str, tr: &'static str| if lang == Lang::En { en } else { tr };
        match &self.view {
            View::Empty => {
                ui.label(RichText::new(t(
                    "Press Preview to see what would happen. Nothing is changed until you press Run.",
                    "Ne olacağını görmek için Önizle'ye basın. Çalıştır'a basana kadar hiçbir şey değişmez.",
                )).weak());
            }
            View::Plan(plan) => {
                ui.heading(t("Preview", "Önizleme"));
                let rows: Vec<[String; 5]> = plan
                    .actions
                    .iter()
                    .map(|a| {
                        let note = match &a.note {
                            Some(PlanNote::RenamedToAvoidConflict { .. }) => {
                                t("name taken, numbered", "ad dolu, numaralandı").to_owned()
                            }
                            Some(PlanNote::WillReplaceExisting) => t(
                                "replaces existing (old → trash)",
                                "mevcut dosyanın yerine (eskisi → çöp)",
                            )
                            .to_owned(),
                            Some(PlanNote::DestinationExists) => {
                                t("destination exists", "hedef zaten var").to_owned()
                            }
                            None => String::new(),
                        };
                        [
                            a.rule.clone(),
                            action_label(a.action, lang).to_owned(),
                            self.short(&a.source),
                            a.destination
                                .as_deref()
                                .filter(|_| a.action != ActionKind::Skip)
                                .map(|d| self.short(d))
                                .unwrap_or_default(),
                            note,
                        ]
                    })
                    .collect();
                table(
                    ui,
                    "plan",
                    [
                        t("Rule", "Kural"),
                        t("Action", "Eylem"),
                        t("File", "Dosya"),
                        t("Destination", "Hedef"),
                        t("Note", "Not"),
                    ],
                    &rows,
                );
                for w in &plan.warnings {
                    ui.colored_label(Color32::from_rgb(200, 140, 0), w.as_str());
                }
            }
            View::Report(report) => {
                ui.heading(t("Last run", "Son çalıştırma"));
                let rows: Vec<[String; 5]> = report
                    .results
                    .iter()
                    .filter(|r| r.action.action != ActionKind::Skip)
                    .map(|r| {
                        let (status, dest) = match &r.outcome {
                            Outcome::Done { destination, .. } => (
                                t("done", "tamam").to_owned(),
                                destination
                                    .as_deref()
                                    .map(|d| self.short(d))
                                    .unwrap_or_default(),
                            ),
                            Outcome::Skipped { reason } => (
                                format!("{}: {reason}", t("skipped", "atlandı")),
                                String::new(),
                            ),
                            Outcome::Failed { error } => (
                                format!("{}: {error}", t("FAILED", "BAŞARISIZ")),
                                String::new(),
                            ),
                        };
                        [
                            r.action.rule.clone(),
                            action_label(r.action.action, lang).to_owned(),
                            self.short(&r.action.source),
                            dest,
                            status,
                        ]
                    })
                    .collect();
                table(
                    ui,
                    "report",
                    [
                        t("Rule", "Kural"),
                        t("Action", "Eylem"),
                        t("File", "Dosya"),
                        t("Now at", "Şimdiki yeri"),
                        t("Result", "Sonuç"),
                    ],
                    &rows,
                );
            }
            View::Undo(u) => {
                ui.heading(t("Undo", "Geri alma"));
                let mut rows: Vec<[String; 3]> = Vec::new();
                for r in &u.restored {
                    rows.push([
                        t("restored", "geri taşındı").to_owned(),
                        self.short(&r.to),
                        String::new(),
                    ]);
                }
                for c in &u.removed_copies {
                    rows.push([
                        t("copy removed", "kopya silindi").to_owned(),
                        self.short(c),
                        String::new(),
                    ]);
                }
                for n in &u.not_restorable {
                    rows.push([
                        t("not restorable", "geri getirilemez").to_owned(),
                        self.short(&n.path),
                        n.reason.clone(),
                    ]);
                }
                for n in &u.failed {
                    rows.push([
                        t("FAILED", "BAŞARISIZ").to_owned(),
                        self.short(&n.path),
                        n.reason.clone(),
                    ]);
                }
                table(
                    ui,
                    "undo",
                    [
                        t("Result", "Sonuç"),
                        t("File", "Dosya"),
                        t("Details", "Ayrıntı"),
                    ],
                    &rows,
                );
            }
        }
    }
}

fn table<const N: usize>(ui: &mut egui::Ui, id: &str, headers: [&str; N], rows: &[[String; N]]) {
    if rows.is_empty() {
        ui.label("—");
        return;
    }
    egui::ScrollArea::both()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new(id)
                .striped(true)
                .num_columns(N)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    for h in headers {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for row in rows {
                        for cell in row {
                            ui.label(cell);
                        }
                        ui.end_row();
                    }
                });
        });
}

fn kind_label(k: FileKind, lang: Lang) -> &'static str {
    match (k, lang) {
        (FileKind::Images, Lang::En) => "images",
        (FileKind::Images, Lang::Tr) => "görseller",
        (FileKind::Documents, Lang::En) => "documents",
        (FileKind::Documents, Lang::Tr) => "belgeler",
        (FileKind::Archives, Lang::En) => "archives",
        (FileKind::Archives, Lang::Tr) => "arşivler",
        (FileKind::Installers, Lang::En) => "installers",
        (FileKind::Installers, Lang::Tr) => "kurulum dosyaları",
        (FileKind::Audio, Lang::En) => "audio",
        (FileKind::Audio, Lang::Tr) => "ses",
        (FileKind::Video, Lang::En) => "video",
        (FileKind::Video, Lang::Tr) => "video",
    }
}

fn action_label(a: ActionKind, lang: Lang) -> &'static str {
    match (a, lang) {
        (ActionKind::Move, Lang::En) => "move",
        (ActionKind::Move, Lang::Tr) => "taşı",
        (ActionKind::Copy, Lang::En) => "copy",
        (ActionKind::Copy, Lang::Tr) => "kopyala",
        (ActionKind::Rename, Lang::En) => "rename",
        (ActionKind::Rename, Lang::Tr) => "yeniden adlandır",
        (ActionKind::Trash, Lang::En) => "move to trash",
        (ActionKind::Trash, Lang::Tr) => "çöp kutusuna at",
        (ActionKind::Delete, Lang::En) => "delete permanently",
        (ActionKind::Delete, Lang::Tr) => "kalıcı olarak sil",
        (ActionKind::Skip, Lang::En) => "skip (leave alone)",
        (ActionKind::Skip, Lang::Tr) => "atla (dokunma)",
    }
}

fn conflict_label(c: ConflictPolicy, lang: Lang) -> &'static str {
    match (c, lang) {
        (ConflictPolicy::Rename, Lang::En) => "add a number: name (1).ext",
        (ConflictPolicy::Rename, Lang::Tr) => "numara ekle: ad (1).uzantı",
        (ConflictPolicy::Skip, Lang::En) => "skip the file",
        (ConflictPolicy::Skip, Lang::Tr) => "dosyayı atla",
        (ConflictPolicy::Overwrite, Lang::En) => "overwrite (old file → trash)",
        (ConflictPolicy::Overwrite, Lang::Tr) => "üzerine yaz (eski dosya → çöp)",
    }
}

fn dirs_home() -> Option<PathBuf> {
    use neatly_core::Environment;
    neatly_core::SystemEnvironment.home_dir()
}

impl eframe::App for App {
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_task();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(4.0);
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            let (level, text) = &self.status;
            let color = match level {
                Level::Info => ui.visuals().text_color(),
                Level::Ok => Color32::from_rgb(40, 150, 70),
                Level::Error => Color32::from_rgb(200, 60, 60),
            };
            ui.horizontal(|ui| {
                if self.busy {
                    ui.spinner();
                }
                ui.colored_label(color, text);
            });
        });
        egui::Panel::left("rules")
            .resizable(true)
            .default_size(220.0)
            .show(ui, |ui| {
                self.rule_list(ui);
            });
        egui::Panel::right("form")
            .resizable(true)
            .default_size(420.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("form_scroll")
                    .show(ui, |ui| {
                        self.rule_form(ui);
                    });
            });
        egui::CentralPanel::default().show(ui, |ui| {
            self.results(ui);
        });

        if self.confirm_run {
            let ctx = ui.ctx().clone();
            let lang = self.lang;
            let t = |en: &'static str, tr: &'static str| if lang == Lang::En { en } else { tr };
            let mut decision = None;
            egui::Modal::new(egui::Id::unique("confirm_run")).show(&ctx, |ui| {
                ui.heading(t("Apply the rules now?", "Kurallar şimdi uygulansın mı?"));
                ui.label(t(
                    "Files will be moved, copied, renamed or sent to the trash as the rules say. Moves and renames can be undone with \"Undo last run\".",
                    "Dosyalar kurallara göre taşınacak, kopyalanacak, yeniden adlandırılacak veya çöp kutusuna atılacak. Taşıma ve yeniden adlandırmalar \"Son çalıştırmayı geri al\" ile geri alınabilir.",
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new(t("Run", "Çalıştır")).strong()).clicked() {
                        decision = Some(true);
                    }
                    if ui.button(t("Cancel", "Vazgeç")).clicked() {
                        decision = Some(false);
                    }
                });
            });
            if let Some(go) = decision {
                self.confirm_run = false;
                if go {
                    self.start_run(&ctx);
                }
            }
        }
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("neatly")
            .with_inner_size([1180.0, 720.0])
            .with_min_inner_size([760.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "neatly",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_fonts(fonts());
            Ok(Box::new(App::new()))
        }),
    )
}

/// The default proportional font has no arrows (`▲ ▼ →`); the bundled monospace one does.
fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        family.push("Hack".to_owned());
    }
    fonts
}
