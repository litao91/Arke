// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! File and audit commands shared by the palette and the pane toolbar. A dialog keeps the
//! paths it opened on. A plan is invalidated whenever an option or field changes.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use gpui::{
    App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding,
    Subscription, Window, actions, prelude::*,
};
use rust_i18n::t;

use crate::explorer::spawn_thread;
use crate::shell::{FileOp, Shell};
use crate::text_input::{InputEvent, TextInput};
use work::{Plan, Request, Tags};

mod display;
mod work;

actions!(
    file_tools,
    [
        CloseFileTool,
        PreviewFileTool,
        PreviousToolPage,
        NextToolPage
    ]
);

const CONTEXT: &str = "FileTool";
// Literal file name prefixes from the audit template. The first is the default.
const INDEX_PREFIXES: &str = include_str!("../assets/audit-prefixes.txt");

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", CloseFileTool, Some(CONTEXT)),
        KeyBinding::new("enter", PreviewFileTool, Some(CONTEXT)),
        KeyBinding::new("pageup", PreviousToolPage, Some(CONTEXT)),
        KeyBinding::new("pagedown", NextToolPage, Some(CONTEXT)),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tool {
    All,
    Sync,
    Rename,
    Duplicates,
    Collect,
    Organize,
    Directory,
    Locks,
    Word,
    Excel,
    Names,
    Folders,
    Inventory,
    Index,
    Checksums,
    Tags,
}

impl Tool {
    fn title(self) -> String {
        match self {
            Self::All => t!("cmd.file_tools"),
            Self::Sync => t!("cmd.sync_files"),
            Self::Rename => t!("cmd.rename_rules"),
            Self::Duplicates => t!("cmd.find_duplicates"),
            Self::Collect => t!("cmd.collect_files"),
            Self::Organize => t!("cmd.organize_files"),
            Self::Directory => t!("cmd.export_directory"),
            Self::Locks => t!("cmd.file_users"),
            Self::Word => t!("cmd.new_word"),
            Self::Excel => t!("cmd.new_excel"),
            Self::Names => t!("cmd.copy_names"),
            Self::Folders => t!("cmd.audit_folders"),
            Self::Inventory => t!("cmd.audit_inventory"),
            Self::Index => t!("cmd.audit_index"),
            Self::Checksums => t!("cmd.verify_checksums"),
            Self::Tags => t!("cmd.summarize_tags"),
        }
        .into_owned()
    }

    fn fields(self, folder: &Path) -> Vec<(String, String)> {
        let blank = String::new;
        match self {
            Self::Rename => vec![
                (t!("tools.prefix").into_owned(), blank()),
                (t!("tools.find").into_owned(), blank()),
                (t!("tools.replace").into_owned(), blank()),
                (t!("tools.suffix").into_owned(), blank()),
            ],
            Self::Index => vec![
                (
                    t!("tools.prefix").into_owned(),
                    INDEX_PREFIXES.lines().next().unwrap_or_default().into(),
                ),
                (t!("tools.start").into_owned(), "1".into()),
                (t!("tools.digits").into_owned(), "2".into()),
                (t!("tools.separator").into_owned(), "_".into()),
            ],
            Self::Collect => vec![
                (
                    t!("tools.destination").into_owned(),
                    folder
                        .join(t!("tools.collected").as_ref())
                        .display()
                        .to_string(),
                ),
                (t!("tools.extensions").into_owned(), blank()),
            ],
            Self::Folders => vec![(t!("tools.project").into_owned(), blank())],
            Self::Checksums => vec![(t!("tools.expected").into_owned(), blank())],
            Self::Word | Self::Excel => vec![(t!("col.name").into_owned(), self.title())],
            _ => Vec::new(),
        }
    }

    fn options(self) -> Vec<String> {
        match self {
            Self::Rename => vec![t!("tools.date"), t!("tools.sequence")],
            Self::Index => vec![t!("tools.date")],
            Self::Sync => vec![t!("tools.reverse"), t!("tools.include_newer")],
            Self::Directory | Self::Duplicates => vec![t!("tools.recursive")],
            Self::Inventory => vec![t!("tools.recursive"), t!("tools.include_hash")],
            _ => Vec::new(),
        }
        .into_iter()
        .map(std::borrow::Cow::into_owned)
        .collect()
    }

    fn needs_selection(self) -> bool {
        matches!(
            self,
            Self::Rename | Self::Index | Self::Checksums | Self::Names
        )
    }
}

pub(crate) enum ToolEvent {
    Close,
    Run(Vec<FileOp>),
    Recycle(Vec<PathBuf>),
    Changed {
        made: Vec<PathBuf>,
        problem: Option<String>,
    },
}

impl ToolEvent {
    fn created(path: &Path) -> Self {
        Self::Changed {
            made: vec![path.to_path_buf()],
            problem: None,
        }
    }
}

struct Field {
    label: String,
    input: Entity<TextInput>,
    _events: Subscription,
}

pub(crate) struct FileToolDialog {
    tool: Tool,
    focus: FocusHandle,
    shell: Arc<dyn Shell>,
    folder: PathBuf,
    pair: Option<[PathBuf; 2]>,
    selected: Vec<(PathBuf, bool)>,
    fields: Vec<Field>,
    flags: [bool; 2],
    busy: Option<Arc<AtomicBool>>,
    plan: Option<Arc<Plan>>,
    scroll: gpui::UniformListScrollHandle,
    scrollbar: crate::scrollbar::ScrollbarDrag,
    checked: BTreeSet<usize>,
    problem: Option<String>,
}

impl EventEmitter<ToolEvent> for FileToolDialog {}

impl Focusable for FileToolDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Drop for FileToolDialog {
    fn drop(&mut self) {
        if let Some(cancel) = &self.busy {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl FileToolDialog {
    pub(crate) fn new(
        tool: Tool,
        shell: Arc<dyn Shell>,
        folder: PathBuf,
        selected: Vec<(PathBuf, bool)>,
        pair: Option<[PathBuf; 2]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut dialog = Self {
            tool,
            focus: cx.focus_handle(),
            shell,
            folder,
            pair,
            selected,
            fields: Vec::new(),
            flags: [false; 2],
            busy: None,
            plan: None,
            scroll: gpui::UniformListScrollHandle::new(),
            scrollbar: crate::scrollbar::ScrollbarDrag::default(),
            checked: BTreeSet::new(),
            problem: None,
        };
        dialog.choose(tool, window, cx);
        dialog
    }

    fn choose(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.tool = tool;
        self.reset(cx);
        self.flags = [tool == Tool::Duplicates, false];
        self.fields = tool
            .fields(&self.folder)
            .into_iter()
            .map(|(label, text)| {
                let input = cx.new(|cx| {
                    let mut field = TextInput::new("", cx);
                    field.set_text(text, cx);
                    field
                });
                let events = cx.subscribe(&input, |this, _, event: &InputEvent, cx| match event {
                    InputEvent::Changed => this.reset(cx),
                    InputEvent::Cancel => this.close(cx),
                    // Enter in an input only prepares a preview. Applying a batch is explicit.
                    InputEvent::Confirm => this.preview(cx),
                });
                Field {
                    label,
                    input,
                    _events: events,
                }
            })
            .collect();
        let focus = self
            .fields
            .first()
            .map_or_else(|| self.focus.clone(), |f| f.input.focus_handle(cx));
        window.focus(&focus, cx);
        if let Some(message) = self.unavailable() {
            self.problem = Some(message);
        } else if self.tool != Tool::All && self.fields.is_empty() && self.tool.options().is_empty()
        {
            self.preview(cx);
        }
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        if self.plan.take().is_some() {
            self.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
        }
        self.checked.clear();
        self.problem = None;
        cx.notify();
    }

    /// A single highlighted folder scopes collection. Use the type from the listing
    /// snapshot so drawing the form never has to ask the filesystem.
    fn source_folder(&self) -> &Path {
        if self.tool == Tool::Collect
            && let [(path, true)] = self.selected.as_slice()
        {
            path
        } else {
            &self.folder
        }
    }

    fn unavailable(&self) -> Option<String> {
        if self.tool.needs_selection() && self.selected.is_empty() {
            Some(t!("tools.select").into_owned())
        } else if self.tool == Tool::Sync && self.pair.is_none() {
            Some(t!("tools.need_pair").into_owned())
        } else if self.folder.as_os_str().is_empty() {
            Some(t!("tools.folder").into_owned())
        } else {
            None
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(cancel) = &self.busy {
            cancel.store(true, Ordering::Relaxed);
            cx.notify();
        } else {
            cx.emit(ToolEvent::Close);
        }
    }

    fn tags(&self, cx: &App) -> Tags {
        let mut tagged = Tags::new();
        if !matches!(self.tool, Tool::Tags | Tool::Inventory) {
            return tagged;
        }
        let Some(store) = crate::tags::TagStore::try_global(cx) else {
            return tagged;
        };
        let labels = crate::tags::tags(cx);
        for (_, item) in store.read(cx).items().iter() {
            if !item.gone && item.path.starts_with(&self.folder) {
                let names: Vec<_> = labels
                    .iter()
                    .filter(|t| item.tags.contains(&t.id))
                    .map(|t| t.name.clone())
                    .collect();
                if !names.is_empty() {
                    tagged.insert(item.path.clone(), names);
                }
            }
        }
        tagged
    }

    fn preview(&mut self, cx: &mut Context<Self>) {
        if self.tool == Tool::All || self.busy.is_some() {
            return;
        }
        self.reset(cx);
        if let Some(message) = self.unavailable() {
            self.problem = Some(message);
            return;
        }
        let fields = self
            .fields
            .iter()
            .map(|f| f.input.read(cx).text().to_owned())
            .collect();
        let mut request = Request {
            tool: self.tool,
            folder: self.source_folder().to_path_buf(),
            selected: self.selected.iter().map(|(p, _)| p.clone()).collect(),
            pair: self.pair.clone(),
            flags: self.flags,
            fields,
            stamp: String::new(),
            tags: self.tags(cx),
        };
        let shell = Arc::clone(&self.shell);
        self.start(
            move |cancel| {
                request.stamp = arke_core::file_tools::stamp(
                    shell.local_parts(SystemTime::now()).unwrap_or_default(),
                );
                request.prepare(shell.as_ref(), cancel).map(Answer::Preview)
            },
            cx,
        );
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let Some(plan) = self.plan.clone() else {
            self.preview(cx);
            return;
        };
        if plan.len() == 0 || (self.tool == Tool::Duplicates && self.checked.is_empty()) {
            return;
        }
        if let Plan::Report { lines, .. } = &*plan {
            cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\r\n")));
            cx.emit(ToolEvent::Close);
            return;
        }
        self.execute(plan, cx);
    }

    fn execute(&mut self, plan: Arc<Plan>, cx: &mut Context<Self>) {
        let checked = self.checked.clone();
        let shell = Arc::clone(&self.shell);
        self.start(
            move |cancel| plan.apply(&checked, &shell, cancel).map(Answer::Applied),
            cx,
        );
    }

    fn start(
        &mut self,
        run: impl FnOnce(&AtomicBool) -> std::io::Result<Answer> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.busy = Some(Arc::clone(&cancel));
        let (send, recv) = flume::bounded(1);
        spawn_thread("file-tools", move || {
            let _ = send.send(run(&cancel));
        });
        cx.spawn(async move |this, cx| {
            let answer = recv
                .recv_async()
                .await
                .unwrap_or_else(|_| Err(std::io::ErrorKind::Other.into()));
            let _ = this.update(cx, |this, cx| {
                let cancelled = this.busy.take().is_some_and(|c| c.load(Ordering::Relaxed));
                match answer {
                    Ok(Answer::Applied(event @ ToolEvent::Changed { .. })) => {
                        if let ToolEvent::Changed { problem, .. } = &event {
                            this.reset(cx);
                            this.problem.clone_from(problem);
                        }
                        cx.emit(event);
                    }
                    _ if cancelled => cx.emit(ToolEvent::Close),
                    Ok(Answer::Preview(plan)) => this.plan = Some(Arc::new(plan)),
                    Ok(Answer::Applied(event)) => cx.emit(event),
                    Err(err) => {
                        this.reset(cx);
                        this.problem = Some(err.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

enum Answer {
    Preview(Plan),
    Applied(ToolEvent),
}
