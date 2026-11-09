//! `PublishSettings.xml`: the current Flash profile's publish properties.
//!
//! Every value is a string that may be empty, so the leading integer is read
//! and empty or missing values keep the Flash 8 / AS2 defaults (F32).

use crate::WarningKind;
use crate::model::PublishSettings;

use super::ctx::Ctx;
use super::values::{excerpt, parse_leading_int};
use super::xml::Node;

/// Reads the `<flash_profiles>` root of `PublishSettings.xml`.
pub(crate) fn read_publish_settings(ctx: &mut Ctx, root: &Node) -> PublishSettings {
    let mut settings = PublishSettings::default();
    let profiles: Vec<&Node> = if root.name == "flash_profile" {
        vec![root]
    } else {
        root.children_named("flash_profile").collect()
    };
    let profile = profiles
        .iter()
        .copied()
        .find(|p| p.attr("current") == Some("true"))
        .or_else(|| profiles.first().copied());
    let Some(props) = profile.and_then(|p| p.child("PublishFlashProperties")) else {
        return settings;
    };

    let int = |name: &str| -> Option<i64> {
        props
            .child(name)
            .map(|n| n.text.trim())
            .filter(|t| !t.is_empty())
            .and_then(parse_leading_int)
    };
    let flag = |name: &str, default: bool| int(name).map_or(default, |v| v != 0);

    if let Some(text) = props
        .child("Version")
        .map(|n| n.text.trim())
        .filter(|t| !t.is_empty())
    {
        match parse_leading_int(text) {
            Some(v) => {
                settings.flash_version = u8::try_from(v.clamp(0, 255)).unwrap_or(8);
                if v != 8 {
                    ctx.warn(
                        WarningKind::Unsupported,
                        format!("the document targets Flash Player {v}; Al-Jazari publishes SWF 8"),
                    );
                }
            }
            None => ctx.warn(
                WarningKind::Unsupported,
                format!(
                    "the document targets \"{}\"; Al-Jazari publishes SWF 8",
                    excerpt(text)
                ),
            ),
        }
    }
    if let Some(v) = int("ActionScriptVersion") {
        settings.actionscript_version = u8::try_from(v.clamp(0, 255)).unwrap_or(2);
        if v != 2 {
            ctx.warn(
                WarningKind::Unsupported,
                format!("the document uses ActionScript {v}; Al-Jazari compiles ActionScript 2"),
            );
        }
    }
    settings.compress = flag("CompressMovie", settings.compress);
    if let Some(q) = int("Quality") {
        settings.jpeg_quality = u8::try_from(q.clamp(0, 100)).unwrap_or(80);
    }
    settings.publish_hidden_layers = flag("InvisibleLayer", settings.publish_hidden_layers);
    settings.omit_trace = flag("OmitTraceActions", settings.omit_trace);
    settings.protect = flag("Protect", settings.protect);
    settings.debugging_permitted = flag("DebuggingPermitted", settings.debugging_permitted);
    settings.use_network = flag("UseNetwork", settings.use_network);
    if let Some(paths) = props.child("PackagePaths") {
        settings.package_paths = paths
            .text
            .split(';')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect();
    }
    read_as3_settings(ctx, props, &mut settings);
    settings
}

/// Reads the ActionScript 3 settings of `<PublishFlashProperties>`. They
/// are kept for the AS3 translator; nothing is published from them.
fn read_as3_settings(ctx: &mut Ctx, props: &Node, settings: &mut PublishSettings) {
    let text = |name: &str| -> Option<&str> {
        props
            .child(name)
            .map(|n| n.text.trim())
            .filter(|t| !t.is_empty())
    };
    settings.document_class = text("DocumentClass").map(str::to_owned);
    if let Some(paths) = text("AS3PackagePaths") {
        settings.as3_package_paths = paths
            .split(';')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect();
    }
    settings.as3_auto_declare = text("AS3AutoDeclare").and_then(parse_leading_int);
    settings.as3_strict = text("AS3Strict").and_then(parse_leading_int);
    if let Some(constants) = text("AS3ConfigConst") {
        for entry in split_outside_quotes(constants, ';') {
            let entry = entry.trim();
            if entry.is_empty() {
                continue;
            }
            match entry.split_once('=') {
                Some((name, value)) if !name.trim().is_empty() => settings
                    .as3_config_const
                    .push((name.trim().to_owned(), value.trim().to_owned())),
                _ => ctx.warn(
                    WarningKind::BadValue,
                    format!(
                        "PublishSettings.xml: AS3ConfigConst entry \"{}\" is not NAME=value; it is skipped",
                        excerpt(entry)
                    ),
                ),
            }
        }
    }
    if let Some(library) = props.child("LibraryPath") {
        settings.library_path = library
            .children_named("library-path-entry")
            .filter_map(|entry| entry.child("swc-path"))
            .map(|path| path.text.trim())
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect();
    }
}

/// Splits `text` at every `separator` that is not inside a double-quoted
/// string (a backslash escapes the next character inside one).
fn split_outside_quotes(text: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut quoted, mut escaped) = (0, false, false);
    for (i, c) in text.char_indices() {
        if escaped {
            escaped = false;
        } else if quoted && c == '\\' {
            escaped = true;
        } else if c == '"' {
            quoted = !quoted;
        } else if c == separator && !quoted {
            parts.push(&text[start..i]);
            start = i + c.len_utf8();
        }
    }
    parts.push(&text[start..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::xml::parse_str;

    fn read(xml: &str) -> (PublishSettings, usize) {
        let mut ctx = Ctx::default();
        let s = read_publish_settings(&mut ctx, &parse_str(xml).unwrap());
        (s, ctx.report.len())
    }

    #[test]
    fn current_profile_values() {
        let (s, w) = read(
            r#"<flash_profiles>
              <flash_profile name="Other" current="false"><PublishFlashProperties><Version>6</Version></PublishFlashProperties></flash_profile>
              <flash_profile name="Default" current="true"><PublishFlashProperties enabled="true">
                <Version>8</Version><ActionScriptVersion>2</ActionScriptVersion><CompressMovie>0</CompressMovie>
                <Quality>65</Quality><InvisibleLayer>0</InvisibleLayer><OmitTraceActions>1</OmitTraceActions>
                <Protect>1</Protect><DebuggingPermitted/><UseNetwork>1</UseNetwork>
                <PackagePaths>./classes; ../shared</PackagePaths>
              </PublishFlashProperties></flash_profile>
            </flash_profiles>"#,
        );
        assert_eq!(w, 0);
        assert_eq!((s.flash_version, s.actionscript_version), (8, 2));
        assert!(!s.compress && !s.publish_hidden_layers);
        assert!(s.omit_trace && s.protect && s.use_network && !s.debugging_permitted);
        assert_eq!(s.jpeg_quality, 65);
        assert_eq!(s.package_paths, ["./classes", "../shared"]);
    }

    #[test]
    fn empty_values_keep_defaults_and_other_targets_warn() {
        let (s, w) = read(
            r#"<flash_profiles><flash_profile><PublishFlashProperties>
              <Version>FlashLite40</Version><ActionScriptVersion>3</ActionScriptVersion><CompressMovie/>
            </PublishFlashProperties></flash_profile></flash_profiles>"#,
        );
        assert_eq!(w, 2);
        assert_eq!(s.flash_version, 8);
        assert_eq!(s.actionscript_version, 3);
        assert!(s.compress);
        let (s, w) = read("<flash_profiles/>");
        assert_eq!((s, w), (PublishSettings::default(), 0));
    }

    #[test]
    fn actionscript_3_settings() {
        // The values an Animate CC document writes by default, plus a
        // document class, a second source path and a second constant.
        let (s, w) = read(
            r#"<flash_profiles><flash_profile current="true"><PublishFlashProperties>
              <Version>20</Version><ActionScriptVersion>3</ActionScriptVersion>
              <PackagePaths></PackagePaths><AS3PackagePaths>.;src </AS3PackagePaths>
              <AS3ConfigConst>CONFIG::FLASH_AUTHORING=&quot;true&quot;; CONFIG::NOTE="a;b" ;</AS3ConfigConst>
              <DocumentClass>com.example.Main</DocumentClass><AS3Strict>2</AS3Strict>
              <AS3AutoDeclare>4096</AS3AutoDeclare>
              <LibraryPath>
                <library-path-entry><swc-path>$(AppConfig)/ActionScript 3.0/libs</swc-path><linkage>merge</linkage></library-path-entry>
                <library-path-entry><swc-path> lib/extra.swc </swc-path><linkage>rsl</linkage></library-path-entry>
                <library-path-entry><linkage>merge</linkage></library-path-entry>
              </LibraryPath>
            </PublishFlashProperties></flash_profile></flash_profiles>"#,
        );
        assert_eq!(w, 2, "Version and ActionScriptVersion are reported");
        assert_eq!(s.document_class.as_deref(), Some("com.example.Main"));
        assert_eq!(s.as3_package_paths, [".", "src"]);
        assert!(s.package_paths.is_empty());
        assert_eq!((s.as3_strict, s.as3_auto_declare), (Some(2), Some(4096)));
        assert_eq!(
            s.as3_config_const,
            [
                ("CONFIG::FLASH_AUTHORING".to_owned(), "\"true\"".to_owned()),
                ("CONFIG::NOTE".to_owned(), "\"a;b\"".to_owned()),
            ]
        );
        assert_eq!(
            s.library_path,
            ["$(AppConfig)/ActionScript 3.0/libs", "lib/extra.swc"]
        );
    }

    #[test]
    fn empty_actionscript_3_settings_stay_unset() {
        let (s, w) = read(
            r#"<flash_profiles><flash_profile><PublishFlashProperties>
              <DocumentClass> </DocumentClass><AS3Strict/><AS3AutoDeclare>x</AS3AutoDeclare>
              <AS3ConfigConst>;;</AS3ConfigConst><LibraryPath></LibraryPath>
            </PublishFlashProperties></flash_profile></flash_profiles>"#,
        );
        assert_eq!((s, w), (PublishSettings::default(), 0));
        let (s, w) = read(
            r#"<flash_profiles><flash_profile><PublishFlashProperties>
              <AS3ConfigConst>CONFIG::A=1;oops;=2</AS3ConfigConst>
            </PublishFlashProperties></flash_profile></flash_profiles>"#,
        );
        assert_eq!(
            s.as3_config_const,
            [("CONFIG::A".to_owned(), "1".to_owned())]
        );
        assert_eq!(w, 2, "two malformed entries");
    }

    #[test]
    fn splitting_respects_quotes() {
        assert_eq!(split_outside_quotes("a;b", ';'), ["a", "b"]);
        assert_eq!(
            split_outside_quotes(r#"a="x;y";b"#, ';'),
            [r#"a="x;y""#, "b"]
        );
        assert_eq!(
            split_outside_quotes(r#"a="x\";y";b"#, ';'),
            [r#"a="x\";y""#, "b"]
        );
        assert_eq!(split_outside_quotes("", ';'), [""]);
    }
}
