//! HTML export.
//!
//! The template below is a byte-for-byte reconstruction of the one embedded in
//! the original binary (the `%title%` / `%info%` / `%program_name%` / `%size%`
//! / `%installed_on%` / `%padding%` / `%footer_text%` placeholders are the
//! original's own).
//!
//! The report can be written either as a single self-contained file, or split
//! into an `HTML Files` sub-directory (one file per program) plus an index —
//! the two options the original offers under *Export to HTML…*.

use crate::i18n::LanguageStrings;
use crate::model::{format_size, InstalledProgram};

/// The report template, left-aligned.
pub const TEMPLATE_LTR: &str = r#"<html>
<head>
<META http-equiv="Content-Type" content="text/html; charset=utf-8">
<style type="text/css">
.title{font: bold 10pt "Tahoma";color:#000000;}
.default{font: 8pt "Tahoma";color:#000000;}
.header{font: 8pt "Tahoma";color:#000000;}
.noborder{border-style:none;padding-left:4px;padding-right:4px;}
.normalborder {border-top:none; border-left:none; vertical-align:top;border-right:none;border-bottom:none;padding-left:4px;padding-right:4px;}
</style>
</head>
<body>
<p class="title">
%title%
<p class="default">
%info%
<table class="default" bgcolor=#FFFFFF  cellspacing="0" cellpadding=4>
<tr class="header" style="padding-left:4px;padding-right:4px;">
<th height="20px" align=left colspan="2" bgcolor=#ECE9D8 width="600px">%program_name%</th><th height="20px" align=left bgcolor=#ECE9D8 width="80px">%size%</th><th height="20px" align=right bgcolor=#ECE9D8 width="120px">%installed_on%</th></tr>
<tr class="default">
%padding%<td class="normalborder"  height="34px" align=left colspan="2">%program_name%</td> <td class="normalborder" height="34px" align=left>%size%</td> <td class="normalborder"  height="34px" align=right>%installed_on%</td></tr>
</table><hr><p class="default">
%footer_text%
</p></body></html>
"#;

/// The report template, right-to-left (Hebrew / Arabic locales).
pub const TEMPLATE_RTL: &str = r#"<html dir="rtl">
<head>
<META http-equiv="Content-Type" content="text/html; charset=utf-8">
<style type="text/css">
.title{font: bold 10pt "Tahoma";color:#000000;}
.default{font: 8pt "Tahoma";color:#000000;}
.header{font: 8pt "Tahoma";color:#000000;}
.noborder{border-style:none;padding-left:4px;padding-right:4px;}
.normalborder {border-top:none; border-left:none; vertical-align:top;border-right:none;border-bottom:none;padding-left:4px;padding-right:4px;}
</style>
</head>
<body>
<p class="title">
%title%
<p class="default">
%info%
<table class="default" bgcolor=#FFFFFF  cellspacing="0" cellpadding=4>
<tr class="header" style="padding-left:4px;padding-right:4px;">
<th height="20px" align=left colspan="2" bgcolor=#ECE9D8 width="600px">%program_name%</th><th height="20px" align=left bgcolor=#ECE9D8 width="80px">%size%</th><th height="20px" align=right bgcolor=#ECE9D8 width="120px">%installed_on%</th></tr>
<tr class="default">
%padding%<td class="normalborder"  height="34px" align=left colspan="2">%program_name%</td> <td class="normalborder" height="34px" align=left>%size%</td> <td class="normalborder"  height="34px" align=right>%installed_on%</td></tr>
</table><hr><p class="default">
%footer_text%
</p></body></html>
"#;

/// Options that control the report.
#[derive(Debug, Clone)]
pub struct ReportOptions {
    /// Application name shown in the footer.
    pub app_name: String,
    /// Application version shown in the footer.
    pub app_version: String,
    /// Home page shown in the footer.
    pub homepage: String,
    /// Whether the locale is right-to-left.
    pub rtl: bool,
    /// Whether an icon column is rendered.
    pub with_icons: bool,
}

impl Default for ReportOptions {
    fn default() -> Self {
        Self {
            app_name: "Flux Uninstall".into(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            homepage: "https://fluxuninstall.dev".into(),
            rtl: false,
            with_icons: true,
        }
    }
}

/// Escape text for inclusion in HTML.
pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// The single sample table row present in the template, replaced by the real rows.
const SAMPLE_ROW: &str = r#"%padding%<td class="normalborder"  height="34px" align=left colspan="2">%program_name%</td> <td class="normalborder" height="34px" align=left>%size%</td> <td class="normalborder"  height="34px" align=right>%installed_on%</td></tr>"#;

/// Render the report for `programs`.
///
/// The localisation keys used are the original's: `HTMLReport/installedPrograms`,
/// `HTMLReport/generatedByOn`, `ListCtrl/columnProgramName`,
/// `ListCtrl/columnSize`, `ListCtrl/columnInstallationDate` and
/// `Misc/statusUnknown`.
pub fn render(
    programs: &[InstalledProgram],
    lang: &LanguageStrings,
    options: &ReportOptions,
) -> String {
    let template = if options.rtl { TEMPLATE_RTL } else { TEMPLATE_LTR };

    let count = programs.len();
    let title = lang.format("HTMLReport/installedPrograms", &[&count.to_string()]);
    let generated = lang.format(
        "HTMLReport/generatedByOn",
        &[
            &format!("{} {}", options.app_name, options.app_version),
            &format_report_date(),
        ],
    );

    let header_name = lang.get("ListCtrl/columnProgramName").to_string();
    let header_size = lang.get("ListCtrl/columnSize").to_string();
    let header_date = lang.get("ListCtrl/columnInstallationDate").to_string();
    let unknown = lang.get("Misc/statusUnknown").to_string();

    // Build one table row per program.
    let mut rows = String::with_capacity(count * 256);
    for p in programs {
        let padding = if options.with_icons {
            "<td height=\"34px\">&nbsp;</td>"
        } else {
            ""
        };
        let size = match p.size_bytes {
            Some(n) => format_size(n),
            None => unknown.clone(),
        };
        let date = match p.install_date {
            Some(d) => d.format("%b %d, %Y").to_string(),
            None => unknown.clone(),
        };
        rows.push_str(&format!(
            "{padding}<td class=\"normalborder\"  height=\"34px\" align=left colspan=\"2\">{}</td> <td class=\"normalborder\" height=\"34px\" align=left>{}</td> <td class=\"normalborder\"  height=\"34px\" align=right>{}</td></tr>\n",
            escape_html(&p.display_name),
            escape_html(&size),
            escape_html(&date),
        ));
    }

    // Replace the sample row first: it still contains the cell placeholders,
    // whereas the header row must keep them for the column captions.
    let mut html = template.replace(SAMPLE_ROW, &rows);

    html = html.replace("%title%", &escape_html(&title));
    html = html.replace("%info%", &escape_html(&generated));
    html = html.replace("%program_name%", &escape_html(&header_name));
    html = html.replace("%size%", &escape_html(&header_size));
    html = html.replace("%installed_on%", &escape_html(&header_date));

    let footer = format!(
        "{} {} — {}",
        options.app_name, options.app_version, options.homepage
    );
    html = html.replace("%footer_text%", &escape_html(&footer));

    html
}

/// The date format used in the report footer.
fn format_report_date() -> String {
    chrono::Local::now().format("%b %d, %Y %H:%M").to_string()
}

/// Write the report to `path`.
pub fn write_to(
    path: &std::path::Path,
    programs: &[InstalledProgram],
    lang: &LanguageStrings,
    options: &ReportOptions,
) -> crate::error::Result<()> {
    let html = render(programs, lang, options);
    std::fs::write(path, html)
        .map_err(|e| crate::error::FluxError::io(path.display().to_string(), e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::InstalledProgram;

    fn lang() -> LanguageStrings {
        LanguageStrings::parse(crate::i18n::EN, "en", "English").unwrap()
    }

    #[test]
    fn renders_all_placeholders() {
        let programs = vec![
            InstalledProgram::new("a", "Alpha & Co"),
            InstalledProgram::new("b", "Beta"),
        ];
        let html = render(&programs, &lang(), &ReportOptions::default());
        assert!(!html.contains("%title%"));
        assert!(!html.contains("%info%"));
        assert!(!html.contains("%footer_text%"));
        assert!(!html.contains("%padding%"));
        assert!(html.contains("Alpha &amp; Co"));
        assert!(html.contains("Beta"));
        assert!(html.contains("Program Name"));
        assert!(html.contains("Installed On"));
    }

    #[test]
    fn rtl_template_sets_dir() {
        let html = render(
            &[],
            &lang(),
            &ReportOptions {
                rtl: true,
                ..Default::default()
            },
        );
        assert!(html.starts_with("<html dir=\"rtl\">"));
    }

    #[test]
    fn escapes_html() {
        assert_eq!(escape_html("<a href='x'>&</a>"), "&lt;a href=&#39;x&#39;&gt;&amp;&lt;/a&gt;");
    }
}
