//! Milestone J1 (MIS-0016): the excerpt of a layer's changelog for an update.
//!
//! The excerpt is every section whose heading is `## <version>` or `## [<version>]` with a
//! version in (old, new], in file order.

use codebase_update::changelog_excerpt;

const LOG: &str = "# Changelog\n\nSome words before the first section.\n\n\
## Unreleased\n\n- Not out yet.\n\n\
## [1.3.0] - 2026-03-01\n\n- Three.\n\n\
## 1.2.0\n\n- Two.\n\n```\n## not a heading\n```\n\n\
## [1.1.0]\n\n- One.\n\n\
## 1.0.0\n\n- First.\n";

#[test]
fn the_versions_after_the_old_one_up_to_the_new_one_are_kept_in_file_order() {
    assert_eq!(
        changelog_excerpt(LOG, "1.0.0", "1.2.0"),
        "## 1.2.0\n\n- Two.\n\n```\n## not a heading\n```\n\n## [1.1.0]\n\n- One.\n"
    );
}

#[test]
fn the_old_version_is_out_and_the_new_one_is_in() {
    let excerpt = changelog_excerpt(LOG, "1.2.0", "1.3.0");
    assert_eq!(excerpt, "## [1.3.0] - 2026-03-01\n\n- Three.\n");
    assert_eq!(changelog_excerpt(LOG, "1.3.0", "1.3.0"), "");
}

#[test]
fn a_version_is_compared_by_its_numbers_not_by_its_text() {
    let log = "## 1.10.0\n\n- Ten.\n\n## 1.9.0\n\n- Nine.\n\n## 1.2.0\n\n- Two.\n";
    assert_eq!(
        changelog_excerpt(log, "1.2.0", "1.10.0"),
        "## 1.10.0\n\n- Ten.\n\n## 1.9.0\n\n- Nine.\n"
    );
}

#[test]
fn nothing_is_kept_when_no_section_fits() {
    assert_eq!(changelog_excerpt(LOG, "1.3.0", "2.0.0"), "");
    assert_eq!(changelog_excerpt("", "1.0.0", "1.1.0"), "");
    assert_eq!(changelog_excerpt(LOG, "not a version", "1.1.0"), "");
}

#[test]
fn carriage_returns_do_not_leak_into_the_excerpt() {
    let log = "## 1.1.0\r\n\r\n- One.\r\n\r\n## 1.0.0\r\n\r\n- First.\r\n";
    assert_eq!(
        changelog_excerpt(log, "1.0.0", "1.1.0"),
        "## 1.1.0\n\n- One.\n"
    );
}

#[test]
fn a_tag_style_version_is_read() {
    let log = "## v1.1.0\n\n- One.\n";
    assert_eq!(
        changelog_excerpt(log, "v1.0.0", "v1.1.0"),
        "## v1.1.0\n\n- One.\n"
    );
}
