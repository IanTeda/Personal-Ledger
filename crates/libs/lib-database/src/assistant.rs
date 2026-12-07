//! The Assistant Tools, bound (ADR-0071): every domain's `assistant.rs` bound to one read
//! [`Snapshot`] and erased into one list, [`AssistantTools`], which a bin hands to `lib-mcp` to
//! serve and to `lib-assistant` as the domains with tools.
//!
//! The MCP server's handlers run on tokio workers, while the stores the Clients hold are `Rc` and
//! live on the UI thread, so a call never reaches them (ADR-0068). Instead each call, inside one
//! `spawn_blocking`, opens a read-only connection on the Ledger file its Client has open, loads the
//! rows of the domains with tools through each adapter's own `read`, holds them in the same
//! in-memory stores the tests use and answers the domain crates' existing read ports from them.
//! The handler runs there and only its JSON leaves the thread. Loading afresh per call means an
//! Assistant sees every committed write with no cache to invalidate; it never sees one still in
//! the writer's open transaction.
//!
//! A new domain's tools join by adding its rows to [`Snapshot`] and its `tools()` to
//! [`AssistantTools::bound`], bound to those rows.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use lib_tags::TagRepository;
use lib_tags::fake::InMemoryTags;
use lib_viper::assistant::AssistantTool;
use serde_json::Value;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection};

use crate::{Error, Result};

/// The rows of every domain with Assistant Tools, read from a Ledger file for one call. Its fields
/// are private: only [`AssistantTools::call`] builds one, so a bound tool runs on nothing else.
pub struct Snapshot {
    tags: InMemoryTags,
}

impl Snapshot {
    /// Reads every tool domain's rows from the Ledger file at `path`, through a read-only
    /// connection of its own, beside the writer's (ADR-0068).
    async fn read(path: &Path) -> Result<Self> {
        let mut conn = SqliteConnectOptions::new()
            .filename(path)
            .read_only(true)
            .connect()
            .await?;
        let tags = crate::adapter::tags::read(&mut conn).await?;
        conn.close().await?;
        Ok(Self {
            tags: InMemoryTags { tags },
        })
    }

    /// The tool domains' rows of `fakes`, for a test to run a tool on the in-memory Sample Ledger.
    #[cfg(test)]
    fn of(fakes: &crate::FakeStores) -> Self {
        Self {
            tags: fakes.tags.tags.clone(),
        }
    }

    fn tags(&self) -> &(dyn TagRepository + 'static) {
        &self.tags
    }
}

/// Every Assistant Tool, bound to the read snapshot. Cheap to clone, and `Send` and `Sync`, so the
/// server holds it across its workers.
#[derive(Debug, Clone)]
pub struct AssistantTools {
    tools: Arc<[AssistantTool<Snapshot>]>,
}

impl AssistantTools {
    /// Every domain's `assistant.rs`, bound.
    pub fn bound() -> Self {
        let tags = lib_tags::assistant::tools()
            .into_iter()
            .map(|tool| tool.bind(Snapshot::tags));
        Self {
            tools: tags.collect(),
        }
    }

    /// The tools' descriptors: their names, descriptions, domains, access, schemas and
    /// annotations, for `tools/list` and the page's domain list.
    pub fn tools(&self) -> &[AssistantTool<Snapshot>] {
        &self.tools
    }

    /// Runs the tool `name` on an Assistant's `arguments` against the Ledger file at `ledger`, the
    /// one its Client has open, returning the tool's result as JSON. Call it on a tokio runtime:
    /// the read and the handler run in one blocking task.
    ///
    /// # Errors
    /// Returns [`Error::NoLedgerOpen`] with no Ledger open, [`Error::UnknownAssistantTool`] for a
    /// name not on the list, [`Error::AssistantTool`] for arguments the tool's input refuses,
    /// [`Error::Sqlx`] if the file can't be read, or [`Error::SnapshotStopped`] if the task
    /// stops.
    #[tracing::instrument(name = "Run an Assistant tool", level = "debug", skip_all)]
    pub async fn call(&self, name: &str, arguments: Value, ledger: Option<&Path>) -> Result<Value> {
        let ledger: PathBuf = ledger.ok_or(Error::NoLedgerOpen)?.to_path_buf();
        let tool = self
            .tools
            .iter()
            .find(|tool| tool.name == name)
            .ok_or_else(|| Error::UnknownAssistantTool(name.to_string()))?
            .clone();
        tracing::debug!(tool = tool.name, "Assistant tool called");
        let runtime = tokio::runtime::Handle::current();
        tokio::task::spawn_blocking(move || {
            let snapshot = runtime.block_on(Snapshot::read(&ledger))?;
            Ok(tool.call(&snapshot, arguments)?)
        })
        .await?
    }
}

#[cfg(test)]
mod tests {
    use lib_core::{Date, TagId};
    use serde_json::json;

    use super::*;
    use crate::{FakeStores, Writer, seed};

    fn today() -> Date {
        Date::ymd(2026, 3, 15)
    }

    fn list_tags(tools: &AssistantTools) -> &AssistantTool<Snapshot> {
        tools
            .tools()
            .iter()
            .find(|tool| tool.name == "list_tags")
            .expect("the Tags' list_tags is bound")
    }

    fn names(result: &Value) -> Vec<String> {
        result["tags"]
            .as_array()
            .expect("a list of Tags")
            .iter()
            .filter_map(|tag| tag["name"].as_str().map(str::to_string))
            .collect()
    }

    #[test]
    fn list_tags_over_the_sample_lists_every_sample_tag_retired_ones_included() {
        let tools = AssistantTools::bound();
        let snapshot = Snapshot::of(&FakeStores::sample(today()));

        let result = list_tags(&tools)
            .call(&snapshot, json!({}))
            .expect("no arguments");

        assert_eq!(
            names(&result),
            [
                "Bali 2025",
                "gift",
                "Japan Trip 2026",
                "one-off",
                "reimbursable",
                "shared",
                "tax-deductible",
                "Work Trip",
                "work-trip",
            ]
        );
        let bali = &result["tags"][0];
        assert_eq!(bali["is_active"], json!(false), "{bali}");
    }

    #[test]
    fn every_bound_tool_is_a_read_tool_of_a_named_domain() {
        let tools = AssistantTools::bound();

        assert!(!tools.tools().is_empty());
        for tool in tools.tools() {
            assert!(!tool.domain.is_empty(), "{tool:?}");
            assert!(tool.annotations.read_only, "{tool:?}");
        }
    }

    #[tokio::test]
    async fn a_call_with_no_ledger_open_is_refused_as_such() {
        let error = AssistantTools::bound()
            .call("list_tags", json!({}), None)
            .await
            .expect_err("no Ledger is open");

        assert_eq!(error, Error::NoLedgerOpen);
    }

    #[tokio::test]
    async fn a_call_to_a_tool_not_on_the_list_is_an_unknown_tool() {
        let dir = tempfile::tempdir().expect("a temporary directory");

        let error = AssistantTools::bound()
            .call("drop_tables", json!({}), Some(&dir.path().join("x.pldb")))
            .await
            .expect_err("no such tool");

        assert_eq!(error, Error::UnknownAssistantTool("drop_tables".into()));
    }

    #[sqlx::test]
    async fn the_snapshot_over_the_sample_ledger_answers_as_the_in_memory_sample() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
        let tools = AssistantTools::bound();

        for tool in tools.tools() {
            let from_file = tools
                .call(tool.name, json!({}), Some(&path))
                .await
                .expect("the file reads");
            let in_memory = tool
                .call(&Snapshot::of(&FakeStores::sample(today())), json!({}))
                .expect("the sample reads");

            assert_eq!(from_file, in_memory, "{}", tool.name);
        }
    }

    #[sqlx::test]
    async fn the_snapshot_reads_while_the_writer_holds_a_write() {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("sample.pldb");
        seed::sample_ledger(&path, today()).expect("the Sample Ledger is created");
        let (writer, _failures) = Writer::open_ledger(&path).expect("the Ledger opens");
        let (inserted, wrote) = std::sync::mpsc::channel();
        let (commit, committing) = std::sync::mpsc::channel::<()>();
        // The writer's job blocks its own thread, so it runs from another while the test reads.
        let held = std::thread::spawn(move || {
            writer.run(move |pool| async move {
                let mut transaction = pool.begin().await?;
                sqlx::query("INSERT INTO tags (id, name, color, is_active) VALUES (?, ?, NULL, 1)")
                    .bind(TagId::new())
                    .bind("pending")
                    .execute(&mut *transaction)
                    .await?;
                let _ = inserted.send(());
                let _ = committing.recv();
                transaction.commit().await?;
                Ok(())
            })
        });
        wrote
            .recv()
            .expect("the writer inserts and holds its transaction");
        let tools = AssistantTools::bound();

        let during = tools
            .call("list_tags", json!({}), Some(&path))
            .await
            .expect("the snapshot reads while the write is held");
        commit.send(()).expect("the writer waits to commit");
        held.join()
            .expect("the writer's caller finishes")
            .expect("the held write commits");
        let after = tools
            .call("list_tags", json!({}), Some(&path))
            .await
            .expect("the snapshot reads the committed write");

        assert!(!names(&during).contains(&"pending".to_string()));
        assert!(names(&after).contains(&"pending".to_string()));
    }
}
