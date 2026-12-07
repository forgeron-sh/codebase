//! MIS-0101: Prettier installs and runs from the real tarball of the npm registry, through
//! `registry/tools/prettier.toml` copied into a temporary repository (and Node.js, which its
//! script needs, from nodejs.org), and the engine `prettier` of the layer `ts` formats the
//! fixture project `tests/fixtures/ts-format`, with the same settings as oxfmt. It reaches the
//! network, so it runs only with `CODEBASE_NETWORK_TESTS=1` (the CI job of
//! `.github/workflows/tools-real.yml`) and is skipped, with a message, otherwise.
//!
//! One platform (the machine's) is locked: `tool add` downloads its Node.js archive (about 60
//! MB) and the tarball of Prettier (about 3 MB), and `setup` the same ones again.

mod support;

use support::Test;
use support::ts_format::{
    SETTINGS, assert_locked, install, network, repository, the_settings_decide,
};

const VERSION: &str = "3.10.2";
const NODE: &str = "24.22.3";

#[test]
fn prettier_installs_from_the_npm_registry_and_formats_the_fixture() -> Test {
    if !network("Prettier from the npm registry and Node.js from nodejs.org") {
        return Ok(());
    }
    let repo = repository("prettier", "prettier", SETTINGS, &["node", "prettier"])?;
    install(&repo, &[("node", NODE), ("prettier", VERSION)])?;
    assert_locked(
        &repo,
        "prettier",
        VERSION,
        "https://registry.npmjs.org/prettier/-/prettier-3.10.2.tgz",
        "prettier-3.10.2.txt",
    )?;
    the_settings_decide(&repo, "prettier", VERSION)
}
