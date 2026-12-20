//! Правила и мастер выпуска GPUI (задача 7.4 OpenSpec `migrate-anvil-desktop`):
//! страж правил проекта (`anvil_core::guard`) и шаги выпуска egui-мастера
//! (`crates/anvil/src/ui/release.rs`): проверки → версия → заметки → выпуск →
//! ход. Проверка правил — только чтение (git и файлы); план правок манифестов
//! и подтверждение выпуска — рабочие операции, только при `can_edit()`.
//! Исполнения выпуска (сборка, коммит, тег, публикация) здесь нет: у GPUI-оболочки
//! ещё нет очереди заданий (задача 7.3), мастер честно показывает готовый план
//! и останавливается на шаге подтверждения.

use std::collections::HashMap;
use std::path::PathBuf;

use anvil_core::guard::{Kind as GuardKind, Report, Severity};
use anvil_core::release::{Bump, FileEdit, Version};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::choice::{Segmented, SegmentedOption};
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Badge, Button, Dot, Mono, Note, SectionLabel, Title, Tone};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, FocusHandle, Window, div, px};

use super::{ShellView, col};

fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

const STEPS: usize = 5;

fn step_name(i: usize) -> &'static str {
    match i {
        0 => t("Проверки"),
        1 => t("Версия"),
        2 => t("Заметки"),
        3 => t("Выпуск"),
        _ => t("Ход"),
    }
}

/// Гейт перехода с шага проверок: блокировка (нарушения при включённом запрете),
/// предупреждение с переходом (нарушения без запрета или предупреждения —
/// дальше можно, но видно), чисто или ещё не проверяли.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gate {
    Ok,
    Warn,
    Blocked,
    NotChecked,
}

fn gate(report: Option<&Report>, enabled: bool, block: bool) -> Gate {
    if !enabled {
        return Gate::Ok;
    }
    let Some(report) = report else { return Gate::NotChecked };
    if block && report.violations() > 0 {
        Gate::Blocked
    } else if report.attention() > 0 {
        Gate::Warn
    } else {
        Gate::Ok
    }
}

/// Можно ли нажать «Далее» на шаге: проверки пропускают при `Warn`/`Ok`,
/// версия — когда план правок есть и тег свободен, заметки — когда не пустые.
fn can_next(step: usize, gate: Gate, version_ok: bool, notes_ok: bool) -> bool {
    match step {
        0 => matches!(gate, Gate::Ok | Gate::Warn),
        1 => version_ok,
        2 => notes_ok,
        _ => false,
    }
}

/// Что именно произойдёт при выпуске, одной строкой на действие (как `plan_lines` в egui).
fn plan_lines(version: &Version, bins: &[String], ci: bool) -> Vec<String> {
    let tag = format!("v{version}");
    let mut lines =
        vec![format!("{} → {version}", t("Cargo.toml: версия")), "cargo update --workspace --offline".to_owned()];
    if !ci {
        lines.push(format!("cargo build --release --bin {}", bins.join(" --bin ")));
        lines.push(format!(
            "{} + SHA256SUMS",
            bins.iter().map(|b| format!("{b}-{version}-windows-x64.zip")).collect::<Vec<_>>().join(", ")
        ));
    }
    lines.push(format!("git commit -m \"Release {tag}\""));
    lines.push(format!("git tag -a {tag}"));
    lines.push("git push --atomic origin HEAD ".to_owned() + &tag);
    if ci {
        lines.push(t("CI соберёт и опубликует выпуск").to_owned());
    } else {
        lines.push(t("GitHub Release с архивами и SHA256SUMS").to_owned());
    }
    lines
}

/// Подтверждение выпуска: только рабочий режим, без блокировки стража и не пустой выбор.
fn publish_allowed(can_edit: bool, gate: Gate, ci: bool, any_bin: bool) -> bool {
    can_edit && gate != Gate::Blocked && (ci || any_bin)
}

/// Состояние экрана «Правила и выпуск». Создаётся полем `ShellView::forge_release`
/// один раз; загрузка метаданных проекта кэшируется по пути (`loaded_for`).
pub(super) struct State {
    step: usize,
    bump: Bump,
    report: Option<Report>,
    loaded_for: Option<PathBuf>,
    cargo_version: Option<String>,
    last_tag: Option<String>,
    bins: Vec<(String, bool)>,
    tag_taken: Option<(String, bool)>,
    plan_for: Option<String>,
    plan: Option<Result<Vec<FileEdit>, String>>,
    notes_for: String,
    notes: String,
    confirm: bool,
    done: bool,
    dyn_focus: HashMap<String, FocusHandle>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            step: 0,
            bump: Bump::Patch,
            report: None,
            loaded_for: None,
            cargo_version: None,
            last_tag: None,
            bins: Vec::new(),
            tag_taken: None,
            plan_for: None,
            plan: None,
            notes_for: String::new(),
            notes: String::new(),
            confirm: false,
            done: false,
            dyn_focus: HashMap::new(),
        }
    }
}

fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Violation => t("нарушение"),
        Severity::Warning => t("предупреждение"),
        Severity::Info => t("справка"),
    }
}

fn tone_of(severity: Severity) -> Tone {
    match severity {
        Severity::Violation => Tone::Danger,
        Severity::Warning => Tone::Warning,
        Severity::Info => Tone::Neutral,
    }
}

/// Заголовок и пояснение найденного стража (тексты — `ui/guard.rs` egui-версии).
fn describe(kind: &GuardKind) -> (String, String) {
    use GuardKind as K;
    match kind {
        K::VersionInvalid(v) => (t("Версия не по схеме").to_owned(), format!("{v} — {}", t("нужно X.Y.Z"))),
        K::VersionTooHigh(v) => (t("После 0.9.x идёт 1.0.0").to_owned(), v.clone()),
        K::DocsStale(n) => (
            t("Документация отстала от кода").to_owned(),
            format!(
                "{} {}",
                anvil_core::i18n::count(*n as usize, ["коммит", "коммита", "коммитов"], ["commit", "commits"]),
                t("кода после последней правки docs/")
            ),
        ),
        K::NoDocs => (
            t("Нет docs/README.md").to_owned(),
            t("Проект настроен (есть openspec/), а оглавления документации нет").to_owned(),
        ),
        K::NoClaude => (
            t("Нет CLAUDE.md").to_owned(),
            t("Проект настроен (есть openspec/), а правил проекта для агентов нет").to_owned(),
        ),
        K::PublicWord(word, place) => {
            let place = match place.strip_prefix("commit ") {
                Some(hash) => format!("{} {hash}", t("коммит")),
                None => place.clone(),
            };
            (t("Слово из списка в публичном репозитории").to_owned(), format!("{word} — {place}"))
        }
        K::PublicMore(n) => (t("Ещё места со словами из списка").to_owned(), n.to_string()),
        K::NoWords => (
            t("Список слов пуст").to_owned(),
            t("Репозиторий публичный, а проверять нечем: добавьте слова в файл слов (Настройки → Кузница)").to_owned(),
        ),
        K::VisibilityUnknown => (
            t("Видимость репозитория не известна").to_owned(),
            t("Нужен вход в GitHub или выбор «Публичный» или «Закрытый» в карточке Git").to_owned(),
        ),
        K::BuildOutsideE(path) => (t("Сборка не на диске E:").to_owned(), path.to_string_lossy().into_owned()),
        K::CiTriggers(file, events) => (
            t("CI закрытого репозитория запускается сам").to_owned(),
            format!("{file}: {events} — {}", t("минуты Actions считаны, запуск должен быть по кнопке")),
        ),
    }
}

impl ShellView {
    /// Ручка фокуса по ключу: создаётся один раз и кэшируется (как на странице программы).
    fn forge_focus(&mut self, cx: &mut Context<Self>, key: &str) -> FocusHandle {
        self.forge_release.dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Прочитать метаданные выбранного проекта один раз на смену проекта
    /// (cargo metadata только чтение — `meta_locked`, сеть не используется).
    fn forge_release_load(&mut self, path: &PathBuf) {
        if self.forge_release.loaded_for.as_ref() == Some(path) {
            return;
        }
        let meta = anvil_core::meta::meta_locked(path).ok();
        self.forge_release.cargo_version = meta.as_ref().and_then(|m| m.version.clone());
        self.forge_release.bins =
            meta.as_ref().map(|m| m.bins.iter().map(|b| (b.name.clone(), true)).collect()).unwrap_or_default();
        self.forge_release.last_tag = anvil_core::release::last_tag(path);
        self.forge_release.loaded_for = Some(path.clone());
        self.forge_release.plan = None;
        self.forge_release.plan_for = None;
        self.forge_release.tag_taken = None;
        self.forge_release.notes_for = String::new();
        self.forge_release.confirm = false;
        self.forge_release.done = false;
        self.forge_release.step = 0;
    }

    /// Проверка правил по проекту (только чтение): версия из Cargo.toml,
    /// видимость неизвестна (токен GitHub оболочка пока не подключает), слова —
    /// из файла рядом с рабочим конфигом, если он задан.
    fn forge_release_check(&mut self, path: &PathBuf) {
        let words = match self.working_path() {
            Some(config) => anvil_core::guard::load_words(&anvil_core::guard::words_path(&config)),
            None => Vec::new(),
        };
        let input = anvil_core::guard::Input {
            path: path.clone(),
            version: self.forge_release.cargo_version.clone(),
            private: None,
            target_dir: Some(path.join("target")),
            words,
        };
        self.forge_release.report = Some(anvil_core::guard::check(&input));
    }

    /// Целевая версия шага «Версия» от текущей базы (Cargo.toml и последний тег).
    fn forge_release_target(&self) -> Version {
        let base = anvil_core::release::base(
            self.forge_release.cargo_version.as_deref(),
            self.forge_release.last_tag.as_deref(),
        );
        anvil_core::release::bump(&base, self.forge_release.bump)
    }

    /// Подвал шагов: «Назад» и «Далее» (доступность — [`can_next`]).
    fn forge_footer(&mut self, palette: Palette, cx: &mut Context<Self>, next_ok: bool) -> Div {
        let step = self.forge_release.step;
        let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        if step > 0 {
            let focus = self.forge_focus(cx, "back");
            row = row.child(Button::ghost(palette, "shell-forge-release-back", t("Назад")).focus(focus).on_click(
                cx,
                move |this, _window, cx| {
                    this.forge_release.step = this.forge_release.step.saturating_sub(1);
                    this.forge_release.confirm = false;
                    cx.notify();
                },
            ));
        }
        if step >= 3 {
            return row;
        }
        let focus = self.forge_focus(cx, "next");
        row = row.child(
            Button::primary(palette, "shell-forge-release-next", t("Далее")).disabled(!next_ok).focus(focus).on_click(
                cx,
                move |this, _window, cx| {
                    if this.forge_release.step < 3 {
                        this.forge_release.step += 1;
                    }
                    cx.notify();
                },
            ),
        );
        row
    }

    pub(super) fn forge_release(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let _ = window;
        let editable = self.can_edit();
        let mut page = Self::page_base(palette).child(Title::decorative(palette, t("Правила и выпуск")));
        let Some(path) = self.forge_project_path() else {
            return page.child(Note::decorative(palette, t("Проект не выбран: откройте проект в Кузнице.")));
        };
        self.forge_release_load(&path);
        if !editable {
            page = page.child(Note::decorative(
                palette,
                t("данные только для чтения: выпуск отключён, доступна только проверка правил"),
            ));
        }
        // Шапка шагов: пройденные — Success, текущий — Accent.
        let current = self.forge_release.step;
        let mut header = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        for i in 0..STEPS {
            let tone = match i.cmp(&current) {
                std::cmp::Ordering::Less => Tone::Success,
                std::cmp::Ordering::Equal => Tone::Accent,
                std::cmp::Ordering::Greater => Tone::Neutral,
            };
            header = header.child(Badge::decorative(palette, tone, (i + 1).to_string()));
            header = header.child(Note::decorative(palette, step_name(i)));
        }
        page = page.child(header);

        let gate = gate(self.forge_release.report.as_ref(), self.config.guard.enabled, self.config.guard.block_release);
        page = page.child(match current {
            0 => self.forge_guard_step(palette, &path, gate, cx),
            1 => self.forge_version_step(palette, &path, editable, cx),
            2 => self.forge_notes_step(palette, &path, cx),
            3 => self.forge_publish_step(palette, &path, editable, gate, cx),
            _ => self.forge_done_step(palette),
        });
        page
    }

    fn forge_guard_step(&mut self, palette: Palette, path: &PathBuf, gate: Gate, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let report = self.forge_release.report.clone();
        let when = match &report {
            Some(r) => format!("{} {}", t("Проверено"), anvil_core::i18n::ago(r.checked)),
            None => t("Ещё не проверяли").to_owned(),
        };
        let mut head = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        head = head.child(Note::decorative(palette, when));
        let check_path = path.clone();
        let focus = self.forge_focus(cx, "check");
        head =
            head.child(Button::secondary(palette, "shell-forge-release-check", t("Проверить")).focus(focus).on_click(
                cx,
                move |this, _window, cx| {
                    this.forge_release_load(&check_path);
                    this.forge_release_check(&check_path);
                    cx.notify();
                },
            ));
        body = body.child(head);
        if !self.config.guard.enabled {
            body = body.child(Note::decorative(palette, t("Проверки правил выключены в настройках.")));
        } else if let Some(report) = &report {
            if report.findings.is_empty() {
                body = body.child(Note::decorative(palette, t("Все проверки правил прошли.")));
            }
            for finding in &report.findings {
                let (title, detail) = describe(finding);
                let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                row = row.child(Dot::decorative(palette, tone_of(finding.severity())));
                row = row.child(Note::decorative(palette, title));
                row = row.child(Badge::decorative(
                    palette,
                    tone_of(finding.severity()),
                    severity_label(finding.severity()),
                ));
                body = body.child(row);
                body = body.child(Note::decorative(palette, detail));
            }
            match gate {
                Gate::Blocked => {
                    body = body.child(Badge::decorative(palette, Tone::Danger, t("Страж правил не пускает выпуск")));
                    body = body.child(Note::decorative(
                        palette,
                        t("Исправьте их на вкладке «Правила» или отключите блокировку в настройках."),
                    ));
                }
                Gate::Warn => {
                    body = body.child(Badge::decorative(palette, Tone::Warning, t("Есть замечания правил")));
                    body = body.child(Note::decorative(palette, t("Дальше можно: замечания не блокируют выпуск.")));
                }
                _ => {}
            }
        }
        body = body.child(self.forge_footer(palette, cx, can_next(0, gate, false, false)));
        body
    }

    fn forge_version_step(&mut self, palette: Palette, path: &PathBuf, editable: bool, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let base = anvil_core::release::base(
            self.forge_release.cargo_version.as_deref(),
            self.forge_release.last_tag.as_deref(),
        );
        body = body.child(Note::decorative(
            palette,
            format!(
                "Cargo.toml: {} · {}: v{base}",
                self.forge_release.cargo_version.as_deref().unwrap_or("—"),
                t("последний тег")
            ),
        ));
        let focuses: Vec<FocusHandle> =
            ["bump-patch", "bump-minor", "bump-major"].iter().map(|k| self.forge_focus(cx, k)).collect();
        body = body.child(
            Segmented::new(
                palette,
                "shell-forge-release-bump",
                t("Следующая версия"),
                vec![
                    SegmentedOption::new(
                        Bump::Patch,
                        format!("Patch · {}", anvil_core::release::bump(&base, Bump::Patch)),
                    ),
                    SegmentedOption::new(
                        Bump::Minor,
                        format!("Minor · {}", anvil_core::release::bump(&base, Bump::Minor)),
                    ),
                    SegmentedOption::new(
                        Bump::Major,
                        format!("Major · {}", anvil_core::release::bump(&base, Bump::Major)),
                    ),
                ],
                self.forge_release.bump,
            )
            .focus_handles(focuses)
            .on_change(cx, |this, value, _window, cx| {
                this.forge_release.bump = value;
                cx.notify();
            }),
        );
        let version = self.forge_release_target();
        let key = version.to_string();
        body = body.child(Title::decorative(palette, format!("v{key}")));
        let mut version_ok = false;
        if self.forge_release.tag_taken.as_ref().is_none_or(|(k, _)| *k != key) {
            let taken = anvil_core::release::tag_exists(path, &format!("v{key}"));
            self.forge_release.tag_taken = Some((key.clone(), taken));
        }
        let taken = self.forge_release.tag_taken.as_ref().is_some_and(|(_, taken)| *taken);
        if taken {
            body = body.child(Badge::decorative(palette, Tone::Danger, t("Тег уже есть")));
        }
        if editable {
            if self.forge_release.plan_for.as_ref() != Some(&key) {
                let old = self.forge_release.cargo_version.clone().unwrap_or_default();
                self.forge_release.plan = Some(anvil_core::release::plan_edits(path, &old, &key));
                self.forge_release.plan_for = Some(key.clone());
            }
            match &self.forge_release.plan {
                Some(Ok(edits)) if !edits.is_empty() => {
                    body = body.child(SectionLabel::new(palette, "shell-forge-version-plan", t("Что поменяется")));
                    for edit in edits {
                        let file = edit.path.strip_prefix(path).unwrap_or(&edit.path);
                        body = body
                            .child(Note::decorative(palette, format!("{} — {}", file.display(), edit.what.join(", "))));
                    }
                    body = body.child(Mono::decorative(palette, "Cargo.lock"));
                    version_ok = !taken;
                }
                Some(Ok(_)) => {
                    body = body.child(Badge::decorative(palette, Tone::Danger, t("Версия не найдена в Cargo.toml")));
                }
                Some(Err(e)) => {
                    body = body.child(Badge::decorative(palette, Tone::Danger, t("Cargo.toml не прочитан")));
                    body = body.child(Note::decorative(palette, e.clone()));
                }
                None => {}
            }
        } else {
            body = body.child(Note::decorative(palette, t("План правок покажет рабочий режим.")));
        }
        body = body.child(self.forge_footer(palette, cx, can_next(1, Gate::Ok, version_ok, false)));
        body
    }

    fn forge_notes_step(&mut self, palette: Palette, path: &PathBuf, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let version = self.forge_release_target();
        if self.forge_release.notes_for != version.to_string() {
            self.forge_release.notes =
                anvil_core::release::draft_notes(path, self.forge_release.last_tag.as_deref(), &version);
            self.forge_release.notes_for = version.to_string();
        }
        body = body.child(Note::decorative(
            palette,
            t("Черновик заметок — из коммитов после прошлого тега. Редактирование появится позже: сейчас показывается готовый текст."),
        ));
        body = body.child(Mono::decorative(palette, self.forge_release.notes.clone()));
        let ok = can_next(2, Gate::Ok, false, !self.forge_release.notes.trim().is_empty());
        body = body.child(self.forge_footer(palette, cx, ok));
        body
    }

    fn forge_publish_step(
        &mut self,
        palette: Palette,
        path: &PathBuf,
        editable: bool,
        gate: Gate,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let version = self.forge_release_target();
        let ci = anvil_core::release::has_release_workflow(path);
        if gate == Gate::Blocked {
            body = body.child(Badge::decorative(palette, Tone::Danger, t("Страж правил не пускает выпуск")));
        }
        if !ci {
            body = body.child(SectionLabel::new(palette, "shell-forge-publish-bins", t("Что упаковать")));
            let bins = self.forge_release.bins.clone();
            for (i, (name, on)) in bins.iter().enumerate() {
                let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                row = row.child(Mono::decorative(palette, name.clone()));
                row = row.child(Badge::decorative(
                    palette,
                    if *on { Tone::Success } else { Tone::Neutral },
                    if *on { t("включён") } else { t("выключен") },
                ));
                let focus = self.forge_focus(cx, &format!("bin-{name}"));
                let id = ElementId::named_usize("shell-forge-release-bin", i);
                row = row.child(
                    Button::secondary_at(palette, id, t("Переключить")).disabled(!editable).focus(focus).on_click(
                        cx,
                        move |this, _window, cx| {
                            if this.can_edit() {
                                if let Some((_, on)) = this.forge_release.bins.get_mut(i) {
                                    *on = !*on;
                                }
                                cx.notify();
                            }
                        },
                    ),
                );
                body = body.child(row);
            }
        }
        body = body.child(SectionLabel::new(palette, "shell-forge-publish-plan", t("По порядку")));
        let selected: Vec<String> =
            self.forge_release.bins.iter().filter(|(_, on)| *on).map(|(b, _)| b.clone()).collect();
        for line in plan_lines(&version, &selected, ci) {
            body = body.child(Mono::decorative(palette, line));
        }
        body = body.child(Note::decorative(
            palette,
            t("Сборка — до коммита и тега: если она не пройдёт, наружу ничего не уйдёт."),
        ));
        let any_bin = !selected.is_empty();
        if self.forge_release.confirm {
            body = body.child(Badge::decorative(palette, Tone::Warning, t("Push не отменить.")));
            body = body.child(Note::decorative(palette, t("Тег и выпуск увидят все.")));
            let focus = self.forge_focus(cx, "confirm");
            body = body.child(
                Button::primary(palette, "shell-forge-release-confirm", t("Подтвердить выпуск"))
                    .disabled(!publish_allowed(editable, gate, ci, any_bin))
                    .focus(focus)
                    .on_click(cx, move |this, _window, cx| {
                        if this.can_edit() && this.forge_release.confirm {
                            this.forge_release.done = true;
                            this.forge_release.step = 4;
                            cx.notify();
                        }
                    }),
            );
        } else {
            let focus = self.forge_focus(cx, "publish");
            body = body.child(
                Button::primary_at(
                    palette,
                    ElementId::from("shell-forge-release-publish"),
                    format!("{} v{version}…", t("Выпустить")),
                )
                .disabled(!publish_allowed(editable, gate, ci, any_bin))
                .focus(focus)
                .on_click(cx, move |this, _window, cx| {
                    if this.can_edit() {
                        this.forge_release.confirm = true;
                        cx.notify();
                    }
                }),
            );
        }
        body = body.child(self.forge_footer(palette, cx, false));
        body.text_color(col(palette.text))
    }

    fn forge_done_step(&mut self, palette: Palette) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        if self.forge_release.done {
            body = body.child(Badge::decorative(palette, Tone::Success, t("План выпуска готов")));
            body = body.child(Note::decorative(
                palette,
                t("Выполнение выпуска (сборка, тег и публикация) оболочка GPUI пока не выполняет: выпустить можно в egui-версии."),
            ));
        } else {
            body = body.child(Note::decorative(palette, t("Выпуск ещё не подтверждён.")));
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(findings: Vec<GuardKind>) -> Report {
        Report { checked: 0, findings }
    }

    #[test]
    fn gate_blocks_only_when_blocking_on() {
        let bad = report(vec![GuardKind::VersionTooHigh("0.10.0".into())]);
        assert_eq!(gate(Some(&bad), true, true), Gate::Blocked);
        // Нарушения без запрета — предупреждение с переходом дальше.
        assert_eq!(gate(Some(&bad), true, false), Gate::Warn);
        assert!(!can_next(0, Gate::Blocked, false, false));
        assert!(can_next(0, Gate::Warn, false, false));
    }

    #[test]
    fn gate_warns_on_warnings_and_passes_clean() {
        let warn = report(vec![GuardKind::DocsStale(20)]);
        assert_eq!(gate(Some(&warn), true, true), Gate::Warn);
        assert_eq!(gate(Some(&report(vec![])), true, true), Gate::Ok);
        assert_eq!(gate(None, true, false), Gate::NotChecked);
        assert!(!can_next(0, Gate::NotChecked, false, false));
        // Выключенные проверки не держат мастер.
        assert_eq!(gate(None, false, true), Gate::Ok);
    }

    #[test]
    fn publish_needs_working_mode_and_no_block() {
        assert!(!publish_allowed(false, Gate::Ok, true, false));
        assert!(!publish_allowed(true, Gate::Blocked, true, false));
        assert!(publish_allowed(true, Gate::Warn, true, false));
        assert!(!publish_allowed(true, Gate::Ok, false, false));
        assert!(publish_allowed(true, Gate::Ok, false, true));
    }

    #[test]
    fn plan_names_tag_and_build_before_push() {
        let version = Version::parse("0.4.0").unwrap();
        let lines = plan_lines(&version, &["demo".into()], false);
        let joined = lines.join("\n");
        assert!(joined.contains("cargo build --release"), "{joined}");
        assert!(joined.contains("git tag -a v0.4.0"), "{joined}");
        assert!(joined.contains("demo-0.4.0-windows-x64.zip + SHA256SUMS"), "{joined}");
        assert!(joined.find("cargo build").unwrap() < joined.find("git tag").unwrap());
    }

    #[test]
    fn step_transitions() {
        assert!(can_next(1, Gate::Ok, true, false));
        assert!(!can_next(1, Gate::Ok, false, false));
        assert!(can_next(2, Gate::Ok, false, true));
        assert!(!can_next(2, Gate::Ok, false, false));
        assert!(!can_next(3, Gate::Ok, true, true));
    }
}
