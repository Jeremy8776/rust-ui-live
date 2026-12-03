//! Find a free function in Rust source and replace it with a design's version.
//!
//! A design file names its destination on a line `// target: PATH :: FUNCTION`. Only a
//! module-level free function with a body is moved: the design's doc comments, attributes,
//! signature and body replace the target's, and the target keeps its own qualifiers before `fn`
//! (such as `pub`), so the design can use any visibility the workbench needs.
//!
//! shortcut: a lexical scanner, not a parser. It skips comments, strings, raw strings and char
//! literals, and supports single-line attributes only. `use` lines and helper functions are not
//! moved: `cargo check` after the splice reports anything missing. Use `syn` if methods in
//! `impl` blocks or several items per design are needed.

#[derive(Debug, PartialEq)]
pub struct Target {
    pub path: String,
    pub function: String,
}

/// The `// target: PATH :: FUNCTION` line of a design file.
pub fn target(design: &str) -> Result<Target, String> {
    for line in design.lines() {
        if let Some(rest) = line.trim().strip_prefix("// target:") {
            let (path, function) = rest
                .split_once("::")
                .ok_or("The target line needs `PATH :: FUNCTION`")?;
            let (path, function) = (path.trim(), function.trim());
            if path.is_empty() || !is_ident(function) {
                return Err(format!("Invalid target line: {}", line.trim()));
            }
            return Ok(Target {
                path: path.replace('\\', "/"),
                function: function.into(),
            });
        }
    }
    Err("No `// target: PATH :: FUNCTION` line in the design file".into())
}

/// Byte offsets of one function item. `end` is exclusive and follows the closing brace.
#[derive(Debug, PartialEq)]
pub struct Item {
    /// First doc comment or attribute line above the function, or `line`.
    pub start: usize,
    /// Start of the line holding `fn`.
    pub line: usize,
    /// The `fn` keyword.
    pub keyword: usize,
    pub end: usize,
}

/// Replace `name` in `target_src` with the version in `design_src`.
pub fn splice(design_src: &str, target_src: &str, name: &str) -> Result<String, String> {
    let d = find_fn(design_src, name).map_err(|e| format!("design: {e}"))?;
    let t = find_fn(target_src, name).map_err(|e| format!("target: {e}"))?;
    let design_docs = &design_src[d.start..d.line];
    let docs = if design_docs.trim().is_empty() {
        &target_src[t.start..t.line]
    } else {
        design_docs
    };
    Ok(format!(
        "{}{}{}{}{}",
        &target_src[..t.start],
        docs,
        &target_src[t.line..t.keyword],
        &design_src[d.keyword..d.end],
        &target_src[t.end..]
    ))
}

/// The single module-level function called `name`.
pub fn find_fn(src: &str, name: &str) -> Result<Item, String> {
    let code = code_mask(src);
    let bytes = src.as_bytes();
    let at_code = |i: usize, s: &[u8]| {
        i + s.len() <= bytes.len()
            && &bytes[i..i + s.len()] == s
            && code[i..i + s.len()].iter().all(|c| *c)
    };
    let mut found = Vec::new();
    let mut depth = 0i32;
    for i in 0..bytes.len() {
        if !code[i] {
            continue;
        }
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        if at_code(i, b"fn") && (i == 0 || !ident_byte(bytes[i - 1])) {
            let mut j = i + 2;
            let gap = j;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let after = j + name.len();
            if j > gap
                && at_code(j, name.as_bytes())
                && (after >= bytes.len() || !ident_byte(bytes[after]))
            {
                found.push((i, depth));
            }
        }
    }
    let (keyword, depth) = match found.as_slice() {
        [one] => *one,
        [] => return Err(format!("no function `{name}`")),
        _ => return Err(format!("`fn {name}` appears {} times", found.len())),
    };
    if depth != 0 {
        return Err(format!("`{name}` is not a module-level function"));
    }
    let open = (keyword..bytes.len())
        .find(|&i| code[i] && matches!(bytes[i], b'{' | b';'))
        .filter(|&i| bytes[i] == b'{')
        .ok_or_else(|| format!("`{name}` has no body"))?;
    let mut level = 0;
    let mut end = None;
    for (i, byte) in bytes.iter().enumerate().skip(open) {
        if !code[i] {
            continue;
        }
        match byte {
            b'{' => level += 1,
            b'}' => {
                level -= 1;
                if level == 0 {
                    end = Some(i + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end.ok_or_else(|| format!("`{name}` has an unclosed body"))?;
    let line = src[..keyword].rfind('\n').map_or(0, |n| n + 1);
    let mut start = line;
    while start > 0 {
        let above = src[..start - 1].rfind('\n').map_or(0, |n| n + 1);
        let text = src[above..start - 1].trim();
        if text.starts_with("///") || (text.starts_with("#[") && text.ends_with(']')) {
            start = above;
        } else {
            break;
        }
    }
    Ok(Item {
        start,
        line,
        keyword,
        end,
    })
}

/// `true` for each byte of code, `false` inside comments, strings and char literals.
pub fn code_mask(src: &str) -> Vec<bool> {
    let b = src.as_bytes();
    let mut mask = vec![true; b.len()];
    let mut i = 0;
    let blank = |from: usize, to: usize, mask: &mut Vec<bool>| {
        let to = to.min(b.len());
        mask[from..to].iter_mut().for_each(|m| *m = false);
        to
    };
    while i < b.len() {
        let prev_ident = i > 0 && ident_byte(b[i - 1]);
        if b[i..].starts_with(b"//") {
            let end = src[i..].find('\n').map_or(b.len(), |n| i + n);
            i = blank(i, end, &mut mask);
        } else if b[i..].starts_with(b"/*") {
            let (mut j, mut level) = (i + 2, 1);
            while j < b.len() && level > 0 {
                if b[j..].starts_with(b"/*") {
                    level += 1;
                    j += 2;
                } else if b[j..].starts_with(b"*/") {
                    level -= 1;
                    j += 2;
                } else {
                    j += 1;
                }
            }
            i = blank(i, j, &mut mask);
        } else if !prev_ident && let Some(hashes) = raw_string_start(&b[i..]) {
            let quote = b[i..].iter().position(|c| *c == b'"').unwrap_or(0) + i;
            let closing: Vec<u8> = std::iter::once(b'"')
                .chain(std::iter::repeat_n(b'#', hashes))
                .collect();
            let end = (quote + 1..b.len())
                .find(|&j| b[j..].starts_with(&closing))
                .map_or(b.len(), |j| j + closing.len());
            i = blank(i, end, &mut mask);
        } else if b[i] == b'"' {
            let mut j = i + 1;
            while j < b.len() && b[j] != b'"' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            i = blank(i, j + 1, &mut mask);
        } else if b[i] == b'\'' {
            i = match char_literal_end(src, i) {
                Some(end) => blank(i, end, &mut mask),
                None => i + 1,
            };
        } else {
            i += 1;
        }
    }
    mask
}

/// `r"`, `r#"`, `br##"` and so on: the number of hashes.
fn raw_string_start(b: &[u8]) -> Option<usize> {
    let rest = b.strip_prefix(b"br").or_else(|| b.strip_prefix(b"r"))?;
    let hashes = rest.iter().take_while(|c| **c == b'#').count();
    (rest.get(hashes) == Some(&b'"')).then_some(hashes)
}

/// End of a char literal starting at `i`, or `None` for a lifetime or label.
fn char_literal_end(src: &str, i: usize) -> Option<usize> {
    let rest = &src[i + 1..];
    if let Some(escaped) = rest.strip_prefix('\\') {
        // Skip the escaped character itself, which may be a quote.
        let close = escaped.get(1..)?.find('\'')?;
        return Some(i + 3 + close + 1);
    }
    let ch = rest.chars().next()?;
    let after = i + 1 + ch.len_utf8();
    (src.as_bytes().get(after) == Some(&b'\'')).then_some(after + 1)
}

fn ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_ident(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(ident_byte) && !s.as_bytes()[0].is_ascii_digit()
}

#[cfg(test)]
#[path = "splice_tests.rs"]
mod tests;
