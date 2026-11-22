//! Destination and rename templates such as `~/Pictures/{year}/{month}` or
//! `{year}-{month}-{day}_{name}.{ext}`.

use chrono::{DateTime, Datelike, Local, Timelike};

use crate::error::{Error, Result};

/// A placeholder that can appear inside `{...}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placeholder {
    /// Four digit year, e.g. `2026`.
    Year,
    /// Two digit month, `01`-`12`.
    Month,
    /// Two digit day of month, `01`-`31`.
    Day,
    /// Two digit hour, `00`-`23`.
    Hour,
    /// Two digit minute, `00`-`59`.
    Minute,
    /// `YYYY-MM-DD`.
    Date,
    /// Extension without the dot, as written in the file name (may be empty).
    Ext,
    /// File name without the extension.
    Name,
    /// Full file name including the extension.
    Filename,
    /// Kind group (`images`, `documents`, ...) or `other`.
    Kind,
    /// Name of the rule that matched.
    Rule,
}

impl Placeholder {
    /// All placeholder names, for help texts.
    pub const NAMES: [&'static str; 11] = [
        "year", "month", "day", "hour", "minute", "date", "ext", "name", "filename", "kind", "rule",
    ];

    fn parse(name: &str) -> Option<Placeholder> {
        Some(match name {
            "year" => Placeholder::Year,
            "month" => Placeholder::Month,
            "day" => Placeholder::Day,
            "hour" => Placeholder::Hour,
            "minute" => Placeholder::Minute,
            "date" => Placeholder::Date,
            "ext" => Placeholder::Ext,
            "name" => Placeholder::Name,
            "filename" => Placeholder::Filename,
            "kind" => Placeholder::Kind,
            "rule" => Placeholder::Rule,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    Literal(String),
    Placeholder(Placeholder),
}

/// A parsed template. Use `{{` and `}}` for literal braces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    source: String,
    segments: Vec<Segment>,
}

/// Values used to render a template for one file.
#[derive(Debug, Clone)]
pub struct TemplateContext<'a> {
    /// The date used for `{year}`, `{month}`, ... (modified or created, per rule).
    pub date: DateTime<Local>,
    /// File name without extension.
    pub name: &'a str,
    /// Extension without dot (may be empty).
    pub ext: &'a str,
    /// Full file name.
    pub filename: &'a str,
    /// Kind group name or `other`.
    pub kind: &'a str,
    /// Rule name.
    pub rule: &'a str,
}

/// Replaces characters that are not allowed in file names on common systems.
pub fn sanitize_component(value: &str) -> String {
    value
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect()
}

impl Template {
    /// Parses a template, rejecting unknown placeholders and unbalanced braces.
    pub fn parse(source: &str) -> Result<Template> {
        let err = |reason: String| Error::InvalidTemplate {
            template: source.to_owned(),
            reason,
        };
        let mut segments = Vec::new();
        let mut literal = String::new();
        let mut chars = source.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '{' if chars.peek() == Some(&'{') => {
                    chars.next();
                    literal.push('{');
                }
                '}' if chars.peek() == Some(&'}') => {
                    chars.next();
                    literal.push('}');
                }
                '{' => {
                    let mut name = String::new();
                    loop {
                        match chars.next() {
                            Some('}') => break,
                            Some('{') | None => {
                                return Err(err(
                                    "unclosed `{` (use `{{` for a literal brace)".into()
                                ));
                            }
                            Some(c) => name.push(c),
                        }
                    }
                    let name = name.trim();
                    let ph = Placeholder::parse(name).ok_or_else(|| {
                        err(format!(
                            "unknown placeholder {{{name}}}; available: {}",
                            Placeholder::NAMES
                                .iter()
                                .map(|n| format!("{{{n}}}"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ))
                    })?;
                    if !literal.is_empty() {
                        segments.push(Segment::Literal(std::mem::take(&mut literal)));
                    }
                    segments.push(Segment::Placeholder(ph));
                }
                '}' => return Err(err("unmatched `}` (use `}}` for a literal brace)".into())),
                c => literal.push(c),
            }
        }
        if !literal.is_empty() {
            segments.push(Segment::Literal(literal));
        }
        Ok(Template {
            source: source.to_owned(),
            segments,
        })
    }

    /// The original template text.
    pub fn as_str(&self) -> &str {
        &self.source
    }

    /// True if the template contains a path separator outside of placeholders.
    pub fn has_path_separator(&self) -> bool {
        self.segments.iter().any(|s| match s {
            Segment::Literal(l) => l.contains('/') || l.contains('\\'),
            Segment::Placeholder(_) => false,
        })
    }

    /// Renders the template. Placeholder values are sanitized so they can never introduce
    /// path separators.
    pub fn render(&self, ctx: &TemplateContext<'_>) -> String {
        let mut out = String::new();
        for seg in &self.segments {
            match seg {
                Segment::Literal(l) => out.push_str(l),
                Segment::Placeholder(p) => {
                    let d = &ctx.date;
                    let value = match p {
                        Placeholder::Year => format!("{:04}", d.year()),
                        Placeholder::Month => format!("{:02}", d.month()),
                        Placeholder::Day => format!("{:02}", d.day()),
                        Placeholder::Hour => format!("{:02}", d.hour()),
                        Placeholder::Minute => format!("{:02}", d.minute()),
                        Placeholder::Date => {
                            format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day())
                        }
                        Placeholder::Ext => sanitize_component(ctx.ext),
                        Placeholder::Name => sanitize_component(ctx.name),
                        Placeholder::Filename => sanitize_component(ctx.filename),
                        Placeholder::Kind => sanitize_component(ctx.kind),
                        Placeholder::Rule => sanitize_component(ctx.rule),
                    };
                    out.push_str(&value);
                }
            }
        }
        out
    }

    /// Renders a file name template (no separators allowed) and tidies the result:
    /// a trailing `.` left by an empty `{ext}` is removed.
    pub fn render_file_name(&self, ctx: &TemplateContext<'_>) -> String {
        let mut s = self.render(ctx);
        while s.ends_with('.') {
            s.pop();
        }
        s.trim().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn ctx<'a>() -> TemplateContext<'a> {
        TemplateContext {
            date: Local.with_ymd_and_hms(2026, 3, 7, 9, 5, 0).unwrap(),
            name: "Fatura Mart",
            ext: "pdf",
            filename: "Fatura Mart.pdf",
            kind: "documents",
            rule: "Faturalar",
        }
    }

    #[test]
    fn renders_all_placeholders() {
        let t = Template::parse(
            "{year}/{month}/{day} {hour}:{minute} {date} {name}.{ext} {filename} {kind} {rule}",
        )
        .unwrap();
        assert_eq!(
            t.render(&ctx()),
            "2026/03/07 09:05 2026-03-07 Fatura Mart.pdf Fatura Mart.pdf documents Faturalar"
        );
    }

    #[test]
    fn escaped_braces_and_spaces_inside() {
        let t = Template::parse("{{literal}} { year }").unwrap();
        assert_eq!(t.render(&ctx()), "{literal} 2026");
    }

    #[test]
    fn rejects_unknown_and_unbalanced() {
        assert!(Template::parse("{nope}").is_err());
        assert!(Template::parse("{year").is_err());
        assert!(Template::parse("year}").is_err());
        assert!(Template::parse("{ye{ar}").is_err());
        let msg = Template::parse("{yr}").unwrap_err().to_string();
        assert!(msg.contains("unknown placeholder {yr}"), "{msg}");
    }

    #[test]
    fn values_cannot_inject_separators() {
        let mut c = ctx();
        c.rule = "a/b\\c:d";
        let t = Template::parse("{rule}").unwrap();
        assert_eq!(t.render(&c), "a_b_c_d");
    }

    #[test]
    fn file_name_rendering_drops_dangling_dot() {
        let mut c = ctx();
        c.ext = "";
        let t = Template::parse("{date}_{name}.{ext}").unwrap();
        assert_eq!(t.render_file_name(&c), "2026-03-07_Fatura Mart");
    }

    #[test]
    fn detects_separators() {
        assert!(Template::parse("a/{name}").unwrap().has_path_separator());
        assert!(Template::parse("a\\{name}").unwrap().has_path_separator());
        assert!(
            !Template::parse("{year}-{name}")
                .unwrap()
                .has_path_separator()
        );
    }
}
