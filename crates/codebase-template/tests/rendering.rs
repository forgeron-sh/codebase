//! The rendering contract of MIS-0006: strict undefined variables, no clock, no environment,
//! no `include` outside the layer, the host filters and nothing else, Jinja2 whitespace control,
//! and sorted iteration (design/04 section 2, DEC-0013, DEC-0047).

use std::collections::BTreeMap;
use std::error::Error;

use codebase_model::MemorySource;
use codebase_template::{Answers, Layer, codes, render};

type Test = Result<(), Box<dyn Error>>;

/// Renders `template` as the file `out.txt.j2` of a layer with these extra files, and returns
/// the content of `out.txt`.
fn render_with(
    manifest: &str,
    template: &str,
    extra: &[(&str, &str)],
) -> Result<String, Box<dyn Error>> {
    let mut source = MemorySource::new()
        .with(
            "layer.toml",
            format!("name = \"t\"\nversion = \"1.0.0\"\nschema = 1\n{manifest}\n"),
        )
        .with("files/out.txt.j2", template);
    for (path, content) in extra {
        source.insert(*path, *content);
    }
    let layer = Layer::load(&source)?;
    let layers = [layer];
    let answers = Answers::resolve(&layers, &BTreeMap::new(), &BTreeMap::new())?;
    let rendered = render(&layers, &answers)?;
    let file = rendered.files.get("out.txt").ok_or("out.txt")?;
    Ok(String::from_utf8(file.content.clone())?)
}

fn one(template: &str) -> Result<String, Box<dyn Error>> {
    render_with("", template, &[])
}

fn fails(template: &str) -> Result<codebase_template::TemplateError, Box<dyn Error>> {
    let source = MemorySource::new()
        .with(
            "layer.toml",
            "name = \"t\"\nversion = \"1.0.0\"\nschema = 1\n",
        )
        .with("files/out.txt.j2", template);
    let layers = [Layer::load(&source)?];
    let answers = Answers::resolve(&layers, &BTreeMap::new(), &BTreeMap::new())?;
    render(&layers, &answers)
        .err()
        .ok_or_else(|| "the render must fail".into())
}

#[test]
fn the_host_filters() -> Test {
    assert_eq!(one("{{ 'Hello World_foo' | kebab }}")?, "hello-world-foo");
    assert_eq!(
        one("{{ 'HelloWorld foo-bar' | snake }}")?,
        "hello_world_foo_bar"
    );
    assert_eq!(one("{{ 'my shop-name' | pascal }}")?, "MyShopName");
    assert_eq!(one("{{ 'myShop' | pascal }}")?, "MyShop");
    assert_eq!(
        one("{{ 'MIT' | spdx_header }}")?,
        "# SPDX-License-Identifier: MIT"
    );
    assert_eq!(
        one("{{ 'Apache-2.0' | spdx_header('//') }}")?,
        "// SPDX-License-Identifier: Apache-2.0"
    );
    assert_eq!(one("{{ 'a\"b\\\\c' | toml_quote }}")?, "\"a\\\"b\\\\c\"");
    assert_eq!(one("{{ 'é' | json_quote }}")?, "\"é\"");
    assert_eq!(
        one("{{ 'say \"hi\"' | json_quote }}")?,
        "\"say \\\"hi\\\"\""
    );
    assert_eq!(one("{{ '3.2.1' | semver_major }}")?, "3");
    assert_eq!(one("{{ 'v10.0.0-rc.1' | semver_major }}")?, "10");
    Ok(())
}

#[test]
fn a_filter_that_is_not_in_the_set_does_not_exist() -> Test {
    // `now` and `getenv` style helpers are absent: the output must not depend on the machine.
    for template in [
        "{{ now() }}",
        "{{ env('HOME') }}",
        "{{ getenv('HOME') }}",
        "{{ 'x' | strftime }}",
    ] {
        let error = fails(template)?;
        assert_eq!(error.diagnostic.code, codes::RENDER, "{template}");
    }
    Ok(())
}

#[test]
fn semver_major_of_something_else_is_an_error() -> Test {
    let error = fails("{{ 'banana' | semver_major }}")?;
    assert_eq!(error.diagnostic.code, codes::RENDER);
    Ok(())
}

#[test]
fn an_undefined_variable_is_an_error_that_names_the_file() -> Test {
    let error = fails("hello {{ missing }}")?;
    assert_eq!(error.diagnostic.code, codes::RENDER);
    assert_eq!(codes::RENDER, "CBK-0403");
    let text = error.to_string();
    assert!(text.contains("out.txt.j2"), "{text}");
    assert!(text.contains("missing"), "{text}");
    // Attribute of an undefined value, too.
    assert_eq!(fails("{{ a.b }}")?.diagnostic.code, codes::RENDER);
    Ok(())
}

#[test]
fn the_default_filter_still_works_with_strict_undefined() -> Test {
    assert_eq!(one("{{ missing | default('d') }}")?, "d");
    assert_eq!(
        one("{% if missing is defined %}y{% else %}n{% endif %}")?,
        "n"
    );
    Ok(())
}

#[test]
fn an_include_resolves_inside_the_layer_only() -> Test {
    let ok = render_with(
        "",
        "[{% include 'partials/p.j2' %}]",
        &[("partials/p.j2", "part {{ 1 + 1 }}")],
    )?;
    assert_eq!(ok, "[part 2]");
    for outside in ["../layer.toml", "/etc/passwd", "..\\\\x", "files/../../x"] {
        let error = fails(&format!("{{% include '{outside}' %}}"))?;
        assert_eq!(error.diagnostic.code, codes::RENDER, "{outside}");
    }
    Ok(())
}

#[test]
fn jinja_control_structures_whitespace_control_and_macros() -> Test {
    assert_eq!(
        one(
            "{% for n in [3, 1, 2] | sort %}{{ n }}{% if not loop.last %},{% endif %}{% endfor %}"
        )?,
        "1,2,3"
    );
    assert_eq!(one("a\n  {%- if true %}\nb\n{%- endif %}\nc")?, "a\nb\nc");
    assert_eq!(one("{% set x = 2 %}{% set y = x * 3 %}{{ y }}")?, "6");
    assert_eq!(
        one("{% macro tag(n) %}<{{ n | upper }}>{% endmacro %}{{ tag('a') }}{{ tag('b') }}")?,
        "<A><B>"
    );
    assert_eq!(one("{{ 'a-b' | replace('-', '_') | title }}")?, "A_b");
    Ok(())
}

#[test]
fn map_iteration_is_sorted_not_insertion_ordered() -> Test {
    assert_eq!(
        one("{% for k in {'b': 1, 'a': 2, 'c': 0} %}{{ k }}{% endfor %}")?,
        "abc"
    );
    Ok(())
}

#[test]
fn a_trailing_newline_is_kept() -> Test {
    assert_eq!(one("x\n")?, "x\n");
    assert_eq!(one("x")?, "x");
    Ok(())
}

#[test]
fn trim_blocks_and_lstrip_blocks_are_options_of_the_layer() -> Test {
    let template = "a\n  {% if true %}\nb\n  {% endif %}\nc\n";
    assert_eq!(render_with("", template, &[])?, "a\n  \nb\n  \nc\n");
    assert_eq!(
        render_with(
            "[render]\ntrim_blocks = true\nlstrip_blocks = true\n",
            template,
            &[]
        )?,
        "a\nb\nc\n"
    );
    Ok(())
}

#[test]
fn rendering_a_template_twice_is_the_same_bytes() -> Test {
    let template = "{% for i in range(5) %}{{ i * i }},{% endfor %}{{ 'Z' | snake }}";
    assert_eq!(one(template)?, one(template)?);
    Ok(())
}
