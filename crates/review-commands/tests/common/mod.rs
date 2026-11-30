//! The test environment shared by the review command tests: a document with the review types,
//! the command registry, and a session whose roots are a fresh directory.

#![allow(dead_code, reason = "each test binary uses a subset")]
#![allow(clippy::unwrap_used, reason = "test code")]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use arc_base::{Error, ObjectId};
use arc_command::{Invocation, Invoker, Permission, Roots, Session, Surface};
use arc_doc::graph::Evaluators;
use arc_doc::{Document, DocumentConfig, Snapshot};
use review_commands::{registry, types};
use review_model::{ModelSource, model_sources, review_document};
use serde_json::Value;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A document, its commands and a session whose roots are a fresh directory.
pub struct Env {
    pub document: Document,
    pub commands: arc_command::Registry,
    pub session: Session,
    pub dir: PathBuf,
}

impl Env {
    pub fn new() -> Self {
        let document = Document::open(
            Snapshot::empty(Arc::new(types().unwrap())),
            Arc::new(Evaluators::new()),
            DocumentConfig {
                workers: 0,
                ..DocumentConfig::default()
            },
        )
        .unwrap();
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("review-commands-test-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut session = Session::new(
            Surface::Automation,
            [Permission::Read, Permission::Edit, Permission::FileRead],
        );
        session.roots = Roots::new([&dir], []).unwrap();
        Self {
            document,
            commands: registry().unwrap(),
            session,
            dir,
        }
    }

    pub fn invoke(&self, command: &str, params: Value) -> Result<Value, Error> {
        Invoker::new(&self.commands)
            .invoke(
                &self.document,
                &self.session,
                Invocation::new(command, params),
            )
            .map(|outcome| outcome.value)
    }

    pub fn run(&self, command: &str, params: Value) -> Value {
        self.invoke(command, params)
            .unwrap_or_else(|error| Value::String(error.code().to_owned()))
    }

    /// True when `command` with `params` fails; the error's code text is returned.
    pub fn fails(&self, command: &str, params: Value) -> String {
        match self.invoke(command, params) {
            Err(error) => error.code().to_owned(),
            Ok(_) => String::new(),
        }
    }

    /// The review document root.
    pub fn root(&self) -> ObjectId {
        review_document(&self.document.snapshot()).unwrap()
    }

    /// The federation's sources, decoded, in order.
    pub fn sources(&self) -> Vec<ModelSource> {
        model_sources(&self.document.snapshot(), self.root()).unwrap()
    }

    /// The path of `name` in the session's root directory, as the commands take it.
    pub fn path(&self, name: &str) -> String {
        self.dir.join(name).to_string_lossy().into_owned()
    }

    /// Writes `bytes` to `name` and returns the path the commands take.
    pub fn write(&self, name: &str, bytes: &[u8]) -> String {
        std::fs::write(self.dir.join(name), bytes).unwrap();
        self.path(name)
    }

    /// Appends a path source named `name` referencing the file `name.ifc`, and returns its
    /// identifier as text.
    pub fn append_path(&self, name: &str, path: &str) -> ObjectId {
        let result = self.run(
            "arc_review.source.append",
            serde_json::json!({"display_name": name, "reference": {"path": path}}),
        );
        let id: String = result
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        id.parse().unwrap()
    }

    /// Undoes the last undo step; false when there is none.
    pub fn undo(&self) -> bool {
        self.document.undo().wait().unwrap().value
    }

    /// Redoes the last undone step; false when there is none.
    pub fn redo(&self) -> bool {
        self.document.redo().wait().unwrap().value
    }
}
