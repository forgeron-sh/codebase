//! Marked regions: how several layers (and other tools) share one file (design/04 section 4).
//!
//! A region is a block between a begin and an end marker. [`merge_regions`] writes the regions
//! of the layers into a file: in a new file one after the other, in an existing file in place
//! of the region with the same begin marker, or at the end when it is not there yet. Whatever
//! else the file holds (text of the user, regions of other tools) is foreign and never touched.

/// A block that a layer owns in a shared file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    /// The whole begin line.
    pub begin: String,
    /// The whole end line.
    pub end: String,
    /// The text between the markers.
    pub body: String,
}

impl Region {
    /// A region of a Markdown file: `<!-- codebase:begin <id> -->` to `<!-- codebase:end -->`.
    #[must_use]
    pub fn html(id: &str, body: &str) -> Self {
        Self {
            begin: format!("<!-- codebase:begin {id} -->"),
            end: "<!-- codebase:end -->".to_owned(),
            body: body.to_owned(),
        }
    }

    /// A block of a line-set file: `# >>> codebase:<layer>` to `# <<< codebase:<layer>`.
    #[must_use]
    pub fn lineset(layer: &str, body: &str) -> Self {
        Self {
            begin: format!("# >>> codebase:{layer}"),
            end: format!("# <<< codebase:{layer}"),
            body: body.to_owned(),
        }
    }

    /// The region as text: the markers around the body, which ends with a newline.
    fn text(&self) -> String {
        let mut text = format!("{}\n{}", self.begin, self.body);
        if !self.body.is_empty() && !self.body.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&self.end);
        text.push('\n');
        text
    }
}

/// Writes `regions` into `existing` (or into a new file when it is `None`).
#[must_use]
pub fn merge_regions(existing: Option<&str>, regions: &[Region]) -> String {
    let Some(existing) = existing else {
        return regions
            .iter()
            .map(Region::text)
            .collect::<Vec<_>>()
            .join("\n");
    };
    let mut lines: Vec<String> = existing.split_inclusive('\n').map(str::to_owned).collect();
    for region in regions {
        let marker = |line: &String, text: &str| line.trim_end_matches(['\n', '\r']) == text;
        let begin = lines.iter().position(|line| marker(line, &region.begin));
        let end = begin.and_then(|begin| {
            lines
                .iter()
                .enumerate()
                .skip(begin + 1)
                .find(|(_, line)| marker(line, &region.end))
                .map(|(index, _)| index)
        });
        let block: Vec<String> = region
            .text()
            .split_inclusive('\n')
            .map(str::to_owned)
            .collect();
        if let (Some(begin), Some(end)) = (begin, end) {
            lines.splice(begin..=end, block);
        } else {
            if let Some(last) = lines.last_mut()
                && !last.ends_with('\n')
            {
                last.push('\n');
            }
            if !lines.is_empty() {
                lines.push("\n".to_owned());
            }
            lines.extend(block);
        }
    }
    lines.concat()
}
