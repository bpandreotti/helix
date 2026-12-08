use helix_core::Rope;
use tokio::task::JoinHandle;

use std::ops::Range;

use crate::diff::{
    DiffHandle, FileDiff, Hunk,
    LineChange::{self, *},
};

impl DiffHandle {
    fn new_test(diff_base: &str, doc: &str) -> (DiffHandle, JoinHandle<()>) {
        DiffHandle::new_with_handle(Rope::from_str(diff_base), Rope::from_str(doc))
    }
    async fn into_diff(self, handle: JoinHandle<()>) -> Vec<Hunk> {
        let diff = self.diff;
        // dropping the channel terminates the task
        drop(self.channel);
        handle.await.unwrap();
        let diff = diff.read();
        Vec::clone(&diff.hunks)
    }
}

#[tokio::test]
async fn append_line() {
    let (differ, handle) = DiffHandle::new_test("foo\n", "foo\nbar\n");
    let line_diffs = differ.into_diff(handle).await;
    assert_eq!(
        &line_diffs,
        &[Hunk {
            before: 1..1,
            after: 1..2
        }]
    )
}

#[tokio::test]
async fn prepend_line() {
    let (differ, handle) = DiffHandle::new_test("foo\n", "bar\nfoo\n");
    let line_diffs = differ.into_diff(handle).await;
    assert_eq!(
        &line_diffs,
        &[Hunk {
            before: 0..0,
            after: 0..1
        }]
    )
}

#[tokio::test]
async fn modify() {
    let (differ, handle) = DiffHandle::new_test("foo\nbar\n", "foo bar\nbar\n");
    let line_diffs = differ.into_diff(handle).await;
    assert_eq!(
        &line_diffs,
        &[Hunk {
            before: 0..1,
            after: 0..1
        }]
    )
}

#[tokio::test]
async fn delete_line() {
    let (differ, handle) = DiffHandle::new_test("foo\nfoo bar\nbar\n", "foo\nbar\n");
    let line_diffs = differ.into_diff(handle).await;
    assert_eq!(
        &line_diffs,
        &[Hunk {
            before: 1..2,
            after: 1..1
        }]
    )
}

#[tokio::test]
async fn delete_line_and_modify() {
    let (differ, handle) = DiffHandle::new_test("foo\nbar\ntest\nfoo", "foo\ntest\nfoo bar");
    let line_diffs = differ.into_diff(handle).await;
    assert_eq!(
        &line_diffs,
        &[
            Hunk {
                before: 1..2,
                after: 1..1
            },
            Hunk {
                before: 3..4,
                after: 2..3
            },
        ]
    )
}

#[tokio::test]
async fn add_use() {
    let (differ, handle) = DiffHandle::new_test(
        "use ropey::Rope;\nuse tokio::task::JoinHandle;\n",
        "use ropey::Rope;\nuse ropey::RopeSlice;\nuse tokio::task::JoinHandle;\n",
    );
    let line_diffs = differ.into_diff(handle).await;
    assert_eq!(
        &line_diffs,
        &[Hunk {
            before: 1..1,
            after: 1..2
        },]
    )
}

#[tokio::test]
async fn update_document() {
    let (differ, handle) = DiffHandle::new_test("foo\nbar\ntest\nfoo", "foo\nbar\ntest\nfoo");
    differ.update_document(Rope::from_str("foo\ntest\nfoo bar"), false);
    let line_diffs = differ.into_diff(handle).await;
    assert_eq!(
        &line_diffs,
        &[
            Hunk {
                before: 1..2,
                after: 1..1
            },
            Hunk {
                before: 3..4,
                after: 2..3
            },
        ]
    )
}

#[tokio::test]
async fn update_base() {
    let (differ, handle) = DiffHandle::new_test("foo\ntest\nfoo bar", "foo\ntest\nfoo bar");
    differ.update_diff_base(Rope::from_str("foo\nbar\ntest\nfoo"));
    let line_diffs = differ.into_diff(handle).await;
    assert_eq!(
        &line_diffs,
        &[
            Hunk {
                before: 1..2,
                after: 1..1
            },
            Hunk {
                before: 3..4,
                after: 2..3
            },
        ]
    )
}

fn unified(diff_base: &str, doc: &str) -> (String, Vec<LineChange>, Vec<Range<usize>>) {
    let diff = FileDiff::new(Rope::from_str(diff_base), Rope::from_str(doc)).unwrap();
    let (text, changes) = diff.unified();
    assert_eq!(text.len_lines(), changes.len());
    let hunk_lines = (0..diff.hunks.len())
        .map(|idx| diff.unified_hunk_lines(idx))
        .collect();
    (text.to_string(), changes, hunk_lines)
}

#[test]
fn unified_interleaves_removed_lines() {
    let (text, changes, hunk_lines) =
        unified("foo\nbar\nbaz\nold\nqux\n", "foo\nBAR\nbaz\nqux\nnew\n");
    assert_eq!(text, "foo\nbar\nBAR\nbaz\nold\nqux\nnew\n");
    assert_eq!(
        changes,
        [Unchanged, Removed, Added, Unchanged, Removed, Unchanged, Added, Unchanged]
    );
    assert_eq!(hunk_lines, [1..3, 4..5, 6..7]);
}

#[test]
fn unified_new_file() {
    let (text, changes, hunk_lines) = unified("", "foo\nbar\n");
    assert_eq!(text, "foo\nbar\n");
    assert_eq!(changes, [Added, Added, Unchanged]);
    assert_eq!(hunk_lines, [0..2]);
}

#[test]
fn unified_unterminated_last_line() {
    let (text, changes, _) = unified("foo\nbar", "foo\nbaz\n");
    assert_eq!(text, "foo\nbar\nbaz\n");
    assert_eq!(changes, [Unchanged, Removed, Added, Added]);

    let (text, changes, _) = unified("foo\n", "foo\nbar");
    assert_eq!(text, "foo\n\nbar");
    assert_eq!(changes, [Unchanged, Removed, Added]);
}
